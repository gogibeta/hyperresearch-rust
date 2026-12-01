use crate::core::lint::run_lint;
use crate::core::note::{read_note, update_note_file, write_note};
use crate::core::vault::Vault;
use crate::models::{slugify, NoteMeta, NoteStatus};
use crate::search::{execute_search, SearchQuery};
use anyhow::Result;
use chrono::Utc;
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

pub async fn run_mcp_stdio() -> Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() { continue; }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else { continue };
        let id = req.get("id").cloned();
        if id.is_none() { continue; }
        let method = req["method"].as_str().unwrap_or("");

        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "hyperresearch", "version": env!("CARGO_PKG_VERSION") }
                }
            }),
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            "tools/list" => json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": tool_schemas() } }),
            "tools/call" => {
                let name = req["params"]["name"].as_str().unwrap_or("");
                let args = &req["params"]["arguments"];
                match dispatch_tool(name, args).await {
                    Ok(val) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": { "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val)? }] }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": { "isError": true, "content": [{ "type": "text", "text": e.to_string() }] }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {}", method) }
            }),
        };
        writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
        stdout.flush()?;
    }
    Ok(())
}

fn tool_schemas() -> Value {
    json!([
        { "name": "search_notes", "description": "Search notes in the vault with FTS5 and evidence filters", "inputSchema": { "type": "object", "properties": { "query": { "type": "string" }, "tag": { "type": "string" }, "status": { "type": "string" }, "parent": { "type": "string" }, "limit": { "type": "integer" }, "doi": { "type": "string" }, "venue": { "type": "string" }, "min_citations": { "type": "integer" }, "retraction": { "type": "string" }, "oa_version": { "type": "string" } } } },
        { "name": "read_note", "description": "Read a single note by ID", "inputSchema": { "type": "object", "properties": { "note_id": { "type": "string" } }, "required": ["note_id"] } },
        { "name": "read_many", "description": "Read multiple notes by IDs", "inputSchema": { "type": "object", "properties": { "note_ids": { "type": "array", "items": { "type": "string" } } }, "required": ["note_ids"] } },
        { "name": "list_notes", "description": "List notes in the vault", "inputSchema": { "type": "object", "properties": { "status": { "type": "string" }, "tag": { "type": "string" }, "parent": { "type": "string" }, "limit": { "type": "integer" } } } },
        { "name": "get_backlinks", "description": "Get notes linking to a note", "inputSchema": { "type": "object", "properties": { "note_id": { "type": "string" } }, "required": ["note_id"] } },
        { "name": "get_hubs", "description": "Get most-linked hub notes", "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer" } } } },
        { "name": "vault_status", "description": "Get vault health and statistics", "inputSchema": { "type": "object", "properties": {} } },
        { "name": "lint_vault", "description": "Run vault lint checks", "inputSchema": { "type": "object", "properties": { "rule": { "type": "string" } } } },
        { "name": "check_source", "description": "Check if a URL is already in the vault", "inputSchema": { "type": "object", "properties": { "url": { "type": "string" } }, "required": ["url"] } },
        { "name": "list_sources", "description": "List tracked web sources", "inputSchema": { "type": "object", "properties": { "domain": { "type": "string" }, "limit": { "type": "integer" } } } },
        { "name": "create_note", "description": "Create a new markdown note", "inputSchema": { "type": "object", "properties": { "title": { "type": "string" }, "body": { "type": "string" }, "tags": { "type": "array", "items": { "type": "string" } }, "source": { "type": "string" }, "summary": { "type": "string" } }, "required": ["title"] } },
        { "name": "update_note", "description": "Update an existing note's metadata", "inputSchema": { "type": "object", "properties": { "note_id": { "type": "string" }, "status": { "type": "string" }, "add_tags": { "type": "array", "items": { "type": "string" } }, "remove_tags": { "type": "array", "items": { "type": "string" } }, "summary": { "type": "string" } }, "required": ["note_id"] } }
    ])
}

async fn dispatch_tool(name: &str, args: &Value) -> Result<Value> {
    let vault = Vault::discover()?;
    vault.auto_sync()?;
    let clamp = |n: usize| n.clamp(1, 100);

    match name {
        "search_notes" => {
            let mut q = SearchQuery::default();
            q.query = args["query"].as_str().map(|s| s.to_string());
            if let Some(t) = args["tag"].as_str() { q.tag.push(t.to_string()); }
            q.status = args["status"].as_str().map(|s| s.to_string());
            q.parent = args["parent"].as_str().map(|s| s.to_string());
            q.doi = args["doi"].as_str().map(|s| s.to_string());
            q.venue = args["venue"].as_str().map(|s| s.to_string());
            q.min_citations = args["min_citations"].as_i64();
            q.retraction = args["retraction"].as_str().map(|s| s.to_string());
            q.oa_version = args["oa_version"].as_str().map(|s| s.to_string());
            q.limit = clamp(args["limit"].as_u64().unwrap_or(20) as usize);
            Ok(json!(execute_search(&vault, &q).await?))
        }
        "read_note" => {
            let id = args["note_id"].as_str().unwrap_or("");
            let rel: String = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [id], |r| r.get(0))?;
            Ok(json!(read_note(&vault.root, &vault.root.join(rel))?))
        }
        "read_many" => {
            let mut out = Vec::new();
            for v in args["note_ids"].as_array().cloned().unwrap_or_default().into_iter().take(50) {
                if let Some(id) = v.as_str() {
                    if let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [id], |r| r.get::<_, String>(0)) {
                        if let Ok(note) = read_note(&vault.root, &vault.root.join(rel)) { out.push(note); }
                    }
                }
            }
            Ok(json!(out))
        }
        "list_notes" => {
            let mut q = SearchQuery::default();
            q.status = args["status"].as_str().map(|s| s.to_string());
            if let Some(t) = args["tag"].as_str() { q.tag.push(t.to_string()); }
            q.parent = args["parent"].as_str().map(|s| s.to_string());
            q.limit = clamp(args["limit"].as_u64().unwrap_or(50) as usize);
            Ok(json!(execute_search(&vault, &q).await?))
        }
        "get_backlinks" => {
            let id = args["note_id"].as_str().unwrap_or("");
            let mut stmt = vault.db.prepare(
                "SELECT l.source_id, n.title, n.path, l.line_number, COALESCE(l.context, '')
                 FROM links l JOIN notes n ON l.source_id = n.id WHERE l.target_id = ?1",
            )?;
            let rows: Vec<Value> = stmt.query_map([id], |r| Ok(json!({
                "source_id": r.get::<_, String>(0)?, "source_title": r.get::<_, String>(1)?,
                "source_path": r.get::<_, String>(2)?, "line_number": r.get::<_, i64>(3)?,
                "context": r.get::<_, String>(4)?,
            })))?.filter_map(|r| r.ok()).collect();
            Ok(json!(rows))
        }
        "get_hubs" => {
            let limit = clamp(args["limit"].as_u64().unwrap_or(10) as usize);
            let mut stmt = vault.db.prepare(
                "SELECT n.id, n.title, COUNT(l.source_id) as c FROM notes n JOIN links l ON l.target_id = n.id GROUP BY n.id ORDER BY c DESC LIMIT ?1",
            )?;
            let rows: Vec<Value> = stmt.query_map([limit as i64], |r| Ok(json!({
                "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "inbound_links": r.get::<_, i64>(2)?,
            })))?.filter_map(|r| r.ok()).collect();
            Ok(json!(rows))
        }
        "vault_status" => {
            let total: i64 = vault.db.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))?;
            let links: i64 = vault.db.query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0))?;
            let broken: i64 = vault.db.query_row("SELECT COUNT(*) FROM links WHERE target_id IS NULL", [], |r| r.get(0))?;
            Ok(json!({ "vault_name": vault.config.name, "vault_path": vault.root, "total_notes": total, "total_links": links, "broken_links": broken }))
        }
        "lint_vault" => Ok(json!(run_lint(&vault, args["rule"].as_str())?)),
        "check_source" => {
            let url = args["url"].as_str().unwrap_or("");
            let found: Option<(String, Option<String>)> = vault.db
                .query_row("SELECT url, note_id FROM sources WHERE url = ?1", [url], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            Ok(json!({ "exists": found.is_some(), "note_id": found.and_then(|x| x.1) }))
        }
        "list_sources" => {
            let limit = clamp(args["limit"].as_u64().unwrap_or(50) as usize);
            let domain = args["domain"].as_str();
            let mut sql = String::from("SELECT url, note_id, domain, status FROM sources");
            if domain.is_some() { sql.push_str(" WHERE domain = ?1"); }
            sql.push_str(&format!(" ORDER BY fetched_at DESC LIMIT {}", limit));
            let mut stmt = vault.db.prepare(&sql)?;
            let mapper = |r: &rusqlite::Row| Ok(json!({
                "url": r.get::<_, String>(0)?, "note_id": r.get::<_, Option<String>>(1)?,
                "domain": r.get::<_, Option<String>>(2)?, "status": r.get::<_, String>(3)?,
            }));
            let rows: Vec<Value> = if let Some(d) = domain {
                stmt.query_map([d], mapper)?.filter_map(|r| r.ok()).collect()
            } else {
                stmt.query_map([], mapper)?.filter_map(|r| r.ok()).collect()
            };
            Ok(json!(rows))
        }
        "create_note" => {
            let title = args["title"].as_str().unwrap_or("Untitled").to_string();
            let body = args["body"].as_str().unwrap_or("");
            let tags: Vec<String> = args["tags"].as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
            let id = slugify(&title);
            let mut meta = NoteMeta {
                title, id: id.clone(), tags,
                source: args["source"].as_str().map(|s| s.into()),
                summary: args["summary"].as_str().map(|s| s.into()),
                created: Utc::now(), ..Default::default()
            };
            let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
            write_note(&vault.root, &rel, &mut meta, body)?;
            vault.auto_sync()?;
            Ok(json!({ "id": id, "path": rel }))
        }
        "update_note" => {
            let id = args["note_id"].as_str().unwrap_or("");
            let rel: String = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [id], |r| r.get(0))?;
            let abs = vault.root.join(&rel);
            let status = args["status"].as_str().and_then(NoteStatus::from_str_opt);
            let add_tags: Vec<String> = args["add_tags"].as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
            let remove_tags: Vec<String> = args["remove_tags"].as_array()
                .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect()).unwrap_or_default();
            let summary = args["summary"].as_str().map(|s| s.to_string());
            let updated = update_note_file(&vault.root, &abs, |meta, _| {
                if let Some(st) = status { meta.status = st; }
                for t in &add_tags { if !meta.tags.contains(t) { meta.tags.push(t.clone()); } }
                meta.tags.retain(|t| !remove_tags.contains(t));
                if let Some(ref s) = summary { meta.summary = Some(s.clone()); }
            })?;
            vault.auto_sync()?;
            Ok(json!(updated))
        }
        _ => Err(anyhow::anyhow!("Unknown MCP tool: {}", name)),
    }
}
