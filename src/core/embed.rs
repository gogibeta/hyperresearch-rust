use crate::core::vault::Vault;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde_json::{json, Value};

pub fn encode_f32_vec(v: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(v.len() * 4);
    for &f in v {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    bytes
}

pub fn decode_f32_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        let xf = x as f64;
        let yf = y as f64;
        dot += xf * yf;
        na += xf * xf;
        nb += yf * yf;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom == 0.0 { 0.0 } else { dot / denom }
}

/// Deterministic local 256-d hashed token embedding (zero external dependencies).
pub fn local_hash_embed(text: &str) -> Vec<f32> {
    const DIM: usize = 256;
    let mut vec = vec![0.0f32; DIM];
    for tok in text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() >= 2)
    {
        let mut h: u64 = 14695981039346656037;
        for b in tok.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        let idx = (h as usize) % DIM;
        let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign;
    }
    let norm: f32 = vec.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut vec {
            *x /= norm;
        }
    }
    vec
}

pub async fn embed_text(vault: &Vault, text: &str) -> Result<(String, Vec<f32>)> {
    let provider = vault.config.embedding.provider.to_lowercase();
    let snippet: String = text.chars().take(vault.config.embedding.body_chars).collect();

    if provider == "openai" {
        if let Ok(key) = std::env::var("OPENAI_API_KEY") {
            let model = if vault.config.embedding.model.is_empty() {
                "text-embedding-3-small".to_string()
            } else {
                vault.config.embedding.model.clone()
            };
            let client = reqwest::Client::new();
            let resp: Value = client
                .post("https://api.openai.com/v1/embeddings")
                .bearer_auth(key)
                .json(&json!({ "model": model, "input": snippet }))
                .send()
                .await?
                .json()
                .await?;
            if let Some(arr) = resp["data"][0]["embedding"].as_array() {
                let v: Vec<f32> = arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                if !v.is_empty() {
                    return Ok((model, v));
                }
            }
        }
    } else if provider == "voyage" {
        if let Ok(key) = std::env::var("VOYAGE_API_KEY") {
            let model = if vault.config.embedding.model.is_empty() {
                "voyage-3-lite".to_string()
            } else {
                vault.config.embedding.model.clone()
            };
            let client = reqwest::Client::new();
            let resp: Value = client
                .post("https://api.voyageai.com/v1/embeddings")
                .bearer_auth(key)
                .json(&json!({ "model": model, "input": [snippet] }))
                .send()
                .await?
                .json()
                .await?;
            if let Some(arr) = resp["data"][0]["embedding"].as_array() {
                let v: Vec<f32> = arr.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
                if !v.is_empty() {
                    return Ok((model, v));
                }
            }
        }
    }

    Ok(("local-hash-256".into(), local_hash_embed(&snippet)))
}

pub async fn sync_embeddings(vault: &Vault) -> Result<Value> {
    vault.auto_sync()?;
    let rows: Vec<(String, String, String)> = {
        let mut stmt = vault.db.prepare(
            "SELECT n.id, n.title, COALESCE(c.body_plain, '') FROM notes n LEFT JOIN note_content c ON n.id = c.note_id",
        )?;
        let _res = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .filter_map(|r| r.ok())
            .collect();
        _res
    };

    let mut embedded = 0usize;
    let now = Utc::now().to_rfc3339();
    for (id, title, body) in rows {
        let text = format!("{}\n{}", title, body);
        let (model, vec) = embed_text(vault, &text).await?;
        let blob = encode_f32_vec(&vec);
        vault.db.execute(
            "INSERT OR REPLACE INTO embeddings (note_id, model, dimensions, vector, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, model, vec.len() as i64, blob, now],
        )?;
        embedded += 1;
    }

    Ok(json!({
        "embedded": embedded,
        "provider": vault.config.embedding.provider,
    }))
}

pub fn embed_status(vault: &Vault) -> Result<Value> {
    let total_notes: i64 = vault.db.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))?;
    let total_emb: i64 = vault.db.query_row("SELECT COUNT(*) FROM embeddings", [], |r| r.get(0))?;
    Ok(json!({
        "provider": vault.config.embedding.provider,
        "model": vault.config.embedding.model,
        "notes_total": total_notes,
        "notes_embedded": total_emb,
        "coverage": if total_notes > 0 { (total_emb as f64) / (total_notes as f64) } else { 0.0 },
    }))
}
