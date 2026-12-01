use crate::core::vault::Vault;
use anyhow::{anyhow, Result};
use regex::Regex;
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct CitationBinding {
    pub index: usize,
    pub sentence: String,
    pub cited_ids: Vec<String>,
    pub missing_ids: Vec<String>,
}

pub fn extract_citations(
    vault: &Vault,
    report_path: &Path,
    sample_rate: f64,
) -> Result<Vec<CitationBinding>> {
    if !report_path.exists() {
        return Err(anyhow!("Report not found: {}", report_path.display()));
    }
    let text = fs::read_to_string(report_path)?;
    let re_cite = Regex::new(r"\[\[([^\[\]|#]+)(?:[|#][^\[\]]*)?\]\]")?;

    let mut out = Vec::new();
    let mut idx = 0usize;
    let step = if sample_rate > 0.0 && sample_rate < 1.0 {
        (1.0 / sample_rate).round().max(1.0) as usize
    } else {
        1
    };

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.contains("[[") {
            continue;
        }
        let mut cited = Vec::new();
        let mut missing = Vec::new();
        for cap in re_cite.captures_iter(trimmed) {
            let id = cap[1].trim().to_string();
            if cited.contains(&id) {
                continue;
            }
            let exists: Option<String> = vault
                .db
                .query_row("SELECT id FROM notes WHERE id = ?1", [&id], |r| r.get(0))
                .optional()?;
            if exists.is_none() {
                missing.push(id.clone());
            }
            cited.push(id);
        }
        if !cited.is_empty() {
            if idx % step == 0 {
                out.push(CitationBinding {
                    index: idx + 1,
                    sentence: trimmed.to_string(),
                    cited_ids: cited,
                    missing_ids: missing,
                });
            }
            idx += 1;
        }
    }
    Ok(out)
}
