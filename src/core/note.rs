use crate::core::frontmatter::{parse_frontmatter, serialize_frontmatter};
use crate::core::patterns::{extract_domain, extract_wikilinks, sha256_hex, strip_markdown, word_count};
use crate::models::{slugify, Note, NoteMeta};
use anyhow::{anyhow, Result};
use chrono::Utc;
use std::fs;
use std::path::{Path, PathBuf};

pub fn read_note(vault_root: &Path, abs_path: &Path) -> Result<Note> {
    let raw = fs::read_to_string(abs_path)?;
    let rel = abs_path
        .strip_prefix(vault_root)
        .unwrap_or(abs_path)
        .to_string_lossy()
        .replace('\\', "/");
    let stem = abs_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("untitled");

    let has_fm = raw.trim_start_matches('\u{feff}').starts_with("---\n")
        || raw.trim_start_matches('\u{feff}').starts_with("---\r\n");
    let parsed = parse_frontmatter(&raw, stem);
    let plain = strip_markdown(&parsed.body);
    let wc = word_count(&plain);
    let links = extract_wikilinks(&parsed.body)
        .into_iter()
        .map(|l| l.target_ref)
        .collect();

    Ok(Note {
        meta: parsed.meta,
        body: parsed.body,
        path: rel,
        frontmatter_broken: parsed.broken,
        id_declared: parsed.id_declared,
        content_hash: sha256_hex(&raw),
        word_count: wc,
        outgoing_links: links,
        meta_derived: !has_fm,
    })
}

pub fn write_note(
    vault_root: &Path,
    rel_path: &Path,
    meta: &mut NoteMeta,
    body: &str,
) -> Result<PathBuf> {
    if meta.id.is_empty() {
        meta.id = slugify(&meta.title);
    }
    if let Some(ref src) = meta.source {
        if meta.source_domain.is_none() {
            meta.source_domain = extract_domain(src);
        }
    }
    let abs_path = vault_root.join(rel_path);
    if let Some(parent) = abs_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let fm = serialize_frontmatter(meta)?;
    let full = if body.is_empty() {
        fm
    } else {
        format!("{}\n{}\n", fm, body.trim_end())
    };
    let tmp = abs_path.with_extension("md.tmp");
    fs::write(&tmp, full)?;
    fs::rename(&tmp, &abs_path)?;
    Ok(abs_path)
}

pub fn update_note_file(
    vault_root: &Path,
    abs_path: &Path,
    mutator: impl FnOnce(&mut NoteMeta, &mut String),
) -> Result<Note> {
    let mut note = read_note(vault_root, abs_path)?;
    mutator(&mut note.meta, &mut note.body);
    note.meta.updated = Some(Utc::now());
    let rel = PathBuf::from(&note.path);
    write_note(vault_root, &rel, &mut note.meta, &note.body)?;
    read_note(vault_root, abs_path)
}

pub fn move_note_file(vault_root: &Path, old_abs: &Path, new_rel: &Path) -> Result<PathBuf> {
    let new_abs = vault_root.join(new_rel);
    if new_abs.exists() {
        return Err(anyhow!("Destination already exists: {}", new_rel.display()));
    }
    if let Some(parent) = new_abs.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(old_abs, &new_abs)?;
    Ok(new_abs)
}

pub fn delete_note_file(abs_path: &Path) -> Result<()> {
    if abs_path.exists() {
        fs::remove_file(abs_path)?;
    }
    Ok(())
}
