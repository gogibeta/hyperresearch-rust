use crate::core::vault::Vault;
use anyhow::{anyhow, Result};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct EscalationItem {
    pub id: i64,
    pub url: String,
    pub reason: String,
    pub suggested_by: Option<String>,
    pub utility_score: Option<f64>,
    pub vault_tag: Option<String>,
    pub status: String,
    pub attempts: i64,
    pub note_id: Option<String>,
    pub claimed_by: Option<String>,
    pub detail: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

pub fn list_escalations(
    vault: &Vault,
    status: Option<&str>,
    tag: Option<&str>,
    limit: usize,
) -> Result<Vec<EscalationItem>> {
    let mut sql = String::from(
        "SELECT id, url, reason, suggested_by, utility_score, vault_tag, status, attempts, note_id, claimed_by, detail, created_at, updated_at FROM escalations WHERE 1=1",
    );
    let mut p: Vec<String> = Vec::new();
    if let Some(st) = status {
        p.push(st.to_string());
        sql.push_str(&format!(" AND status = ?{}", p.len()));
    }
    if let Some(t) = tag {
        p.push(t.to_string());
        sql.push_str(&format!(" AND vault_tag = ?{}", p.len()));
    }
    sql.push_str(&format!(" ORDER BY COALESCE(utility_score, 0) DESC, id ASC LIMIT {}", limit));
    let mut stmt = vault.db.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(p.iter()), |r| {
        Ok(EscalationItem {
            id: r.get(0)?,
            url: r.get(1)?,
            reason: r.get(2)?,
            suggested_by: r.get(3)?,
            utility_score: r.get(4)?,
            vault_tag: r.get(5)?,
            status: r.get(6)?,
            attempts: r.get(7)?,
            note_id: r.get(8)?,
            claimed_by: r.get(9)?,
            detail: r.get(10)?,
            created_at: r.get(11)?,
            updated_at: r.get(12)?,
        })
    })?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

pub fn add_escalation(
    vault: &Vault,
    url: &str,
    reason: &str,
    tag: Option<&str>,
    utility: Option<f64>,
    suggested_by: Option<&str>,
    detail: Option<&str>,
) -> Result<i64> {
    let now = Utc::now().to_rfc3339();
    vault.db.execute(
        r#"
        INSERT INTO escalations (url, reason, suggested_by, utility_score, vault_tag, status, attempts, detail, created_at, updated_at)
        VALUES (?1, ?2, ?3, ?4, ?5, 'queued', 0, ?6, ?7, ?7)
        ON CONFLICT(url, vault_tag) DO UPDATE SET
            reason=excluded.reason,
            utility_score=COALESCE(excluded.utility_score, escalations.utility_score),
            detail=COALESCE(excluded.detail, escalations.detail),
            updated_at=excluded.updated_at
        "#,
        params![url, reason, suggested_by, utility, tag, detail, now],
    )?;
    Ok(vault.db.last_insert_rowid())
}

pub fn claim_next(vault: &Vault, claimed_by: &str, tag: Option<&str>) -> Result<Option<EscalationItem>> {
    let items = list_escalations(vault, Some("queued"), tag, 1)?;
    let Some(mut item) = items.into_iter().next() else {
        return Ok(None);
    };
    let now = Utc::now().to_rfc3339();
    vault.db.execute(
        "UPDATE escalations SET status = 'in_progress', claimed_by = ?1, attempts = attempts + 1, updated_at = ?2 WHERE id = ?3",
        params![claimed_by, now, item.id],
    )?;
    item.status = "in_progress".into();
    item.claimed_by = Some(claimed_by.to_string());
    item.attempts += 1;
    item.updated_at = now;
    Ok(Some(item))
}

pub fn mark_escalation(
    vault: &Vault,
    item_id: i64,
    status: &str,
    note_id: Option<&str>,
    detail: Option<&str>,
) -> Result<()> {
    let exists: Option<i64> = vault
        .db
        .query_row("SELECT id FROM escalations WHERE id = ?1", [item_id], |r| r.get(0))
        .optional()?;
    if exists.is_none() {
        return Err(anyhow!("Escalation item {} not found", item_id));
    }
    let now = Utc::now().to_rfc3339();
    vault.db.execute(
        "UPDATE escalations SET status = ?1, note_id = COALESCE(?2, note_id), detail = COALESCE(?3, detail), updated_at = ?4 WHERE id = ?5",
        params![status, note_id, detail, now, item_id],
    )?;
    Ok(())
}
