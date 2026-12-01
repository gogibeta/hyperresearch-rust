use crate::core::note::read_note;
use crate::core::vault::Vault;
use crate::search::{run_sql_search, SearchQuery};
use anyhow::Result;
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::get,
    Json, Router,
};
use pulldown_cmark::{html, Options, Parser};
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone)]
struct AppState { vault_root: PathBuf }

#[derive(Deserialize)]
struct SearchParams { q: Option<String> }

fn page_shell(title: &str, body: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} — Hyperresearch</title>
<style>
body {{ font-family: system-ui, -apple-system, sans-serif; max-width: 920px; margin: 0 auto; padding: 24px; line-height: 1.6; color: #1e293b; background: #f8fafc; }}
header {{ display: flex; gap: 16px; align-items: center; border-bottom: 1px solid #cbd5e1; padding-bottom: 12px; margin-bottom: 24px; }}
header a {{ text-decoration: none; color: #0f172a; font-weight: 600; }}
.card {{ background: #fff; border: 1px solid #e2e8f0; border-radius: 8px; padding: 16px; margin-bottom: 12px; }}
.tag {{ display: inline-block; background: #e0f2fe; color: #0369a1; padding: 2px 8px; border-radius: 999px; font-size: 12px; margin-right: 6px; text-decoration: none; }}
code, pre {{ background: #f1f5f9; border-radius: 4px; padding: 2px 4px; }}
pre {{ padding: 12px; overflow-x: auto; }}
</style></head><body>
<header>
  <a href="/">Hyperresearch</a><a href="/tags">Tags</a><a href="/graph">Graph</a>
  <form action="/search" method="get" style="margin-left:auto;">
    <input type="text" name="q" placeholder="Search vault..." style="padding:6px 10px;border:1px solid #cbd5e1;border-radius:6px;">
  </form>
</header>{body}</body></html>"#,
        title = html_escape::encode_text(title), body = body,
    )
}

pub fn render_markdown_safe(md: &str) -> String {
    let re_wiki = Regex::new(r"\[\[([^\[\]|#]+)(?:\|([^\[\]]+))?\]\]").unwrap();
    let linked = re_wiki.replace_all(md, |caps: &regex::Captures| {
        let id = caps[1].trim();
        let label = caps.get(2).map(|m| m.as_str().trim()).unwrap_or(id);
        format!("[{}](/note/{})", label, id)
    });
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(&linked, opts);
    let mut out = String::new();
    html::push_html(&mut out, parser);
    let re_script = Regex::new(r"(?is)<(script|iframe|object|embed)[^>]*>.*?</(script|iframe|object|embed)>").unwrap();
    re_script.replace_all(&out, "").to_string()
}

async fn index_handler(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let Ok(vault) = Vault::open(&st.vault_root) else { return (StatusCode::INTERNAL_SERVER_ERROR, Html("Vault error".into())); };
    let _ = vault.auto_sync();
    let mut html_body = format!("<h1>{}</h1>", html_escape::encode_text(&vault.config.name));
    if let Ok(mut stmt) = vault.db.prepare("SELECT id, title, status, word_count FROM notes ORDER BY updated DESC, created DESC LIMIT 100") {
        for r in stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?, row.get::<_, i64>(3)?))).into_iter().flatten().flatten() {
            html_body.push_str(&format!(
                "<div class=\"card\"><a href=\"/note/{id}\"><strong>{title}</strong></a> <span style=\"color:#64748b\">({status}, {wc} words)</span></div>",
                id = html_escape::encode_double_quoted_attribute(&r.0),
                title = html_escape::encode_text(&r.1),
                status = html_escape::encode_text(&r.2), wc = r.3
            ));
        }
    }
    (StatusCode::OK, Html(page_shell(&vault.config.name, &html_body)))
}

async fn note_handler(State(st): State<Arc<AppState>>, AxumPath(id): AxumPath<String>) -> impl IntoResponse {
    let Ok(vault) = Vault::open(&st.vault_root) else { return (StatusCode::INTERNAL_SERVER_ERROR, Html("Vault error".into())); };
    let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [&id], |r| r.get::<_, String>(0)) else {
        return (StatusCode::NOT_FOUND, Html(page_shell("Not Found", "<h1>Note not found</h1>")));
    };
    let Ok(note) = read_note(&vault.root, &vault.root.join(rel)) else {
        return (StatusCode::NOT_FOUND, Html(page_shell("Not Found", "<h1>Unable to read note</h1>")));
    };
    let tags_html: String = note.meta.tags.iter().map(|t| format!(
        "<a class=\"tag\" href=\"/tag/{}\">#{}</a>",
        html_escape::encode_double_quoted_attribute(t), html_escape::encode_text(t)
    )).collect();
    let body = format!("<h1>{}</h1><div>{}</div><div class=\"card\">{}</div>",
        html_escape::encode_text(&note.meta.title), tags_html, render_markdown_safe(&note.body));
    (StatusCode::OK, Html(page_shell(&note.meta.title, &body)))
}

async fn tags_handler(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    let Ok(vault) = Vault::open(&st.vault_root) else { return (StatusCode::INTERNAL_SERVER_ERROR, Html("Vault error".into())); };
    let mut body = String::from("<h1>Tags</h1><div>");
    if let Ok(mut stmt) = vault.db.prepare("SELECT tag, COUNT(*) as c FROM tags GROUP BY tag ORDER BY c DESC") {
        for r in stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))).into_iter().flatten().flatten() {
            body.push_str(&format!("<a class=\"tag\" href=\"/tag/{}\">#{} ({})</a> ",
                html_escape::encode_double_quoted_attribute(&r.0), html_escape::encode_text(&r.0), r.1));
        }
    }
    body.push_str("</div>");
    (StatusCode::OK, Html(page_shell("Tags", &body)))
}

async fn tag_detail_handler(State(st): State<Arc<AppState>>, AxumPath(tag): AxumPath<String>) -> impl IntoResponse {
    let Ok(vault) = Vault::open(&st.vault_root) else { return (StatusCode::INTERNAL_SERVER_ERROR, Html("Vault error".into())); };
    let mut body = format!("<h1>Tag: #{}</h1>", html_escape::encode_text(&tag));
    if let Ok(mut stmt) = vault.db.prepare("SELECT n.id, n.title FROM notes n JOIN tags t ON n.id = t.note_id WHERE t.tag = ?1 ORDER BY n.title") {
        for r in stmt.query_map([&tag], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).into_iter().flatten().flatten() {
            body.push_str(&format!("<div class=\"card\"><a href=\"/note/{}\">{}</a></div>",
                html_escape::encode_double_quoted_attribute(&r.0), html_escape::encode_text(&r.1)));
        }
    }
    (StatusCode::OK, Html(page_shell(&format!("#{}", tag), &body)))
}

async fn search_handler(State(st): State<Arc<AppState>>, Query(params): Query<SearchParams>) -> impl IntoResponse {
    let Ok(vault) = Vault::open(&st.vault_root) else { return (StatusCode::INTERNAL_SERVER_ERROR, Html("Vault error".into())); };
    let q_str = params.q.unwrap_or_default();
    let mut sq = SearchQuery::default();
    sq.query = if q_str.is_empty() { None } else { Some(q_str.clone()) };
    sq.limit = 50;
    let results = run_sql_search(&vault, &sq).unwrap_or_default();
    let mut body = format!("<h1>Search: {}</h1>", html_escape::encode_text(&q_str));
    for r in results {
        body.push_str(&format!("<div class=\"card\"><a href=\"/note/{}\"><strong>{}</strong></a><p>{}</p></div>",
            html_escape::encode_double_quoted_attribute(&r.id), html_escape::encode_text(&r.title), html_escape::encode_text(&r.snippet)));
    }
    (StatusCode::OK, Html(page_shell("Search", &body)))
}

async fn graph_page_handler() -> impl IntoResponse {
    Html(page_shell("Graph", r#"<h1>Knowledge Graph</h1><p>JSON graph at <a href="/api/graph">/api/graph</a>.</p><pre id="g">Loading...</pre><script>fetch('/api/graph').then(r=>r.json()).then(g=>{document.getElementById('g').textContent=`Nodes: ${g.nodes.length}\nEdges: ${g.edges.length}`;});</script>"#))
}

async fn graph_api_handler(State(st): State<Arc<AppState>>) -> Json<Value> {
    let Ok(vault) = Vault::open(&st.vault_root) else { return Json(json!({ "nodes": [], "edges": [] })); };
    let mut nodes = Vec::new();
    if let Ok(mut stmt) = vault.db.prepare("SELECT id, title, status, type FROM notes") {
        for r in stmt.query_map([], |row| Ok(json!({
            "id": row.get::<_, String>(0)?, "title": row.get::<_, String>(1)?,
            "status": row.get::<_, String>(2)?, "type": row.get::<_, String>(3)?,
        }))).into_iter().flatten().flatten() { nodes.push(r); }
    }
    let mut edges = Vec::new();
    if let Ok(mut stmt) = vault.db.prepare("SELECT DISTINCT source_id, target_id FROM links WHERE target_id IS NOT NULL") {
        for r in stmt.query_map([], |row| Ok(json!({
            "source": row.get::<_, String>(0)?, "target": row.get::<_, String>(1)?,
        }))).into_iter().flatten().flatten() { edges.push(r); }
    }
    Json(json!({ "nodes": nodes, "edges": edges }))
}

pub async fn start_server(vault_root: PathBuf, port: u16) -> Result<()> {
    let state = Arc::new(AppState { vault_root });
    let app = Router::new()
        .route("/", get(index_handler))
        .route("/note/:id", get(note_handler))
        .route("/tags", get(tags_handler))
        .route("/tag/:tag", get(tag_detail_handler))
        .route("/search", get(search_handler))
        .route("/graph", get(graph_page_handler))
        .route("/api/graph", get(graph_api_handler))
        .with_state(state);
    let addr = format!("127.0.0.1:{}", port);
    eprintln!("Hyperresearch web UI listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
