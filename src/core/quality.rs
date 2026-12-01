use crate::core::graphrank::compute_pagerank;
use crate::core::independence::analyze_independence;
use crate::core::vault::Vault;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};

pub fn score_sources(vault: &Vault, tag: Option<&str>, limit: usize) -> Result<Value> {
    let _ = compute_pagerank(vault, 0.85, 25)?;
    let _ = analyze_independence(vault, tag)?;

    let r = &vault.config.ranking;
    let rows: Vec<(String, String, Option<String>, Option<f64>, Option<i64>, Option<f64>, Option<i64>)> =
        if let Some(t) = tag {
            let mut stmt = vault.db.prepare(
                "SELECT n.id, n.title, n.tier, n.utility_score, n.citation_count, n.centrality_score, n.is_retracted
                 FROM notes n JOIN tags tg ON n.id = tg.note_id WHERE tg.tag = ?1",
            )?;
            let _res = stmt.query_map([t], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })?
            .filter_map(|x| x.ok())
            .collect();
            _res
        } else {
            let mut stmt = vault.db.prepare(
                "SELECT id, title, tier, utility_score, citation_count, centrality_score, is_retracted FROM notes",
            )?;
            let _res = stmt.query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })?
            .filter_map(|x| x.ok())
            .collect();
            _res
        };

    let mut scored = Vec::new();
    for (id, title, tier, utility, cites, cent, retracted) in rows {
        let tier_val = match tier.as_deref() {
            Some("ground_truth") => r.tier_ground_truth,
            Some("institutional") => r.tier_institutional,
            Some("practitioner") => r.tier_practitioner,
            Some("commentary") => r.tier_commentary,
            _ => r.tier_unknown,
        };
        let util_norm = (utility.unwrap_or(9.0) / 18.0).clamp(0.0, 1.0);
        let auth_norm = cites
            .map(|c| ((c.max(0) as f64 + 1.0).log10() / 4.0).clamp(0.0, 1.0))
            .unwrap_or(0.5);
        let cent_norm = cent.unwrap_or(0.0).clamp(0.0, 1.0);

        let mut q = r.w_tier * tier_val
            + r.w_utility * util_norm
            + r.w_authority * auth_norm
            + r.w_centrality * cent_norm;
        if retracted == Some(1) {
            q = q.min(r.retraction_floor);
        }

        vault.db.execute(
            "UPDATE notes SET authority_score = ?1, quality_score = ?2 WHERE id = ?3",
            params![auth_norm, q, id],
        )?;
        scored.push(json!({
            "id": id,
            "title": title,
            "tier": tier,
            "quality_score": (q * 1000.0).round() / 1000.0,
            "authority_score": (auth_norm * 1000.0).round() / 1000.0,
            "centrality_score": (cent_norm * 1000.0).round() / 1000.0,
            "is_retracted": retracted == Some(1),
        }));
    }

    scored.sort_by(|a, b| {
        b["quality_score"]
            .as_f64()
            .unwrap_or(0.0)
            .partial_cmp(&a["quality_score"].as_f64().unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let total = scored.len();
    scored.truncate(limit);
    Ok(json!({ "scored": total, "top": scored }))
}
