use crate::core::patterns::sha256_hex;
use crate::core::vault::Vault;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimInput {
    pub note_id: String,
    pub claim: String,
    #[serde(default)]
    pub quoted_support: Option<String>,
    #[serde(default)]
    pub numbers: Option<Value>,
    #[serde(default)]
    pub confidence: Option<String>,
    #[serde(default)]
    pub evidence_type: Option<String>,
    #[serde(default)]
    pub stance_target: Option<String>,
    #[serde(default)]
    pub stance: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimRow {
    pub id: i64,
    pub note_id: String,
    pub claim: String,
    pub quoted_support: Option<String>,
    pub numbers: Option<String>,
    pub confidence: Option<String>,
    pub evidence_type: Option<String>,
    pub stance_target: Option<String>,
    pub stance: Option<String>,
    pub vault_tag: Option<String>,
    pub ingested_at: String,
}

pub fn ingest_claims_from_files(
    vault: &Vault,
    paths: &[String],
    vault_tag: Option<&str>,
) -> Result<usize> {
    let mut inserted = 0usize;
    let now = Utc::now().to_rfc3339();

    for p in paths {
        let raw = fs::read_to_string(Path::new(p))?;
        let items: Vec<ClaimInput> = if raw.trim_start().starts_with('[') {
            serde_json::from_str(&raw)?
        } else {
            raw.lines()
                .filter(|l| !l.trim().is_empty())
                .filter_map(|l| serde_json::from_str::<ClaimInput>(l).ok())
                .collect()
        };

        for c in items {
            let hash = sha256_hex(&c.claim.to_lowercase());
            let numbers_str = c.numbers.map(|v| v.to_string());
            let changed = vault.db.execute(
                r#"
                INSERT OR IGNORE INTO claims
                (note_id, claim, claim_hash, quoted_support, numbers, confidence, evidence_type, stance_target, stance, vault_tag, ingested_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                "#,
                params![
                    c.note_id,
                    c.claim,
                    hash,
                    c.quoted_support,
                    numbers_str,
                    c.confidence,
                    c.evidence_type,
                    c.stance_target,
                    c.stance,
                    vault_tag,
                    now,
                ],
            )?;
            if changed > 0 {
                let claim_id = vault.db.last_insert_rowid();
                vault.db.execute(
                    "INSERT INTO claims_fts (claim_id, claim, quoted_support) VALUES (?1, ?2, ?3)",
                    params![claim_id.to_string(), c.claim, c.quoted_support.unwrap_or_default()],
                )?;
                inserted += 1;
            }
        }
    }
    Ok(inserted)
}

pub fn list_claims(
    vault: &Vault,
    note: Option<&str>,
    vault_tag: Option<&str>,
    limit: usize,
) -> Result<Vec<ClaimRow>> {
    let mut sql = String::from(
        "SELECT id, note_id, claim, quoted_support, numbers, confidence, evidence_type, stance_target, stance, vault_tag, ingested_at FROM claims WHERE 1=1",
    );
    let mut p: Vec<String> = Vec::new();
    if let Some(n) = note {
        p.push(n.to_string());
        sql.push_str(&format!(" AND note_id = ?{}", p.len()));
    }
    if let Some(t) = vault_tag {
        p.push(t.to_string());
        sql.push_str(&format!(" AND vault_tag = ?{}", p.len()));
    }
    sql.push_str(&format!(" ORDER BY id DESC LIMIT {}", limit));

    let mut stmt = vault.db.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(p.iter()), |r| {
        Ok(ClaimRow {
            id: r.get(0)?,
            note_id: r.get(1)?,
            claim: r.get(2)?,
            quoted_support: r.get(3)?,
            numbers: r.get(4)?,
            confidence: r.get(5)?,
            evidence_type: r.get(6)?,
            stance_target: r.get(7)?,
            stance: r.get(8)?,
            vault_tag: r.get(9)?,
            ingested_at: r.get(10)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

pub fn search_claims(vault: &Vault, query: &str, limit: usize) -> Result<Vec<ClaimRow>> {
    let mut stmt = vault.db.prepare(
        r#"
        SELECT c.id, c.note_id, c.claim, c.quoted_support, c.numbers, c.confidence,
               c.evidence_type, c.stance_target, c.stance, c.vault_tag, c.ingested_at
        FROM claims_fts f
        JOIN claims c ON CAST(f.claim_id AS INTEGER) = c.id
        WHERE claims_fts MATCH ?1
        ORDER BY bm25(claims_fts)
        LIMIT ?2
        "#,
    )?;
    let rows = stmt.query_map(params![query, limit as i64], |r| {
        Ok(ClaimRow {
            id: r.get(0)?,
            note_id: r.get(1)?,
            claim: r.get(2)?,
            quoted_support: r.get(3)?,
            numbers: r.get(4)?,
            confidence: r.get(5)?,
            evidence_type: r.get(6)?,
            stance_target: r.get(7)?,
            stance: r.get(8)?,
            vault_tag: r.get(9)?,
            ingested_at: r.get(10)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

pub fn claims_targets(vault: &Vault, vault_tag: Option<&str>, min_sources: usize) -> Result<Vec<Value>> {
    let claims = list_claims(vault, None, vault_tag, 10_000)?;
    let mut by_target: BTreeMap<String, Vec<ClaimRow>> = BTreeMap::new();
    for c in claims {
        if let Some(ref t) = c.stance_target {
            if !t.trim().is_empty() {
                by_target.entry(t.clone()).or_default().push(c);
            }
        }
    }
    let mut out = Vec::new();
    for (target, rows) in by_target {
        let unique_notes: std::collections::HashSet<&str> =
            rows.iter().map(|r| r.note_id.as_str()).collect();
        if unique_notes.len() >= min_sources {
            let mut stances: BTreeMap<String, usize> = BTreeMap::new();
            for r in &rows {
                let s = r.stance.clone().unwrap_or_else(|| "unspecified".into());
                *stances.entry(s).or_insert(0) += 1;
            }
            out.push(json!({
                "target": target,
                "sources": unique_notes.len(),
                "claims": rows.len(),
                "stances": stances,
            }));
        }
    }
    Ok(out)
}

pub fn claims_matrix_markdown(vault: &Vault, vault_tag: Option<&str>) -> Result<String> {
    let targets = claims_targets(vault, vault_tag, 1)?;
    let mut md = String::from("# Claims Stance Matrix\n\n| Target | Sources | Claims | Stances |\n|---|---:|---:|---|\n");
    for t in targets {
        md.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            t["target"].as_str().unwrap_or(""),
            t["sources"].as_u64().unwrap_or(0),
            t["claims"].as_u64().unwrap_or(0),
            t["stances"],
        ));
    }
    Ok(md)
}
