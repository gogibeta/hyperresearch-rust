use crate::core::patterns::extract_domain;
use crate::core::vault::Vault;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashMap;

pub fn analyze_independence(vault: &Vault, tag: Option<&str>) -> Result<Value> {
    let rows: Vec<(String, Option<String>)> = if let Some(t) = tag {
        let mut stmt = vault.db.prepare(
            "SELECT n.id, n.source FROM notes n JOIN tags tg ON n.id = tg.note_id WHERE tg.tag = ?1 AND n.source IS NOT NULL",
        )?;
        let _res = stmt.query_map([t], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    } else {
        let mut stmt = vault.db.prepare("SELECT id, source FROM notes WHERE source IS NOT NULL")?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let mut domain_counts: HashMap<String, usize> = HashMap::new();
    let mut note_domains: Vec<(String, String)> = Vec::new();
    for (id, src) in &rows {
        let dom = src
            .as_deref()
            .and_then(extract_domain)
            .unwrap_or_else(|| "unknown".into());
        *domain_counts.entry(dom.clone()).or_insert(0) += 1;
        note_domains.push((id.clone(), dom));
    }

    for (id, dom) in &note_domains {
        let c = *domain_counts.get(dom).unwrap_or(&1) as f64;
        let score = 1.0 / c.sqrt();
        vault.db.execute(
            "UPDATE notes SET independence = ?1 WHERE id = ?2",
            params![score, id],
        )?;
    }

    let total = rows.len();
    let unique_domains = domain_counts.len();
    let mut top_domains: Vec<(String, usize)> = domain_counts.into_iter().collect();
    top_domains.sort_by(|a, b| b.1.cmp(&a.1));
    top_domains.truncate(15);

    Ok(json!({
        "total_sources": total,
        "unique_domains": unique_domains,
        "diversity_ratio": if total > 0 { unique_domains as f64 / total as f64 } else { 0.0 },
        "top_domains": top_domains.into_iter().map(|(d, c)| json!({"domain": d, "count": c})).collect::<Vec<_>>(),
    }))
}
