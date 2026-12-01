use crate::core::embed::{cosine_similarity, decode_f32_vec, embed_text};
use crate::core::vault::Vault;
use crate::models::SearchResult;
use anyhow::Result;
use rusqlite::types::Value as SqlVal;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub query: Option<String>,
    pub tag: Vec<String>,
    pub status: Option<String>,
    pub note_type: Option<String>,
    pub tier: Option<String>,
    pub content_type: Option<String>,
    pub doi: Option<String>,
    pub venue: Option<String>,
    pub min_citations: Option<i64>,
    pub retraction: Option<String>,
    pub oa_version: Option<String>,
    pub parent: Option<String>,
    pub after: Option<String>,
    pub before: Option<String>,
    pub path_glob: Option<String>,
    pub min_words: Option<i64>,
    pub max_words: Option<i64>,
    pub linked_from: Option<String>,
    pub linked_to: Option<String>,
    pub min_inbound: Option<i64>,
    pub has_backlinks: bool,
    pub include_body: bool,
    pub ranked: bool,
    pub semantic: bool,
    pub limit: usize,
    pub offset: usize,
    pub max_tokens: Option<usize>,
}

fn sanitize_fts_query(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.contains('"') || trimmed.contains(" OR ") || trimmed.contains(" AND ") || trimmed.contains(" NOT ") {
        return trimmed.to_string();
    }
    trimmed
        .split_whitespace()
        .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}

fn get_tags_for_note(vault: &Vault, note_id: &str) -> Vec<String> {
    let Ok(mut stmt) = vault.db.prepare("SELECT tag FROM tags WHERE note_id = ?1 ORDER BY tag") else {
        return Vec::new();
    };
    stmt.query_map([note_id], |r| r.get::<_, String>(0))
        .ok()
        .map(|it| it.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub async fn execute_search(vault: &Vault, q: &SearchQuery) -> Result<Vec<SearchResult>> {
    vault.auto_sync()?;
    let limit = if q.limit == 0 { vault.config.search_default_limit } else { q.limit };

    if q.semantic {
        if let Some(ref text) = q.query {
            let (_, qvec) = embed_text(vault, text).await?;
            let mut scores: HashMap<String, f64> = HashMap::new();
            {
                let mut stmt = vault.db.prepare("SELECT note_id, vector FROM embeddings")?;
                for r in stmt
                    .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?)))?
                    .flatten()
                {
                    let v = decode_f32_vec(&r.1);
                    scores.insert(r.0, cosine_similarity(&qvec, &v));
                }
            }
            if !scores.is_empty() {
                let mut rows = run_sql_search(vault, &SearchQuery { query: None, limit: 500, ..q.clone() })?;
                for r in &mut rows {
                    r.score = *scores.get(&r.id).unwrap_or(&0.0);
                }
                rows.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
                let sliced: Vec<SearchResult> = rows.into_iter().skip(q.offset).take(limit).collect();
                return Ok(apply_token_budget(sliced, q.max_tokens, vault.config.search_chars_per_token));
            }
        }
    }

    let results = run_sql_search(vault, q)?;
    Ok(apply_token_budget(results, q.max_tokens, vault.config.search_chars_per_token))
}

pub fn run_sql_search(vault: &Vault, q: &SearchQuery) -> Result<Vec<SearchResult>> {
    let limit = if q.limit == 0 { vault.config.search_default_limit } else { q.limit };
    let has_fts = q.query.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    let mut params_vec: Vec<SqlVal> = Vec::new();

    let mut sql = if has_fts {
        let fts_q = sanitize_fts_query(q.query.as_deref().unwrap_or(""));
        params_vec.push(SqlVal::Text(fts_q));
        String::from(
            "SELECT n.id, n.title, n.path, n.status, n.created, n.updated, \
             -bm25(notes_fts, 0.0, 10.0, 1.0, 5.0, 3.0) AS raw_score, \
             snippet(notes_fts, 2, '[', ']', '...', 24) AS snip, \
             COALESCE(c.body, '') AS body, COALESCE(n.quality_score, 0.5) AS qscore \
             FROM notes_fts \
             JOIN notes n ON notes_fts.id = n.id \
             LEFT JOIN note_content c ON n.id = c.note_id \
             WHERE notes_fts MATCH ?1",
        )
    } else {
        String::from(
            "SELECT n.id, n.title, n.path, n.status, n.created, n.updated, \
             COALESCE(n.quality_score, 1.0) AS raw_score, \
             substr(COALESCE(c.body_plain, ''), 1, 200) AS snip, \
             COALESCE(c.body, '') AS body, COALESCE(n.quality_score, 0.5) AS qscore \
             FROM notes n \
             LEFT JOIN note_content c ON n.id = c.note_id \
             WHERE 1=1",
        )
    };

    for t in &q.tag {
        params_vec.push(SqlVal::Text(t.to_lowercase()));
        sql.push_str(&format!(" AND n.id IN (SELECT note_id FROM tags WHERE tag = ?{})", params_vec.len()));
    }
    if let Some(ref st) = q.status {
        params_vec.push(SqlVal::Text(st.to_lowercase()));
        sql.push_str(&format!(" AND n.status = ?{}", params_vec.len()));
    }
    if let Some(ref nt) = q.note_type {
        params_vec.push(SqlVal::Text(nt.to_lowercase()));
        sql.push_str(&format!(" AND n.type = ?{}", params_vec.len()));
    }
    if let Some(ref tr) = q.tier {
        params_vec.push(SqlVal::Text(tr.to_lowercase()));
        sql.push_str(&format!(" AND n.tier = ?{}", params_vec.len()));
    }
    if let Some(ref ct) = q.content_type {
        params_vec.push(SqlVal::Text(ct.to_lowercase()));
        sql.push_str(&format!(" AND n.content_type = ?{}", params_vec.len()));
    }
    if let Some(ref d) = q.doi {
        params_vec.push(SqlVal::Text(format!("%{}%", d)));
        sql.push_str(&format!(" AND n.doi LIKE ?{}", params_vec.len()));
    }
    if let Some(ref v) = q.venue {
        params_vec.push(SqlVal::Text(format!("%{}%", v)));
        sql.push_str(&format!(" AND n.venue LIKE ?{}", params_vec.len()));
    }
    if let Some(mc) = q.min_citations {
        params_vec.push(SqlVal::Integer(mc));
        sql.push_str(&format!(" AND COALESCE(n.citation_count, 0) >= ?{}", params_vec.len()));
    }
    if let Some(ref ret) = q.retraction {
        match ret.to_lowercase().as_str() {
            "true" | "only" | "retracted" => sql.push_str(" AND n.is_retracted = 1"),
            "false" | "exclude" | "clean" => sql.push_str(" AND COALESCE(n.is_retracted, 0) = 0"),
            _ => {}
        }
    }
    if let Some(ref oa) = q.oa_version {
        params_vec.push(SqlVal::Text(oa.clone()));
        sql.push_str(&format!(" AND n.oa_version = ?{}", params_vec.len()));
    }
    if let Some(ref p) = q.parent {
        params_vec.push(SqlVal::Text(p.clone()));
        sql.push_str(&format!(" AND n.parent = ?{}", params_vec.len()));
    }
    if let Some(ref a) = q.after {
        params_vec.push(SqlVal::Text(a.clone()));
        sql.push_str(&format!(" AND n.created >= ?{}", params_vec.len()));
    }
    if let Some(ref b) = q.before {
        params_vec.push(SqlVal::Text(b.clone()));
        sql.push_str(&format!(" AND n.created <= ?{}", params_vec.len()));
    }
    if let Some(mw) = q.min_words {
        params_vec.push(SqlVal::Integer(mw));
        sql.push_str(&format!(" AND n.word_count >= ?{}", params_vec.len()));
    }
    if let Some(mw) = q.max_words {
        params_vec.push(SqlVal::Integer(mw));
        sql.push_str(&format!(" AND n.word_count <= ?{}", params_vec.len()));
    }
    if let Some(ref lf) = q.linked_from {
        params_vec.push(SqlVal::Text(lf.clone()));
        sql.push_str(&format!(" AND n.id IN (SELECT target_id FROM links WHERE source_id = ?{} AND target_id IS NOT NULL)", params_vec.len()));
    }
    if let Some(ref lt) = q.linked_to {
        params_vec.push(SqlVal::Text(lt.clone()));
        sql.push_str(&format!(" AND n.id IN (SELECT source_id FROM links WHERE target_id = ?{})", params_vec.len()));
    }
    if q.has_backlinks {
        sql.push_str(" AND n.id IN (SELECT DISTINCT target_id FROM links WHERE target_id IS NOT NULL)");
    }
    if let Some(mi) = q.min_inbound {
        params_vec.push(SqlVal::Integer(mi));
        sql.push_str(&format!(" AND (SELECT COUNT(*) FROM links WHERE target_id = n.id) >= ?{}", params_vec.len()));
    }

    let mut stmt = vault.db.prepare(&sql)?;
    let mut rows: Vec<SearchResult> = stmt
        .query_map(rusqlite::params_from_iter(params_vec.iter()), |row| {
            let id: String = row.get(0)?;
            let title: String = row.get(1)?;
            let path: String = row.get(2)?;
            let status: String = row.get(3)?;
            let created: String = row.get(4)?;
            let updated: Option<String> = row.get(5)?;
            let raw_score: f64 = row.get(6)?;
            let snippet: String = row.get(7)?;
            let body: String = row.get(8)?;
            let qscore: f64 = row.get(9)?;

            let mut score = raw_score;
            if status == "evergreen" {
                score *= vault.config.search_boost_evergreen;
            } else if status == "deprecated" {
                score *= vault.config.search_penalize_deprecated;
            } else if status == "stale" {
                score *= vault.config.search_penalize_stale;
            }
            if q.ranked {
                score *= 0.5 + qscore;
            }

            Ok(SearchResult {
                id,
                title,
                path,
                status,
                tags: Vec::new(),
                created,
                updated,
                score: (score * 1000.0).round() / 1000.0,
                snippet,
                body: if q.include_body { Some(body) } else { None },
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

    if let Some(ref pg) = q.path_glob {
        if let Ok(pat) = glob::Pattern::new(pg) {
            rows.retain(|r| pat.matches(&r.path));
        }
    }

    rows.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    let mut sliced: Vec<SearchResult> = rows.into_iter().skip(q.offset).take(limit).collect();
    for item in &mut sliced {
        item.tags = get_tags_for_note(vault, &item.id);
    }
    Ok(sliced)
}

fn apply_token_budget(results: Vec<SearchResult>, max_tokens: Option<usize>, chars_per_token: usize) -> Vec<SearchResult> {
    let Some(budget) = max_tokens else { return results };
    let max_chars = budget.saturating_mul(chars_per_token.max(1));
    let mut used = 0usize;
    let mut out = Vec::new();
    for r in results {
        let sz = r.title.len() + r.snippet.len() + r.body.as_ref().map(|b| b.len()).unwrap_or(0);
        if !out.is_empty() && used + sz > max_chars {
            break;
        }
        used += sz;
        out.push(r);
    }
    out
}
