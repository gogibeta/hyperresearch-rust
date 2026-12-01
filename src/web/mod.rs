use crate::core::config::VaultConfig;
use crate::core::patterns::{extract_doi, extract_domain};
use anyhow::{anyhow, Result};
use scraper::{Html, Selector};
use serde::Serialize;
use serde_json::{json, Value};
use std::net::IpAddr;
use url::Url;

#[derive(Debug, Clone, Serialize)]
pub struct FetchedPage {
    pub url: String,
    pub final_url: String,
    pub title: String,
    pub markdown: String,
    pub provider: String,
    pub doi: Option<String>,
    pub domain: Option<String>,
    pub junk_reason: Option<String>,
    pub content_type: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WebSearchHit {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub provider: String,
}

fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified()
                || v4.is_broadcast() || v4.is_multicast()
                || (v4.octets()[0] == 169 && v4.octets()[1] == 254)
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0xC0) == 64)
        }
        IpAddr::V6(v6) => {
            v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn validate_safe_url(raw_url: &str, allow_private: &[String]) -> Result<Url> {
    let parsed = Url::parse(raw_url).map_err(|e| anyhow!("Invalid URL '{}': {}", raw_url, e))?;
    match parsed.scheme() {
        "http" | "https" => {}
        s => return Err(anyhow!("Blocked URL scheme '{}': only http/https allowed", s)),
    }
    let host = parsed.host_str().ok_or_else(|| anyhow!("URL missing host: {}", raw_url))?.to_lowercase();
    if allow_private.iter().any(|h| h.eq_ignore_ascii_case(&host)) {
        return Ok(parsed);
    }
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") {
        return Err(anyhow!("SSRF guard blocked private host: {}", host));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_private_ip(ip) {
            return Err(anyhow!("SSRF guard blocked private IP: {}", ip));
        }
    }
    Ok(parsed)
}

pub fn check_junk(markdown: &str, cfg: &VaultConfig) -> Option<String> {
    let len = markdown.chars().count();
    let lower: String = markdown.chars().take(cfg.junk.sample_window).collect::<String>().to_lowercase();
    let login_signals = [
        "sign in to continue", "log in to continue", "subscribe to read",
        "create a free account", "access denied", "enable javascript and cookies",
        "checking your browser", "just a moment...",
    ];
    for sig in login_signals {
        if lower.contains(sig) && len < cfg.junk.login_wall_max_chars {
            return Some(format!("login_or_bot_wall:{}", sig));
        }
    }
    for sig in &cfg.junk.extra_login_signals {
        if lower.contains(&sig.to_lowercase()) && len < cfg.junk.login_wall_max_chars {
            return Some(format!("login_wall:{}", sig));
        }
    }
    if len < cfg.junk.min_content_chars {
        return Some(format!("too_short:{}<{}", len, cfg.junk.min_content_chars));
    }
    let bad = markdown.chars().take(cfg.junk.sample_window)
        .filter(|c| c.is_control() && *c != '\n' && *c != '\r' && *c != '\t').count();
    let sample_len = len.min(cfg.junk.sample_window).max(1);
    if (bad as f64) / (sample_len as f64) > cfg.junk.binary_garbage_ratio {
        return Some("binary_garbage".into());
    }
    None
}

pub fn html_to_markdown(html: &str) -> (String, String) {
    let doc = Html::parse_document(html);
    let title_sel = Selector::parse("title").unwrap();
    let h1_sel = Selector::parse("h1").unwrap();
    let title = doc.select(&title_sel).next()
        .map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| doc.select(&h1_sel).next().map(|el| el.text().collect::<Vec<_>>().join(" ").trim().to_string()))
        .unwrap_or_else(|| "Untitled Page".into());

    let root_sel = Selector::parse("article, main").unwrap();
    let body_sel = Selector::parse("body").unwrap();
    let container = doc.select(&root_sel).next().or_else(|| doc.select(&body_sel).next());
    let mut lines = Vec::new();
    let block_sel = Selector::parse("h1, h2, h3, h4, p, li, pre, blockquote").unwrap();
    if let Some(root) = container {
        for el in root.select(&block_sel) {
            let tag = el.value().name();
            let text = el.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() { continue; }
            match tag {
                "h1" => lines.push(format!("# {}", text)),
                "h2" => lines.push(format!("## {}", text)),
                "h3" => lines.push(format!("### {}", text)),
                "h4" => lines.push(format!("#### {}", text)),
                "li" => lines.push(format!("- {}", text)),
                "blockquote" => lines.push(format!("> {}", text)),
                "pre" => lines.push(format!("```\n{}\n```", text)),
                _ => lines.push(text),
            }
        }
    }
    (title, lines.join("\n\n"))
}

pub async fn fetch_url(url: &str, cfg: &VaultConfig, provider_override: Option<&str>) -> Result<FetchedPage> {
    let provider = provider_override.unwrap_or(&cfg.web_provider);
    let parsed = validate_safe_url(url, &cfg.fetch.allow_private_hosts)?;

    if provider == "tavily" {
        if let Ok(key) = std::env::var("TAVILY_API_KEY") {
            let client = reqwest::Client::new();
            let resp: Value = client.post("https://api.tavily.com/extract")
                .json(&json!({ "api_key": key, "urls": [url] })).send().await?.json().await?;
            if let Some(first) = resp["results"].as_array().and_then(|a| a.first()) {
                let raw = first["raw_content"].as_str().unwrap_or("").to_string();
                let title = first["title"].as_str().unwrap_or(url).to_string();
                let doi = extract_doi(&raw).or_else(|| extract_doi(url));
                let junk = check_junk(&raw, cfg);
                return Ok(FetchedPage {
                    url: url.to_string(), final_url: url.to_string(), title, markdown: raw,
                    provider: "tavily".into(), doi, domain: extract_domain(url),
                    junk_reason: junk, content_type: Some("text/markdown".into()),
                });
            }
        }
    }

    if provider == "exa" {
        if let Ok(key) = std::env::var("EXA_API_KEY") {
            let client = reqwest::Client::new();
            let resp: Value = client.post("https://api.exa.ai/contents")
                .header("x-api-key", key)
                .json(&json!({ "urls": [url], "text": true })).send().await?.json().await?;
            if let Some(first) = resp["results"].as_array().and_then(|a| a.first()) {
                let raw = first["text"].as_str().unwrap_or("").to_string();
                let title = first["title"].as_str().unwrap_or(url).to_string();
                let doi = extract_doi(&raw).or_else(|| extract_doi(url));
                let junk = check_junk(&raw, cfg);
                return Ok(FetchedPage {
                    url: url.to_string(), final_url: url.to_string(), title, markdown: raw,
                    provider: "exa".into(), doi, domain: extract_domain(url),
                    junk_reason: junk, content_type: Some("text/markdown".into()),
                });
            }
        }
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(cfg.fetch.page_timeout_ms))
        .user_agent("Mozilla/5.0 (compatible; Hyperresearch/0.13.3)")
        .build()?;
    let resp = client.get(parsed.as_str()).send().await?;
    let final_url = resp.url().to_string();
    validate_safe_url(&final_url, &cfg.fetch.allow_private_hosts)?;
    if !resp.status().is_success() {
        return Err(anyhow!("HTTP {} fetching {}", resp.status().as_u16(), url));
    }
    let ctype = resp.headers().get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok()).map(|s| s.to_lowercase());
    let bytes = resp.bytes().await?;
    let is_pdf = ctype.as_deref().map(|c| c.contains("application/pdf")).unwrap_or(false) || bytes.starts_with(b"%PDF");

    if is_pdf {
        if bytes.len() > cfg.fetch.max_pdf_bytes {
            return Err(anyhow!("PDF exceeds max_pdf_bytes"));
        }
        let text = extract_pdf_text(&bytes)?;
        let title = final_url.rsplit('/').next().unwrap_or("PDF Document").trim_end_matches(".pdf").to_string();
        let doi = extract_doi(&text).or_else(|| extract_doi(&final_url));
        let junk = check_junk(&text, cfg);
        return Ok(FetchedPage {
            url: url.to_string(), final_url: final_url.clone(), title, markdown: text,
            provider: "builtin-pdf".into(), doi, domain: extract_domain(&final_url),
            junk_reason: junk, content_type: Some("application/pdf".into()),
        });
    }

    if bytes.len() > cfg.fetch.max_html_bytes {
        return Err(anyhow!("HTML exceeds max_html_bytes"));
    }
    let body = String::from_utf8_lossy(&bytes).to_string();
    let (title, md) = if ctype.as_deref().map(|c| c.contains("text/plain") || c.contains("text/markdown")).unwrap_or(false) {
        (final_url.clone(), body)
    } else {
        html_to_markdown(&body)
    };
    let doi = extract_doi(&md).or_else(|| extract_doi(&final_url));
    let junk = check_junk(&md, cfg);
    Ok(FetchedPage {
        url: url.to_string(), final_url: final_url.clone(), title, markdown: md,
        provider: "builtin".into(), doi, domain: extract_domain(&final_url),
        junk_reason: junk, content_type: ctype,
    })
}

fn extract_pdf_text(bytes: &[u8]) -> Result<String> {
    let tmp = std::env::temp_dir().join(format!("hpr-{}.pdf", uuid::Uuid::new_v4()));
    std::fs::write(&tmp, bytes)?;
    let out = std::process::Command::new("pdftotext").arg(&tmp).arg("-").output();
    let _ = std::fs::remove_file(&tmp);
    if let Ok(o) = out {
        if o.status.success() {
            return Ok(String::from_utf8_lossy(&o.stdout).to_string());
        }
    }
    let mut text = String::new();
    let mut cur = String::new();
    for &b in bytes {
        if b.is_ascii_graphic() || b == b' ' {
            cur.push(b as char);
        } else {
            if cur.len() >= 12 { text.push_str(&cur); text.push('\n'); }
            cur.clear();
        }
    }
    Ok(text)
}

pub async fn web_search(query: &str, max_results: usize, provider: &str) -> Result<Vec<WebSearchHit>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent("hyperresearch-rust/0.13.3")
        .build()?;

    if provider == "tavily" {
        if let Ok(key) = std::env::var("TAVILY_API_KEY") {
            let resp: Value = client.post("https://api.tavily.com/search")
                .json(&json!({ "api_key": key, "query": query, "max_results": max_results })).send().await?.json().await?;
            return Ok(resp["results"].as_array().cloned().unwrap_or_default().into_iter().map(|r| WebSearchHit {
                title: r["title"].as_str().unwrap_or("").into(),
                url: r["url"].as_str().unwrap_or("").into(),
                snippet: r["content"].as_str().unwrap_or("").into(),
                provider: "tavily".into(),
            }).collect());
        }
    }
    if provider == "exa" {
        if let Ok(key) = std::env::var("EXA_API_KEY") {
            let resp: Value = client.post("https://api.exa.ai/search")
                .header("x-api-key", key)
                .json(&json!({ "query": query, "numResults": max_results })).send().await?.json().await?;
            return Ok(resp["results"].as_array().cloned().unwrap_or_default().into_iter().map(|r| WebSearchHit {
                title: r["title"].as_str().unwrap_or("").into(),
                url: r["url"].as_str().unwrap_or("").into(),
                snippet: r["text"].as_str().unwrap_or("").into(),
                provider: "exa".into(),
            }).collect());
        }
    }

    let resp = client.get("https://html.duckduckgo.com/html/").query(&[("q", query)]).send().await?.text().await?;
    let doc = Html::parse_document(&resp);
    let sel = Selector::parse("a.result__a").unwrap();
    let mut hits = Vec::new();
    for el in doc.select(&sel).take(max_results) {
        let title = el.text().collect::<Vec<_>>().join(" ").trim().to_string();
        let href = el.value().attr("href").unwrap_or("").to_string();
        if !href.is_empty() {
            hits.push(WebSearchHit { title, url: href, snippet: String::new(), provider: "duckduckgo".into() });
        }
    }
    Ok(hits)
}
