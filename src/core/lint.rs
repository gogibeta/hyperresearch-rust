use crate::core::vault::Vault;
use anyhow::Result;
use chrono::{Duration, Utc};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct LintIssue {
    pub rule: String,
    pub severity: String,
    pub note_id: Option<String>,
    pub path: Option<String>,
    pub message: String,
}

pub fn run_lint(vault: &Vault, rule_filter: Option<&str>) -> Result<Vec<LintIssue>> {
    vault.auto_sync()?;
    let mut issues = Vec::new();
    let matches_rule = |r: &str| rule_filter.map(|f| f == r).unwrap_or(true);

    // 1. broken-links
    if matches_rule("broken-links") {
        let mut stmt = vault.db.prepare(
            "SELECT l.source_id, n.path, l.target_ref, l.line_number
             FROM links l LEFT JOIN notes n ON l.source_id = n.id
             WHERE l.target_id IS NULL",
        )?;
        for r in stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            })?
            .flatten()
        {
            issues.push(LintIssue {
                rule: "broken-links".into(),
                severity: "error".into(),
                note_id: Some(r.0),
                path: r.1,
                message: format!("Broken wiki-link [[{}]] at line {}", r.2, r.3),
            });
        }
    }

    // 2. orphans
    if matches_rule("orphans") {
        let mut stmt = vault.db.prepare(
            r#"
            SELECT id, path, title FROM notes n
            WHERE n.type NOT IN ('index', 'raw')
              AND n.id NOT IN (SELECT DISTINCT target_id FROM links WHERE target_id IS NOT NULL)
              AND n.id NOT IN (SELECT DISTINCT source_id FROM links)
            "#,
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
            issues.push(LintIssue {
                rule: "orphans".into(),
                severity: "warning".into(),
                note_id: Some(r.0),
                path: Some(r.1),
                message: format!("Orphan note '{}' has no incoming or outgoing links", r.2),
            });
        }
    }

    // 3. empty-body
    if matches_rule("empty-body") {
        let mut stmt = vault
            .db
            .prepare("SELECT id, path, title FROM notes WHERE word_count = 0 AND type != 'index'")?;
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
            issues.push(LintIssue {
                rule: "empty-body".into(),
                severity: "warning".into(),
                note_id: Some(r.0),
                path: Some(r.1),
                message: format!("Note '{}' has an empty body", r.2),
            });
        }
    }

    // 4. stale-review
    if matches_rule("stale-review") {
        let cutoff = (Utc::now() - Duration::days(vault.config.lint.stale_review_days)).to_rfc3339();
        let mut stmt = vault.db.prepare(
            "SELECT id, path, title, reviewed FROM notes WHERE status = 'evergreen' AND reviewed IS NOT NULL AND reviewed < ?1",
        )?;
        for r in stmt
            .query_map([&cutoff], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })?
            .flatten()
        {
            issues.push(LintIssue {
                rule: "stale-review".into(),
                severity: "info".into(),
                note_id: Some(r.0),
                path: Some(r.1),
                message: format!("Evergreen note '{}' was last reviewed on {}", r.2, r.3),
            });
        }
    }

    // 5. retracted-sources
    if matches_rule("retracted-sources") {
        let mut stmt = vault
            .db
            .prepare("SELECT id, path, title FROM notes WHERE is_retracted = 1")?;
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
            issues.push(LintIssue {
                rule: "retracted-sources".into(),
                severity: "error".into(),
                note_id: Some(r.0),
                path: Some(r.1),
                message: format!("Source note '{}' is flagged as retracted", r.2),
            });
        }
    }

    Ok(issues)
}
