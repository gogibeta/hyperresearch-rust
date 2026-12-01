use crate::cli::args::*;
use crate::cli::{emit_err, emit_ok};
use crate::core::agent_docs::generate_agent_docs;
use crate::core::graphrank::compute_pagerank;
use crate::core::hooks::{install_global_hooks, install_hooks};
use crate::core::indexgen::build_indexes;
use crate::core::lint::run_lint;
use crate::core::note::{delete_note_file, move_note_file, read_note, update_note_file, write_note};
use crate::core::oa::resolve_open_access;
use crate::core::similarity::find_duplicates;
use crate::core::sync::{compute_sync_plan, execute_sync};
use crate::core::templates::get_template;
use crate::core::vault::Vault;
use crate::mcp::run_mcp_stdio;
use crate::models::{slugify, ContentType, NoteMeta, NoteStatus, NoteType, Tier};
use crate::search::{execute_search, SearchQuery};
use crate::serve::start_server;
use crate::web::{fetch_url, web_search};
use chrono::Utc;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub async fn dispatch(cmd: Commands) -> i32 {
    match cmd {
        Commands::Init { path, name, research_dir, json_output } => {
            match Vault::init(Path::new(&path), &name, &research_dir) {
                Ok(v) => {
                    let vp = v.root.display().to_string();
                    emit_ok(json!({ "vault_path": vp, "name": name }), None, Some(vp.clone()), json_output, &format!("Initialized vault: {}", vp));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "VAULT_EXISTS", json_output),
            }
        }
        Commands::Status { json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.auto_sync();
            let total: i64 = vault.db.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0)).unwrap_or(0);
            let mut by_status = BTreeMap::new();
            if let Ok(mut st) = vault.db.prepare("SELECT status, COUNT(*) FROM notes GROUP BY status") {
                for r in st.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))).into_iter().flatten().flatten() {
                    by_status.insert(r.0, r.1);
                }
            }
            let mut by_type = BTreeMap::new();
            if let Ok(mut st) = vault.db.prepare("SELECT type, COUNT(*) FROM notes GROUP BY type") {
                for r in st.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))).into_iter().flatten().flatten() {
                    by_type.insert(r.0, r.1);
                }
            }
            let tag_count: i64 = vault.db.query_row("SELECT COUNT(DISTINCT tag) FROM tags", [], |r| r.get(0)).unwrap_or(0);
            let total_links: i64 = vault.db.query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0)).unwrap_or(0);
            let broken: i64 = vault.db.query_row("SELECT COUNT(*) FROM links WHERE target_id IS NULL", [], |r| r.get(0)).unwrap_or(0);
            let orphans: i64 = vault.db.query_row(
                "SELECT COUNT(*) FROM notes n WHERE n.type NOT IN ('index','raw') AND n.id NOT IN (SELECT DISTINCT target_id FROM links WHERE target_id IS NOT NULL) AND n.id NOT IN (SELECT DISTINCT source_id FROM links)",
                [], |r| r.get(0)
            ).unwrap_or(0);
            let total_words: i64 = vault.db.query_row("SELECT COALESCE(SUM(word_count), 0) FROM notes", [], |r| r.get(0)).unwrap_or(0);
            let last_sync: String = vault.db.query_row("SELECT value FROM _meta WHERE key = 'last_sync'", [], |r| r.get(0)).unwrap_or_else(|_| "never".into());
            let vp = vault.root.display().to_string();
            let data = json!({
                "vault_name": vault.config.name, "vault_path": vp,
                "notes": { "total": total, "by_status": by_status, "by_type": by_type },
                "tags": { "total_unique": tag_count },
                "graph": { "total_links": total_links, "broken_links": broken, "orphan_notes": orphans },
                "total_words": total_words, "last_sync": last_sync,
            });
            let human = format!("Vault: {} ({})\nNotes: {} ({} words) | Tags: {} | Links: {} (broken: {}, orphans: {})\nLast sync: {}",
                vault.config.name, vp, total, total_words, tag_count, total_links, broken, orphans, last_sync);
            emit_ok(data, None, Some(vp), json_output, &human);
            0
        }
        Commands::Sync { force, dry_run, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let vp = vault.root.display().to_string();
            let plan = match compute_sync_plan(&vault, force) {
                Ok(p) => p,
                Err(e) => return emit_err(&e.to_string(), "SYNC_ERROR", json_output),
            };
            if dry_run {
                let data = json!({
                    "to_add": plan.to_add.len(), "to_update": plan.to_update.len(),
                    "to_delete": plan.to_delete.len(), "unchanged": plan.unchanged,
                });
                let human = format!("Sync plan: +{} ~{} -{} ={}", plan.to_add.len(), plan.to_update.len(), plan.to_delete.len(), plan.unchanged);
                emit_ok(data, None, Some(vp), json_output, &human);
                return 0;
            }
            match execute_sync(&vault, &plan) {
                Ok(r) => {
                    let human = format!("Synced: +{} ~{} -{} ={} ({:.0}ms)", r.added, r.updated, r.deleted, r.unchanged, r.duration_ms);
                    emit_ok(r, None, Some(vp), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "SYNC_ERROR", json_output),
            }
        }
        Commands::Install { path, name, global_install, steps_only, create, profile, target, json_output } => {
            let hpr = std::env::current_exe().ok().map(|p| p.display().to_string()).unwrap_or_else(|| "hyperresearch".into());
            let res = if global_install {
                install_global_hooks(&hpr, &profile, &target, steps_only)
            } else {
                let root = Path::new(&path);
                if create && !root.join(".hyperresearch").exists() {
                    let _ = Vault::init(root, &name, "research");
                }
                install_hooks(root, &hpr, &profile, &target, steps_only)
            };
            match res {
                Ok(files) => {
                    let human = format!("Installed {} files (profile={}, target={})", files.len(), profile, target);
                    emit_ok(json!({ "installed": files, "profile": profile, "target": target }), Some(files.len()), None, json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "INSTALL_ERROR", json_output),
            }
        }
        Commands::Setup { path, json_output } => {
            let root = Path::new(&path);
            if !root.join(".hyperresearch").exists() {
                if let Err(e) = Vault::init(root, "Research Base", "research") {
                    return emit_err(&e.to_string(), "SETUP_ERROR", json_output);
                }
            }
            let vault = match Vault::open(root) {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "SETUP_ERROR", json_output),
            };
            let docs = generate_agent_docs(&vault).unwrap_or_default();
            let hpr = std::env::current_exe().ok().map(|p| p.display().to_string()).unwrap_or_else(|| "hyperresearch".into());
            let installed = install_hooks(&vault.root, &hpr, &vault.config.pipeline_profile, "all", false).unwrap_or_default();
            let vp = vault.root.display().to_string();
            let data = json!({
                "vault_path": vp, "agent_docs": docs.len(), "installed_files": installed.len(),
                "env": {
                    "TAVILY_API_KEY": std::env::var("TAVILY_API_KEY").is_ok(),
                    "EXA_API_KEY": std::env::var("EXA_API_KEY").is_ok(),
                    "OPENAI_API_KEY": std::env::var("OPENAI_API_KEY").is_ok(),
                }
            });
            emit_ok(data, None, Some(vp.clone()), json_output, &format!("Vault setup complete at {} ({} files installed)", vp, installed.len()));
            0
        }
        Commands::Search {
            query, tag, status, note_type, tier, content_type, doi, venue, min_citations,
            retraction, oa_version, parent, after, before, path_glob, min_words, max_words,
            linked_from, linked_to, min_inbound, has_backlinks, include_body, ranked, semantic,
            limit, offset, max_tokens, json_output,
        } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let sq = SearchQuery {
                query, tag, status, note_type, tier, content_type, doi, venue, min_citations,
                retraction, oa_version, parent, after, before, path_glob, min_words, max_words,
                linked_from, linked_to, min_inbound, has_backlinks, include_body, ranked, semantic,
                limit, offset, max_tokens,
            };
            match execute_search(&vault, &sq).await {
                Ok(res) => {
                    let count = res.len();
                    let human = res.iter().map(|r| format!("- [{}] {} ({}) — {:.2}", r.id, r.title, r.status, r.score)).collect::<Vec<_>>().join("\n");
                    emit_ok(res, Some(count), Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "SEARCH_ERROR", json_output),
            }
        }
        Commands::Fetch { url, tags, title, parent, provider_name, utility_score, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            match fetch_and_save(&vault, &url, &tags, title.as_deref(), parent.as_deref(), provider_name.as_deref(), utility_score).await {
                Ok(val) => {
                    let human = format!("Fetched '{}' -> {}", val["title"].as_str().unwrap_or(""), val["path"].as_str().unwrap_or(""));
                    emit_ok(val, None, Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "FETCH_ERROR", json_output),
            }
        }
        Commands::FetchBatch { mut urls, stdin, tags, parent, provider_name, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            if stdin {
                for line in io::stdin().lock().lines().flatten() {
                    let u = line.trim().to_string();
                    if !u.is_empty() { urls.push(u); }
                }
            }
            let mut ok_list = Vec::new();
            let mut err_list = Vec::new();
            for u in urls {
                match fetch_and_save(&vault, &u, &tags, None, parent.as_deref(), provider_name.as_deref(), None).await {
                    Ok(v) => ok_list.push(v),
                    Err(e) => err_list.push(json!({ "url": u, "error": e.to_string() })),
                }
            }
            let human = format!("Batch fetch: {} succeeded, {} failed", ok_list.len(), err_list.len());
            emit_ok(json!({ "fetched": ok_list, "errors": err_list }), Some(ok_list.len()), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        Commands::Research { topic, max_results, tags, parent, provider_name, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let prov = provider_name.as_deref().unwrap_or(&vault.config.web_provider);
            let hits = match web_search(&topic, max_results, prov).await {
                Ok(h) => h,
                Err(e) => return emit_err(&e.to_string(), "RESEARCH_ERROR", json_output),
            };
            let mut saved = Vec::new();
            for h in &hits {
                if let Ok(v) = fetch_and_save(&vault, &h.url, &tags, Some(&h.title), parent.as_deref(), provider_name.as_deref(), None).await {
                    saved.push(v);
                }
            }
            let human = format!("Researched '{}': found {} hits, saved {} notes", topic, hits.len(), saved.len());
            emit_ok(json!({ "topic": topic, "hits": hits, "saved": saved }), Some(saved.len()), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        Commands::Tags { min_count, json_output } => {
            super::handlers_b::handle_tag_list(min_count, json_output)
        }
        Commands::Show { note_ids, raw, meta, json_output } => {
            handle_note_show(note_ids, raw, meta, json_output)
        }
        Commands::Dedup { threshold, limit, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let th = threshold.unwrap_or(vault.config.dedup.default_threshold);
            match find_duplicates(&vault, th, limit) {
                Ok(pairs) => {
                    let count = pairs.len();
                    let human = pairs.iter().map(|p| format!("- {} <-> {} ({:.2})", p.id_a, p.id_b, p.similarity)).collect::<Vec<_>>().join("\n");
                    emit_ok(pairs, Some(count), Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "DEDUP_ERROR", json_output),
            }
        }
        Commands::ArchiveRun { json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let runs_dir = vault.runs_dir();
            let archive_dir = vault.root.join("_archive");
            let mut moved = Vec::new();
            if runs_dir.exists() {
                let _ = fs::create_dir_all(&archive_dir);
                if let Ok(entries) = fs::read_dir(&runs_dir) {
                    for e in entries.flatten() {
                        let mp = e.path().join("manifest.json");
                        if let Ok(raw) = fs::read_to_string(&mp) {
                            if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                                if matches!(v["status"].as_str(), Some("finished" | "aborted")) {
                                    let name = e.file_name();
                                    let dest = archive_dir.join(&name);
                                    if fs::rename(e.path(), &dest).is_ok() {
                                        moved.push(name.to_string_lossy().to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let human = format!("Archived {} runs", moved.len());
            emit_ok(json!({ "archived": moved }), Some(moved.len()), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        Commands::VaultTag { slug, json_output } => {
            let clean = slugify(&slug);
            let tag = format!("run-{}-{}", Utc::now().format("%Y%m%d"), clean);
            emit_ok(json!({ "vault_tag": tag }), None, None, json_output, &tag);
            0
        }
        Commands::Import { source, prefix, dry_run, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let src_root = Path::new(&source);
            if !src_root.exists() {
                return emit_err("Import source path does not exist", "NOT_FOUND", json_output);
            }
            let mut imported = Vec::new();
            for entry in WalkDir::new(src_root).into_iter().filter_map(|e| e.ok()) {
                if !entry.file_type().is_file() { continue; }
                if entry.path().extension().and_then(|s| s.to_str()) != Some("md") { continue; }
                let rel = entry.path().strip_prefix(src_root).unwrap_or(entry.path());
                let dest_rel = match prefix {
                    Some(ref p) => PathBuf::from(&vault.config.research_dir).join(p).join(rel),
                    None => PathBuf::from(&vault.config.research_dir).join(rel),
                };
                if !dry_run {
                    let dest_abs = vault.root.join(&dest_rel);
                    if let Some(p) = dest_abs.parent() { let _ = fs::create_dir_all(p); }
                    let _ = fs::copy(entry.path(), &dest_abs);
                }
                imported.push(dest_rel.to_string_lossy().to_string());
            }
            if !dry_run { let _ = vault.auto_sync(); }
            let human = format!("Imported {} markdown files{}", imported.len(), if dry_run { " (dry-run)" } else { "" });
            emit_ok(json!({ "imported": imported, "dry_run": dry_run }), Some(imported.len()), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        Commands::Repair { stub_broken, rebuild_index, update_docs, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let mut actions = Vec::new();
            if stub_broken {
                let broken: Vec<String> = vault.db.prepare("SELECT DISTINCT target_ref FROM links WHERE target_id IS NULL")
                    .and_then(|mut s| Ok(s.query_map([], |r| r.get::<_, String>(0))?.filter_map(|x| x.ok()).collect()))
                    .unwrap_or_default();
                for tref in broken {
                    let id = slugify(&tref);
                    let mut m = NoteMeta { title: tref.clone(), id: id.clone(), status: NoteStatus::Draft, created: Utc::now(), ..Default::default() };
                    let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
                    if write_note(&vault.root, &rel, &mut m, &format!("# {}\n\nStub note.\n", tref)).is_ok() {
                        actions.push(format!("stub:{}", id));
                    }
                }
            }
            if rebuild_index {
                if let Ok(ix) = build_indexes(&vault, true) {
                    actions.push(format!("indexes:{}", ix.len()));
                }
            }
            if update_docs {
                if let Ok(ds) = generate_agent_docs(&vault) {
                    actions.push(format!("agent_docs:{}", ds.len()));
                }
            }
            let _ = vault.auto_sync();
            let human = format!("Repair completed: {}", actions.join(", "));
            emit_ok(json!({ "actions": actions }), Some(actions.len()), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        Commands::Watch { rebuild_index, run_lint: do_lint } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
            };
            println!("Watching {} for changes (Ctrl+C to stop)...", vault.root.display());
            let (tx, rx) = std::sync::mpsc::channel();
            let mut watcher = match notify::recommended_watcher(tx) {
                Ok(w) => w,
                Err(e) => return emit_err(&e.to_string(), "WATCH_ERROR", false),
            };
            if let Err(e) = notify::Watcher::watch(&mut watcher, &vault.root, notify::RecursiveMode::Recursive) {
                return emit_err(&e.to_string(), "WATCH_ERROR", false);
            }
            while let Ok(Ok(_event)) = rx.recv() {
                if let Ok(plan) = compute_sync_plan(&vault, false) {
                    if !plan.to_add.is_empty() || !plan.to_update.is_empty() || !plan.to_delete.is_empty() {
                        if let Ok(r) = execute_sync(&vault, &plan) {
                            println!("Synced: +{} ~{} -{}", r.added, r.updated, r.deleted);
                            if rebuild_index { let _ = build_indexes(&vault, false); }
                            if do_lint {
                                if let Ok(issues) = run_lint(&vault, None) {
                                    println!("Lint issues: {}", issues.len());
                                }
                            }
                        }
                    }
                }
            }
            0
        }
        Commands::Serve { port } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
            };
            match start_server(vault.root, port).await {
                Ok(_) => 0,
                Err(e) => emit_err(&e.to_string(), "SERVE_ERROR", false),
            }
        }
        Commands::Mcp => match run_mcp_stdio().await {
            Ok(_) => 0,
            Err(e) => emit_err(&e.to_string(), "MCP_ERROR", false),
        },
        Commands::Note { cmd } => handle_note(cmd),
        Commands::Graph { cmd } => handle_graph(cmd),
        Commands::Index { cmd } => handle_index(cmd),
        Commands::Lint { rule, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            match run_lint(&vault, rule.as_deref()) {
                Ok(issues) => {
                    let count = issues.len();
                    let human = if count == 0 {
                        "Vault lint passed with 0 issues.".into()
                    } else {
                        issues.iter().map(|i| format!("[{}] ({}) {}", i.severity, i.rule, i.message)).collect::<Vec<_>>().join("\n")
                    };
                    emit_ok(issues, Some(count), Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "LINT_ERROR", json_output),
            }
        }
        Commands::Export { cmd } => handle_export(cmd),
        Commands::Config { cmd } => handle_config(cmd),
        Commands::Topic { cmd } => handle_topic(cmd),
        _ => 1,
    }
}

async fn fetch_and_save(
    vault: &Vault,
    url: &str,
    tags: &[String],
    title_override: Option<&str>,
    parent: Option<&str>,
    provider_name: Option<&str>,
    utility_score: Option<f64>,
) -> anyhow::Result<Value> {
    let mut page = fetch_url(url, &vault.config, provider_name).await?;
    let mut oa_meta: Option<(String, String, Option<String>, Option<String>, String)> = None;

    // Optional OA recovery if content is thin and DOI is found
    if vault.config.scholar.oa_recovery && page.markdown.len() < vault.config.scholar.oa_min_full_text_chars {
        if let Some(ref doi) = page.doi {
            if let Ok(Some(oa)) = resolve_open_access(doi, &vault.config.scholar.contact_email).await {
                if let Ok(oa_page) = fetch_url(&oa.oa_url, &vault.config, Some("builtin")).await {
                    if oa_page.markdown.len() > page.markdown.len() {
                        page.markdown = oa_page.markdown;
                        oa_meta = Some((oa.oa_url, oa.oa_source, oa.oa_version, oa.oa_license, "substituted".into()));
                    }
                }
            }
        }
    }

    let title = title_override.unwrap_or(&page.title).to_string();
    let id = slugify(&title);
    let mut meta = NoteMeta {
        title: title.clone(),
        id: id.clone(),
        tags: tags.iter().map(|t| t.to_lowercase()).collect(),
        created: Utc::now(),
        source: Some(url.to_string()),
        source_domain: page.domain.clone(),
        fetched_at: Some(Utc::now()),
        fetch_provider: Some(page.provider.clone()),
        parent: parent.map(|s| s.to_string()),
        doi: page.doi.clone(),
        utility_score,
        ..Default::default()
    };
    if let Some((oa_u, oa_s, oa_v, oa_l, kind)) = oa_meta {
        meta.oa_url = Some(oa_u);
        meta.oa_source = Some(oa_s);
        meta.oa_version = oa_v;
        meta.oa_license = oa_l;
        meta.oa_recovery_kind = Some(kind);
    }

    let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
    write_note(&vault.root, &rel, &mut meta, &page.markdown)?;
    vault.auto_sync()?;

    Ok(json!({
        "id": id, "title": title, "path": rel, "url": url,
        "provider": page.provider, "doi": page.doi, "junk_reason": page.junk_reason,
    }))
}

fn handle_note_show(note_ids: Vec<String>, raw: bool, meta_only: bool, json_output: bool) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
    };
    let _ = vault.auto_sync();
    let mut notes = Vec::new();
    for id in &note_ids {
        let rel: Option<String> = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [id], |r| r.get(0)).optional().unwrap_or(None);
        let Some(rel) = rel else {
            return emit_err(&format!("Note '{}' not found", id), "NOT_FOUND", json_output);
        };
        let abs = vault.root.join(&rel);
        if raw && !json_output {
            if let Ok(text) = fs::read_to_string(&abs) { println!("{}", text); }
            continue;
        }
        match read_note(&vault.root, &abs) {
            Ok(n) => notes.push(n),
            Err(e) => return emit_err(&e.to_string(), "READ_ERROR", json_output),
        }
    }
    if raw && !json_output { return 0; }
    if json_output {
        if meta_only {
            let metas: Vec<_> = notes.iter().map(|n| &n.meta).collect();
            emit_ok(metas, Some(notes.len()), Some(vault.root.display().to_string()), true, "");
        } else {
            emit_ok(&notes, Some(notes.len()), Some(vault.root.display().to_string()), true, "");
        }
    } else {
        for n in &notes {
            println!("# {} [{}]\nStatus: {} | Tags: {}\n", n.meta.title, n.meta.id, n.meta.status, n.meta.tags.join(", "));
            if !meta_only { println!("{}\n", n.body); }
        }
    }
    0
}

fn handle_note(cmd: NoteCmd) -> i32 {
    match cmd {
        NoteCmd::New {
            title, body_text, body_file, body_stdin, tags, parent, note_type, status,
            summary, source, tier, content_type, template, json_output,
        } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let body = if let Some(b) = body_text {
                b
            } else if let Some(bf) = body_file {
                fs::read_to_string(&bf).unwrap_or_default()
            } else if body_stdin {
                let mut s = String::new();
                let _ = io::stdin().read_to_string(&mut s);
                s
            } else if let Some(tpl) = template {
                get_template(&vault, &tpl).unwrap_or_default().replace("{title}", &title).replace("{source}", source.as_deref().unwrap_or(""))
            } else {
                format!("# {}\n", title)
            };

            let id = slugify(&title);
            let mut meta = NoteMeta {
                title: title.clone(),
                id: id.clone(),
                tags: tags.into_iter().flat_map(|t| t.split(',').map(|s| s.trim().to_lowercase()).collect::<Vec<_>>()).filter(|s| !s.is_empty()).collect(),
                created: Utc::now(),
                parent,
                note_type: NoteType::from_str_opt(&note_type).unwrap_or_default(),
                status: NoteStatus::from_str_opt(&status).unwrap_or_default(),
                summary,
                source,
                tier: tier.as_deref().and_then(Tier::from_str_opt),
                content_type: content_type.as_deref().and_then(ContentType::from_str_opt),
                ..Default::default()
            };
            let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
            if let Err(e) = write_note(&vault.root, &rel, &mut meta, &body) {
                return emit_err(&e.to_string(), "WRITE_ERROR", json_output);
            }
            let _ = vault.auto_sync();
            emit_ok(json!({ "id": id, "title": title, "path": rel }), None, Some(vault.root.display().to_string()), json_output, &format!("Created note: {} ({})", id, rel.display()));
            0
        }
        NoteCmd::Show { note_ids, raw, meta, json_output } => handle_note_show(note_ids, raw, meta, json_output),
        NoteCmd::List { status, note_type, tag, parent, tier, content_type, sort, limit, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.auto_sync();
            let mut sql = String::from("SELECT id, title, path, status, type, word_count, created, updated FROM notes WHERE 1=1");
            let mut p: Vec<String> = Vec::new();
            if let Some(s) = status { p.push(s); sql.push_str(&format!(" AND status = ?{}", p.len())); }
            if let Some(nt) = note_type { p.push(nt); sql.push_str(&format!(" AND type = ?{}", p.len())); }
            if let Some(t) = tag { p.push(t.to_lowercase()); sql.push_str(&format!(" AND id IN (SELECT note_id FROM tags WHERE tag = ?{})", p.len())); }
            if let Some(pa) = parent { p.push(pa); sql.push_str(&format!(" AND parent = ?{}", p.len())); }
            if let Some(tr) = tier { p.push(tr); sql.push_str(&format!(" AND tier = ?{}", p.len())); }
            if let Some(ct) = content_type { p.push(ct); sql.push_str(&format!(" AND content_type = ?{}", p.len())); }
            let order = match sort.as_str() {
                "created" => "created DESC",
                "title" => "title ASC",
                "words" => "word_count DESC",
                _ => "COALESCE(updated, created) DESC",
            };
            sql.push_str(&format!(" ORDER BY {} LIMIT {}", order, limit));
            let mut stmt = match vault.db.prepare(&sql) {
                Ok(s) => s,
                Err(e) => return emit_err(&e.to_string(), "DB_ERROR", json_output),
            };
            let rows: Vec<Value> = stmt.query_map(rusqlite::params_from_iter(p.iter()), |r| Ok(json!({
                "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "path": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?, "type": r.get::<_, String>(4)?, "word_count": r.get::<_, i64>(5)?,
                "created": r.get::<_, String>(6)?, "updated": r.get::<_, Option<String>>(7)?,
            }))).ok().map(|it| it.filter_map(|x| x.ok()).collect()).unwrap_or_default();
            let count = rows.len();
            let human = rows.iter().map(|r| format!("- [{}] {} ({}, {}w)", r["id"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or(""), r["status"].as_str().unwrap_or(""), r["word_count"])).collect::<Vec<_>>().join("\n");
            emit_ok(rows, Some(count), Some(vault.root.display().to_string()), json_output, &human);
            0
        }
        NoteCmd::Update { note_id, set_status, add_tag, remove_tag, set_summary, set_parent, set_source, set_tier, set_content_type, deprecate, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.auto_sync();
            let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [&note_id], |r| r.get::<_, String>(0)) else {
                return emit_err(&format!("Note '{}' not found", note_id), "NOT_FOUND", json_output);
            };
            let abs = vault.root.join(&rel);
            match update_note_file(&vault.root, &abs, |meta, _| {
                if let Some(ref s) = set_status { if let Some(st) = NoteStatus::from_str_opt(s) { meta.status = st; } }
                for t in &add_tag { let l = t.to_lowercase(); if !meta.tags.contains(&l) { meta.tags.push(l); } }
                let rem: Vec<String> = remove_tag.iter().map(|t| t.to_lowercase()).collect();
                meta.tags.retain(|t| !rem.contains(t));
                if let Some(ref s) = set_summary { meta.summary = Some(s.clone()); }
                if let Some(ref p) = set_parent { meta.parent = Some(p.clone()); }
                if let Some(ref s) = set_source { meta.source = Some(s.clone()); }
                if let Some(ref t) = set_tier { meta.tier = Tier::from_str_opt(t); }
                if let Some(ref c) = set_content_type { meta.content_type = ContentType::from_str_opt(c); }
                if deprecate { meta.deprecated = true; meta.status = NoteStatus::Deprecated; }
            }) {
                Ok(n) => {
                    let _ = vault.auto_sync();
                    emit_ok(n, None, Some(vault.root.display().to_string()), json_output, &format!("Updated note: {}", note_id));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "UPDATE_ERROR", json_output),
            }
        }
        NoteCmd::Mv { note_id, new_path, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.auto_sync();
            let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [&note_id], |r| r.get::<_, String>(0)) else {
                return emit_err(&format!("Note '{}' not found", note_id), "NOT_FOUND", json_output);
            };
            match move_note_file(&vault.root, &vault.root.join(&rel), Path::new(&new_path)) {
                Ok(_) => {
                    let _ = vault.auto_sync();
                    emit_ok(json!({ "id": note_id, "old_path": rel, "new_path": new_path }), None, Some(vault.root.display().to_string()), json_output, &format!("Moved {} -> {}", rel, new_path));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "MV_ERROR", json_output),
            }
        }
        NoteCmd::Rm { note_id, force: _, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.auto_sync();
            let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [&note_id], |r| r.get::<_, String>(0)) else {
                return emit_err(&format!("Note '{}' not found", note_id), "NOT_FOUND", json_output);
            };
            if let Err(e) = delete_note_file(&vault.root.join(&rel)) {
                return emit_err(&e.to_string(), "RM_ERROR", json_output);
            }
            let _ = vault.auto_sync();
            emit_ok(json!({ "deleted": note_id, "path": rel }), None, Some(vault.root.display().to_string()), json_output, &format!("Deleted note: {}", note_id));
            0
        }
    }
}

fn handle_graph(cmd: GraphCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let _ = vault.auto_sync();
    let vp = Some(vault.root.display().to_string());
    match cmd {
        GraphCmd::Backlinks { note_id, json_output } => {
            let mut stmt = vault.db.prepare("SELECT l.source_id, n.title, n.path, l.line_number, COALESCE(l.context,'') FROM links l JOIN notes n ON l.source_id = n.id WHERE l.target_id = ?1").unwrap();
            let rows: Vec<Value> = stmt.query_map([&note_id], |r| Ok(json!({ "source_id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "path": r.get::<_, String>(2)?, "line": r.get::<_, i64>(3)?, "context": r.get::<_, String>(4)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [[{}]] ({})", r["source_id"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        GraphCmd::Outlinks { note_id, json_output } => {
            let mut stmt = vault.db.prepare("SELECT target_ref, target_id, line_number FROM links WHERE source_id = ?1").unwrap();
            let rows: Vec<Value> = stmt.query_map([&note_id], |r| Ok(json!({ "target_ref": r.get::<_, String>(0)?, "target_id": r.get::<_, Option<String>>(1)?, "line": r.get::<_, i64>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [[{}]] -> {:?}", r["target_ref"].as_str().unwrap_or(""), r["target_id"])).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        GraphCmd::Orphans { json_output } => {
            let mut stmt = vault.db.prepare("SELECT id, title, path FROM notes n WHERE n.type NOT IN ('index','raw') AND n.id NOT IN (SELECT DISTINCT target_id FROM links WHERE target_id IS NOT NULL) AND n.id NOT IN (SELECT DISTINCT source_id FROM links)").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "path": r.get::<_, String>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [{}] {}", r["id"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        GraphCmd::Broken { json_output } => {
            let mut stmt = vault.db.prepare("SELECT source_id, target_ref, line_number FROM links WHERE target_id IS NULL").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({ "source_id": r.get::<_, String>(0)?, "target_ref": r.get::<_, String>(1)?, "line": r.get::<_, i64>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- {} -> [[{}]] (line {})", r["source_id"].as_str().unwrap_or(""), r["target_ref"].as_str().unwrap_or(""), r["line"])).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        GraphCmd::Stub { dry_run, json_output } => {
            let mut stmt = vault.db.prepare("SELECT DISTINCT target_ref FROM links WHERE target_id IS NULL").unwrap();
            let refs: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().filter_map(|x| x.ok()).collect();
            let mut created = Vec::new();
            for tref in &refs {
                let id = slugify(tref);
                if !dry_run {
                    let mut m = NoteMeta { title: tref.clone(), id: id.clone(), status: NoteStatus::Draft, created: Utc::now(), ..Default::default() };
                    let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
                    let _ = write_note(&vault.root, &rel, &mut m, &format!("# {}\n", tref));
                }
                created.push(id);
            }
            if !dry_run { let _ = vault.auto_sync(); }
            emit_ok(&created, Some(created.len()), vp, json_output, &format!("Stubbed {} notes", created.len()));
            0
        }
        GraphCmd::Hubs { limit, json_output } => {
            let mut stmt = vault.db.prepare("SELECT n.id, n.title, COUNT(l.source_id) as c FROM notes n JOIN links l ON l.target_id = n.id GROUP BY n.id ORDER BY c DESC LIMIT ?1").unwrap();
            let rows: Vec<Value> = stmt.query_map([limit as i64], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "inbound": r.get::<_, i64>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [{}] {} ({} inbound)", r["id"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or(""), r["inbound"])).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        GraphCmd::Rank { top, json_output } => {
            match compute_pagerank(&vault, 0.85, 25) {
                Ok(mut entries) => {
                    entries.truncate(top);
                    let human = entries.iter().map(|e| format!("- [{}] {} (score={:.3}, in={}, out={})", e.id, e.title, e.score, e.in_degree, e.out_degree)).collect::<Vec<_>>().join("\n");
                    emit_ok(&entries, Some(entries.len()), vp, json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "RANK_ERROR", json_output),
            }
        }
    }
}

fn handle_index(cmd: IndexCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        IndexCmd::Build { force, json_output } => match build_indexes(&vault, force) {
            Ok(files) => {
                let _ = vault.auto_sync();
                emit_ok(&files, Some(files.len()), vp, json_output, &format!("Built {} index pages", files.len()));
                0
            }
            Err(e) => emit_err(&e.to_string(), "INDEX_ERROR", json_output),
        },
        IndexCmd::List { json_output } => {
            let mut stmt = vault.db.prepare("SELECT id, title, path FROM notes WHERE type = 'index' ORDER BY id").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "path": r.get::<_, String>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [{}] {}", r["id"].as_str().unwrap_or(""), r["path"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        IndexCmd::Show { name, json_output } => handle_note_show(vec![name], false, false, json_output),
    }
}

fn handle_export(cmd: ExportCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let _ = vault.auto_sync();
    match cmd {
        ExportCmd::Json { output_path, pretty, json_output } => {
            let mut stmt = vault.db.prepare("SELECT n.id, n.title, n.path, n.status, n.type, COALESCE(c.body,'') FROM notes n LEFT JOIN note_content c ON n.id = c.note_id").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({
                "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "path": r.get::<_, String>(2)?,
                "status": r.get::<_, String>(3)?, "type": r.get::<_, String>(4)?, "body": r.get::<_, String>(5)?,
            }))).unwrap().filter_map(|x| x.ok()).collect();
            let serialized = if pretty { serde_json::to_string_pretty(&rows).unwrap() } else { serde_json::to_string(&rows).unwrap() };
            if let Some(out) = output_path {
                let _ = fs::write(&out, &serialized);
                emit_ok(json!({ "exported": rows.len(), "output": out }), Some(rows.len()), None, json_output, &format!("Exported {} notes to {}", rows.len(), out));
            } else {
                println!("{}", serialized);
            }
            0
        }
        ExportCmd::Vault { output_path, tag, status, parent, dry_run, json_output } => {
            let mut sql = String::from("SELECT path FROM notes WHERE 1=1");
            let mut p: Vec<String> = Vec::new();
            if let Some(t) = tag { p.push(t.to_lowercase()); sql.push_str(&format!(" AND id IN (SELECT note_id FROM tags WHERE tag = ?{})", p.len())); }
            if let Some(s) = status { p.push(s); sql.push_str(&format!(" AND status = ?{}", p.len())); }
            if let Some(pa) = parent { p.push(pa); sql.push_str(&format!(" AND parent = ?{}", p.len())); }
            let mut stmt = vault.db.prepare(&sql).unwrap();
            let paths: Vec<String> = stmt.query_map(rusqlite::params_from_iter(p.iter()), |r| r.get::<_, String>(0)).unwrap().filter_map(|x| x.ok()).collect();
            let dest_root = Path::new(&output_path);
            if !dry_run {
                for rel in &paths {
                    let dst = dest_root.join(rel);
                    if let Some(parent_dir) = dst.parent() { let _ = fs::create_dir_all(parent_dir); }
                    let _ = fs::copy(vault.root.join(rel), dst);
                }
            }
            emit_ok(json!({ "exported": paths.len(), "output": output_path, "dry_run": dry_run }), Some(paths.len()), None, json_output, &format!("Exported {} notes to {}", paths.len(), output_path));
            0
        }
    }
}

fn handle_config(cmd: ConfigCmd) -> i32 {
    let mut vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        ConfigCmd::Show { json_output } => {
            let s = toml::to_string_pretty(&vault.config).unwrap_or_default();
            emit_ok(&vault.config, None, vp, json_output, &s);
            0
        }
        ConfigCmd::Get { key, json_output } => match vault.config.get_key(&key) {
            Ok(v) => {
                emit_ok(json!({ "key": key, "value": v }), None, vp, json_output, &format!("{}", v));
                0
            }
            Err(e) => emit_err(&e.to_string(), "CONFIG_ERROR", json_output),
        },
        ConfigCmd::Set { key, value, json_output } => {
            if let Err(e) = vault.config.set_key(&key, &value) {
                return emit_err(&e.to_string(), "CONFIG_ERROR", json_output);
            }
            let cfg_path = vault.config_path();
            if let Err(e) = vault.config.save(&cfg_path) {
                return emit_err(&e.to_string(), "CONFIG_ERROR", json_output);
            }
            emit_ok(json!({ "key": key, "value": value }), None, vp, json_output, &format!("Set {} = {}", key, value));
            0
        }
        ConfigCmd::AgentDocs { json_output } => match generate_agent_docs(&vault) {
            Ok(files) => {
                let paths: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
                emit_ok(&paths, Some(paths.len()), vp, json_output, &format!("Generated: {}", paths.join(", ")));
                0
            }
            Err(e) => emit_err(&e.to_string(), "DOCS_ERROR", json_output),
        },
    }
}

fn handle_topic(cmd: TopicCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let _ = vault.auto_sync();
    let vp = Some(vault.root.display().to_string());
    match cmd {
        TopicCmd::List { json_output } | TopicCmd::Tree { depth: _, json_output } => {
            let mut stmt = vault.db.prepare("SELECT COALESCE(parent, '(root)'), COUNT(*) FROM notes GROUP BY parent ORDER BY COUNT(*) DESC").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({ "topic": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- {} ({} notes)", r["topic"].as_str().unwrap_or(""), r["count"])).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        TopicCmd::Show { topic, json_output } => {
            let mut stmt = vault.db.prepare("SELECT id, title, status FROM notes WHERE parent = ?1 ORDER BY title").unwrap();
            let rows: Vec<Value> = stmt.query_map([&topic], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "status": r.get::<_, String>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            let human = rows.iter().map(|r| format!("- [{}] {} ({})", r["id"].as_str().unwrap_or(""), r["title"].as_str().unwrap_or(""), r["status"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
    }
}
