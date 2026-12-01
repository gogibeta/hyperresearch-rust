use crate::core::note::read_note;
use crate::core::patterns::{extract_domain, extract_wikilinks, strip_markdown};
use crate::core::vault::Vault;
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};
use walkdir::WalkDir;

#[derive(Debug, Default)]
pub struct SyncPlan {
    pub to_add: Vec<PathBuf>,
    pub to_update: Vec<PathBuf>,
    pub to_delete: Vec<String>,
    pub unchanged: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncErrorItem {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncResult {
    pub added: usize,
    pub updated: usize,
    pub deleted: usize,
    pub unchanged: usize,
    pub errors: Vec<SyncErrorItem>,
    pub duration_ms: f64,
}

fn is_excluded(rel: &str, patterns: &[String]) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    for pat in patterns {
        let p = pat.trim_matches('/');
        if parts.iter().any(|seg| *seg == p) {
            return true;
        }
        if let Ok(g) = glob::Pattern::new(pat) {
            if g.matches(rel) {
                return true;
            }
        }
    }
    // Exclude CLAUDE.md / AGENTS.md / README.md at vault root
    if !rel.contains('/') {
        let lower = rel.to_lowercase();
        if matches!(lower.as_str(), "claude.md" | "agents.md" | "readme.md" | "changelog.md" | "contributing.md") {
            return true;
        }
    }
    false
}

pub fn discover_markdown_files(vault: &Vault) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in WalkDir::new(&vault.root).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let rel = match path.strip_prefix(&vault.root) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => continue,
        };
        if is_excluded(&rel, &vault.config.exclude_patterns) {
            continue;
        }
        files.push(path.to_path_buf());
    }
    files.sort();
    files
}

fn file_mtime(path: &Path) -> f64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn compute_sync_plan(vault: &Vault, force: bool) -> Result<SyncPlan> {
    let mut plan = SyncPlan::default();
    let mut db_rows: HashMap<String, (String, f64, String)> = HashMap::new();
    {
        let mut stmt = vault
            .db
            .prepare("SELECT id, path, file_mtime, content_hash FROM notes")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for r in rows.flatten() {
            db_rows.insert(r.1, (r.0, r.2, r.3));
        }
    }

    let disk_files = discover_markdown_files(vault);
    let mut seen_paths = HashSet::new();

    for abs in disk_files {
        let rel = abs
            .strip_prefix(&vault.root)
            .unwrap_or(&abs)
            .to_string_lossy()
            .replace('\\', "/");
        seen_paths.insert(rel.clone());
        let mtime = file_mtime(&abs);

        if let Some((_, db_mtime, _)) = db_rows.get(&rel) {
            if !force && (mtime - db_mtime).abs() < 0.001 {
                plan.unchanged += 1;
            } else {
                plan.to_update.push(abs);
            }
        } else {
            plan.to_add.push(abs);
        }
    }

    for (path, (id, _, _)) in db_rows {
        if !seen_paths.contains(&path) {
            plan.to_delete.push(id);
        }
    }

    Ok(plan)
}

pub fn execute_sync(vault: &Vault, plan: &SyncPlan) -> Result<SyncResult> {
    let start = Instant::now();
    let mut added = 0usize;
    let mut updated = 0usize;
    let mut deleted = 0usize;
    let mut errors = Vec::new();
    let now = Utc::now().to_rfc3339();

    for id in &plan.to_delete {
        vault.db.execute("DELETE FROM notes_fts WHERE id = ?1", [id])?;
        vault.db.execute("DELETE FROM links WHERE source_id = ?1", [id])?;
        vault.db.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        deleted += 1;
    }

    let mut upsert_one = |abs: &Path, is_new: bool| -> Result<()> {
        let note = read_note(&vault.root, abs)?;
        let mtime = file_mtime(abs);
        let plain = strip_markdown(&note.body);

        // Preserve original created timestamp for headerless derived reports on re-sync
        let created_str = if note.meta_derived {
            vault
                .db
                .query_row(
                    "SELECT created FROM notes WHERE id = ?1",
                    [&note.meta.id],
                    |r| r.get::<_, String>(0),
                )
                .optional()?
                .unwrap_or_else(|| note.meta.created.to_rfc3339())
        } else {
            note.meta.created.to_rfc3339()
        };

        // Ensure no stale row occupies this path under a different id
        vault.db.execute(
            "DELETE FROM notes WHERE path = ?1 AND id != ?2",
            params![note.path, note.meta.id],
        )?;

        vault.db.execute(
            r#"
            INSERT INTO notes (
                id, title, path, status, type, tier, content_type, source, parent,
                deprecated, reviewed, expires, word_count, summary, created, updated,
                file_mtime, content_hash, synced_at, doi, utility_score, citation_count,
                venue, is_retracted, oa_url, oa_source, oa_version, oa_license, oa_recovery_kind
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26, ?27, ?28, ?29
            )
            ON CONFLICT(id) DO UPDATE SET
                title=excluded.title,
                path=excluded.path,
                status=excluded.status,
                type=excluded.type,
                tier=excluded.tier,
                content_type=excluded.content_type,
                source=excluded.source,
                parent=excluded.parent,
                deprecated=excluded.deprecated,
                reviewed=excluded.reviewed,
                expires=excluded.expires,
                word_count=excluded.word_count,
                summary=excluded.summary,
                created=excluded.created,
                updated=excluded.updated,
                file_mtime=excluded.file_mtime,
                content_hash=excluded.content_hash,
                synced_at=excluded.synced_at,
                doi=excluded.doi,
                utility_score=excluded.utility_score,
                citation_count=excluded.citation_count,
                venue=excluded.venue,
                is_retracted=excluded.is_retracted,
                oa_url=excluded.oa_url,
                oa_source=excluded.oa_source,
                oa_version=excluded.oa_version,
                oa_license=excluded.oa_license,
                oa_recovery_kind=excluded.oa_recovery_kind
            "#,
            params![
                note.meta.id,
                note.meta.title,
                note.path,
                note.meta.status.as_str(),
                note.meta.note_type.as_str(),
                note.meta.tier.map(|t| t.as_str().to_string()),
                note.meta.content_type.map(|c| c.as_str().to_string()),
                note.meta.source,
                note.meta.parent,
                if note.meta.deprecated { 1 } else { 0 },
                note.meta.reviewed.map(|d| d.to_rfc3339()),
                note.meta.expires.map(|d| d.to_rfc3339()),
                note.word_count as i64,
                note.meta.summary,
                created_str,
                note.meta.updated.map(|d| d.to_rfc3339()),
                mtime,
                note.content_hash,
                now,
                note.meta.doi,
                note.meta.utility_score,
                note.meta.citation_count,
                note.meta.venue,
                note.meta.is_retracted.map(|b| if b { 1 } else { 0 }),
                note.meta.oa_url,
                note.meta.oa_source,
                note.meta.oa_version,
                note.meta.oa_license,
                note.meta.oa_recovery_kind,
            ],
        )?;

        vault.db.execute(
            "INSERT OR REPLACE INTO note_content (note_id, body, body_plain) VALUES (?1, ?2, ?3)",
            params![note.meta.id, note.body, plain],
        )?;

        vault.db.execute("DELETE FROM tags WHERE note_id = ?1", [&note.meta.id])?;
        for t in &note.meta.tags {
            vault.db.execute(
                "INSERT OR IGNORE INTO tags (note_id, tag) VALUES (?1, ?2)",
                params![note.meta.id, t],
            )?;
        }

        vault.db.execute("DELETE FROM aliases WHERE note_id = ?1", [&note.meta.id])?;
        for a in &note.meta.aliases {
            vault.db.execute(
                "INSERT OR IGNORE INTO aliases (note_id, alias) VALUES (?1, ?2)",
                params![note.meta.id, a],
            )?;
        }

        // Update FTS5
        vault.db.execute("DELETE FROM notes_fts WHERE id = ?1", [&note.meta.id])?;
        vault.db.execute(
            "INSERT INTO notes_fts (id, title, body_plain, tags, aliases) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                note.meta.id,
                note.meta.title,
                plain,
                note.meta.tags.join(" "),
                note.meta.aliases.join(" "),
            ],
        )?;

        // Update links (target_id resolved in a second pass below)
        vault.db.execute("DELETE FROM links WHERE source_id = ?1", [&note.meta.id])?;
        for wl in extract_wikilinks(&note.body) {
            vault.db.execute(
                "INSERT OR REPLACE INTO links (source_id, target_ref, target_id, line_number, context) VALUES (?1, ?2, NULL, ?3, ?4)",
                params![note.meta.id, wl.target_ref, wl.line_number, wl.context],
            )?;
        }

        // Track source URL
        if let Some(ref src) = note.meta.source {
            let domain = note
                .meta
                .source_domain
                .clone()
                .or_else(|| extract_domain(src));
            vault.db.execute(
                r#"
                INSERT INTO sources (url, note_id, domain, fetched_at, provider, content_hash, status)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active')
                ON CONFLICT(url) DO UPDATE SET
                    note_id=excluded.note_id,
                    domain=COALESCE(excluded.domain, sources.domain),
                    content_hash=excluded.content_hash
                "#,
                params![
                    src,
                    note.meta.id,
                    domain,
                    note.meta.fetched_at.map(|d| d.to_rfc3339()).unwrap_or_else(|| now.clone()),
                    note.meta.fetch_provider,
                    note.content_hash,
                ],
            )?;
        }

        if is_new {
            added += 1;
        } else {
            updated += 1;
        }
        Ok(())
    };

    for abs in &plan.to_add {
        if let Err(e) = upsert_one(abs, true) {
            errors.push(SyncErrorItem {
                path: abs.display().to_string(),
                error: e.to_string(),
            });
        }
    }
    for abs in &plan.to_update {
        if let Err(e) = upsert_one(abs, false) {
            errors.push(SyncErrorItem {
                path: abs.display().to_string(),
                error: e.to_string(),
            });
        }
    }

    resolve_all_links(vault)?;

    vault.db.execute(
        "INSERT OR REPLACE INTO _meta (key, value) VALUES ('last_sync', ?1)",
        [now],
    )?;

    Ok(SyncResult {
        added,
        updated,
        deleted,
        unchanged: plan.unchanged,
        errors,
        duration_ms: start.elapsed().as_secs_f64() * 1000.0,
    })
}

pub fn resolve_all_links(vault: &Vault) -> Result<()> {
    let mut id_set = HashSet::new();
    let mut title_map: HashMap<String, String> = HashMap::new();
    let mut alias_map: HashMap<String, String> = HashMap::new();

    {
        let mut stmt = vault.db.prepare("SELECT id, title FROM notes")?;
        for r in stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .flatten()
        {
            id_set.insert(r.0.clone());
            title_map.insert(r.1.to_lowercase(), r.0);
        }
    }
    {
        let mut stmt = vault.db.prepare("SELECT note_id, alias FROM aliases")?;
        for r in stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .flatten()
        {
            alias_map.insert(r.1.to_lowercase(), r.0);
        }
    }

    let mut links_to_update: Vec<(String, String, i64, Option<String>)> = Vec::new();
    {
        let mut stmt = vault
            .db
            .prepare("SELECT source_id, target_ref, line_number FROM links")?;
        for r in stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })?
            .flatten()
        {
            let lower = r.1.to_lowercase();
            let resolved = if id_set.contains(&r.1) {
                Some(r.1.clone())
            } else if id_set.contains(&lower) {
                Some(lower)
            } else if let Some(id) = title_map.get(&lower) {
                Some(id.clone())
            } else {
                alias_map.get(&lower).cloned()
            };
            links_to_update.push((r.0, r.1, r.2, resolved));
        }
    }

    for (src, tref, line, tid) in links_to_update {
        vault.db.execute(
            "UPDATE links SET target_id = ?1 WHERE source_id = ?2 AND target_ref = ?3 AND line_number = ?4",
            params![tid, src, tref, line],
        )?;
    }
    Ok(())
}
