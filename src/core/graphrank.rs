use crate::core::vault::Vault;
use anyhow::Result;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize)]
pub struct RankEntry {
    pub id: String,
    pub title: String,
    pub score: f64,
    pub in_degree: usize,
    pub out_degree: usize,
}

pub fn compute_pagerank(vault: &Vault, damping: f64, iterations: usize) -> Result<Vec<RankEntry>> {
    let mut nodes: Vec<(String, String)> = Vec::new();
    {
        let mut stmt = vault.db.prepare("SELECT id, title FROM notes")?;
        for r in stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .flatten()
        {
            nodes.push(r);
        }
    }
    let n = nodes.len();
    if n == 0 {
        return Ok(Vec::new());
    }

    let id_set: HashSet<String> = nodes.iter().map(|(id, _)| id.clone()).collect();
    let mut out_adj: HashMap<String, Vec<String>> = HashMap::new();
    let mut in_deg: HashMap<String, usize> = HashMap::new();
    {
        let mut stmt = vault
            .db
            .prepare("SELECT DISTINCT source_id, target_id FROM links WHERE target_id IS NOT NULL")?;
        for r in stmt
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .flatten()
        {
            if id_set.contains(&r.0) && id_set.contains(&r.1) && r.0 != r.1 {
                out_adj.entry(r.0).or_default().push(r.1.clone());
                *in_deg.entry(r.1).or_insert(0) += 1;
            }
        }
    }

    let init_val = 1.0 / (n as f64);
    let mut rank: HashMap<String, f64> = nodes.iter().map(|(id, _)| (id.clone(), init_val)).collect();

    for _ in 0..iterations {
        let mut next: HashMap<String, f64> =
            nodes.iter().map(|(id, _)| (id.clone(), (1.0 - damping) / (n as f64))).collect();
        let mut sink_sum = 0.0;
        for (id, _) in &nodes {
            let r = rank[id];
            match out_adj.get(id) {
                Some(targets) if !targets.is_empty() => {
                    let share = damping * r / (targets.len() as f64);
                    for t in targets {
                        if let Some(entry) = next.get_mut(t) {
                            *entry += share;
                        }
                    }
                }
                _ => sink_sum += r,
            }
        }
        let sink_share = damping * sink_sum / (n as f64);
        for v in next.values_mut() {
            *v += sink_share;
        }
        rank = next;
    }

    let max_r = rank.values().cloned().fold(0.0f64, f64::max).max(1e-9);
    let mut entries = Vec::new();
    for (id, title) in nodes {
        let norm = rank[&id] / max_r;
        vault.db.execute(
            "UPDATE notes SET centrality_score = ?1 WHERE id = ?2",
            params![norm, id],
        )?;
        entries.push(RankEntry {
            id: id.clone(),
            title,
            score: norm,
            in_degree: *in_deg.get(&id).unwrap_or(&0),
            out_degree: out_adj.get(&id).map(|v| v.len()).unwrap_or(0),
        });
    }
    entries.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(entries)
}
