use crate::core::vault::Vault;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize)]
pub struct DuplicatePair {
    pub id_a: String,
    pub title_a: String,
    pub id_b: String,
    pub title_b: String,
    pub similarity: f64,
}

fn shingles(text: &str, k: usize) -> HashSet<String> {
    let words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();
    if words.len() < k {
        return words.into_iter().collect();
    }
    words.windows(k).map(|w| w.join(" ")).collect()
}

pub fn find_duplicates(vault: &Vault, threshold: f64, limit: usize) -> Result<Vec<DuplicatePair>> {
    vault.auto_sync()?;
    let k = vault.config.dedup.shingle_size.max(1);
    let rows: Vec<(String, String, String)> = {
        let mut stmt = vault.db.prepare(
            "SELECT n.id, n.title, COALESCE(c.body_plain, '') FROM notes n LEFT JOIN note_content c ON n.id = c.note_id WHERE n.type != 'index'",
        )?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let sets: Vec<(String, String, HashSet<String>)> = rows
        .into_iter()
        .map(|(id, title, body)| {
            let s = shingles(&format!("{} {}", title, body), k);
            (id, title, s)
        })
        .collect();

    let mut pairs = Vec::new();
    for i in 0..sets.len() {
        for j in (i + 1)..sets.len() {
            let a = &sets[i].2;
            let b = &sets[j].2;
            if a.is_empty() || b.is_empty() {
                continue;
            }
            let inter = a.intersection(b).count() as f64;
            let union = (a.len() + b.len()) as f64 - inter;
            let sim = if union > 0.0 { inter / union } else { 0.0 };
            if sim >= threshold {
                pairs.push(DuplicatePair {
                    id_a: sets[i].0.clone(),
                    title_a: sets[i].1.clone(),
                    id_b: sets[j].0.clone(),
                    title_b: sets[j].1.clone(),
                    similarity: (sim * 1000.0).round() / 1000.0,
                });
            }
        }
    }
    pairs.sort_by(|a, b| b.similarity.partial_cmp(&a.similarity).unwrap_or(std::cmp::Ordering::Equal));
    pairs.truncate(limit);
    Ok(pairs)
}
