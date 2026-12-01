use crate::core::note::{read_note, write_note};
use crate::core::vault::Vault;
use anyhow::Result;
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct LinkSuggestion {
    pub source_id: String,
    pub target_id: String,
    pub matched_term: String,
    pub applied: bool,
}

pub fn auto_link(
    vault: &Vault,
    tag_filter: Option<&str>,
    note_ids: &[String],
    dry_run: bool,
) -> Result<Vec<LinkSuggestion>> {
    vault.auto_sync()?;

    let all_targets: Vec<(String, String)> = {
        let mut stmt = vault.db.prepare("SELECT id, title FROM notes WHERE length(title) >= 4")?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let candidates: Vec<(String, String)> = if !note_ids.is_empty() {
        let mut out = Vec::new();
        for id in note_ids {
            if let Ok(path) = vault
                .db
                .query_row("SELECT path FROM notes WHERE id = ?1", [id], |r| r.get::<_, String>(0))
            {
                out.push((id.clone(), path));
            }
        }
        out
    } else if let Some(t) = tag_filter {
        let mut stmt = vault.db.prepare(
            "SELECT n.id, n.path FROM notes n JOIN tags tg ON n.id = tg.note_id WHERE tg.tag = ?1",
        )?;
        let _res = stmt.query_map([t], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    } else {
        let mut stmt = vault.db.prepare("SELECT id, path FROM notes WHERE type != 'index'")?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let mut suggestions = Vec::new();
    for (src_id, rel_path) in candidates {
        let abs = vault.root.join(&rel_path);
        let Ok(mut note) = read_note(&vault.root, &abs) else { continue };
        let mut modified = false;

        for (tid, title) in &all_targets {
            if tid == &src_id {
                continue;
            }
            if note.body.contains(&format!("[[{}]]", tid))
                || note.body.contains(&format!("[[{}|", tid))
            {
                continue;
            }
            if let Some(pos) = note.body.find(title.as_str()) {
                // Skip if already inside [[...]]
                let before = &note.body[..pos];
                if before.rfind("[[").map(|o| before.rfind("]]").map(|c| o > c).unwrap_or(true)).unwrap_or(false) {
                    continue;
                }
                suggestions.push(LinkSuggestion {
                    source_id: src_id.clone(),
                    target_id: tid.clone(),
                    matched_term: title.clone(),
                    applied: !dry_run,
                });
                if !dry_run {
                    let replacement = format!("[[{}|{}]]", tid, title);
                    note.body.replace_range(pos..pos + title.len(), &replacement);
                    modified = true;
                }
            }
        }
        if modified && !dry_run {
            let rel = PathBuf::from(&rel_path);
            let _ = write_note(&vault.root, &rel, &mut note.meta, &note.body);
        }
    }
    Ok(suggestions)
}
