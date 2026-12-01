use crate::core::note::write_note;
use crate::core::vault::Vault;
use crate::models::{NoteMeta, NoteStatus, NoteType};
use anyhow::Result;
use chrono::Utc;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn build_indexes(vault: &Vault, _force: bool) -> Result<Vec<String>> {
    vault.auto_sync()?;
    let mut created = Vec::new();

    // Main vault index
    let notes: Vec<(String, String, String, String)> = {
        let mut stmt = vault.db.prepare(
            "SELECT id, title, status, type FROM notes WHERE type != 'index' ORDER BY updated DESC, created DESC",
        )?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let mut body = format!("# {} — Index\n\nTotal notes: {}\n\n", vault.config.name, notes.len());
    for (id, title, status, ntype) in &notes {
        body.push_str(&format!("- [[{}|{}]] (`{}`, `{}`)\n", id, title, status, ntype));
    }

    let mut meta = NoteMeta {
        title: format!("{} Index", vault.config.name),
        id: "_index".into(),
        status: NoteStatus::Evergreen,
        note_type: NoteType::Index,
        created: Utc::now(),
        updated: Some(Utc::now()),
        ..Default::default()
    };
    let rel = PathBuf::from(&vault.config.research_dir).join("_index.md");
    write_note(&vault.root, &rel, &mut meta, &body)?;
    created.push(rel.to_string_lossy().to_string());

    // Tag index pages
    let mut by_tag: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    {
        let mut stmt = vault.db.prepare(
            "SELECT t.tag, n.id, n.title FROM tags t JOIN notes n ON t.note_id = n.id WHERE n.type != 'index' ORDER BY t.tag, n.title",
        )?;
        for r in stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .flatten()
        {
            by_tag.entry(r.0).or_default().push((r.1, r.2));
        }
    }

    for (tag, items) in by_tag {
        if items.len() < 2 {
            continue;
        }
        let mut tbody = format!("# Tag: #{}\n\n", tag);
        for (id, title) in &items {
            tbody.push_str(&format!("- [[{}|{}]]\n", id, title));
        }
        let safe_tag = tag.replace(['/', '\\', ' '], "-");
        let mut tmeta = NoteMeta {
            title: format!("Tag: {}", tag),
            id: format!("_tag-{}", safe_tag),
            status: NoteStatus::Evergreen,
            note_type: NoteType::Index,
            tags: vec![tag.clone()],
            created: Utc::now(),
            updated: Some(Utc::now()),
            ..Default::default()
        };
        let trel = PathBuf::from(&vault.config.research_dir)
            .join("_tags")
            .join(format!("{}.md", safe_tag));
        write_note(&vault.root, &trel, &mut tmeta, &tbody)?;
        created.push(trel.to_string_lossy().to_string());
    }

    Ok(created)
}
