use regex::Regex;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use url::Url;

#[derive(Debug, Clone)]
pub struct RawWikiLink {
    pub target_ref: String,
    pub display: Option<String>,
    pub line_number: i64,
    pub context: String,
}

pub fn extract_wikilinks(body: &str) -> Vec<RawWikiLink> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\[\[([^\[\]]+)\]\]").unwrap());

    let mut out = Vec::new();
    let mut in_fence = false;

    for (idx, line) in body.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for cap in re.captures_iter(line) {
            let inner = cap[1].trim();
            if inner.is_empty() {
                continue;
            }
            let (raw_target, display) = match inner.split_once('|') {
                Some((t, d)) => (t.trim(), Some(d.trim().to_string())),
                None => (inner, None),
            };
            let target_ref = raw_target
                .split_once('#')
                .map(|(t, _)| t.trim())
                .unwrap_or(raw_target)
                .to_string();
            if target_ref.is_empty() {
                continue;
            }
            let ctx: String = line.trim().chars().take(160).collect();
            out.push(RawWikiLink {
                target_ref,
                display,
                line_number: (idx + 1) as i64,
                context: ctx,
            });
        }
    }
    out
}

pub fn strip_markdown(body: &str) -> String {
    static RE_CODE: OnceLock<Regex> = OnceLock::new();
    static RE_LINK: OnceLock<Regex> = OnceLock::new();
    static RE_WIKI: OnceLock<Regex> = OnceLock::new();
    static RE_FMT: OnceLock<Regex> = OnceLock::new();
    static RE_WS: OnceLock<Regex> = OnceLock::new();

    let re_code = RE_CODE.get_or_init(|| Regex::new(r"(?s)```.*?```").unwrap());
    let re_link = RE_LINK.get_or_init(|| Regex::new(r"!?\[([^\]]*)\]\([^)]+\)").unwrap());
    let re_wiki = RE_WIKI.get_or_init(|| Regex::new(r"\[\[([^\]|]+)(?:\|([^\]]+))?\]\]").unwrap());
    let re_fmt = RE_FMT.get_or_init(|| Regex::new(r"[#*_`>~]+").unwrap());
    let re_ws = RE_WS.get_or_init(|| Regex::new(r"\s+").unwrap());

    let s = re_code.replace_all(body, " ");
    let s = re_link.replace_all(&s, "$1");
    let s = re_wiki.replace_all(&s, |caps: &regex::Captures| {
        caps.get(2)
            .or_else(|| caps.get(1))
            .map(|m| m.as_str().to_string())
            .unwrap_or_default()
    });
    let s = re_fmt.replace_all(&s, " ");
    re_ws.replace_all(&s, " ").trim().to_string()
}

pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

pub fn sha256_hex(content: &str) -> String {
    let mut h = Sha256::new();
    h.update(content.as_bytes());
    hex::encode(h.finalize())
}

pub fn extract_domain(url_str: &str) -> Option<String> {
    let u = Url::parse(url_str).ok()?;
    let host = u.host_str()?.to_lowercase();
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

pub fn extract_doi(text: &str) -> Option<String> {
    static RE_DOI: OnceLock<Regex> = OnceLock::new();
    static RE_ARXIV: OnceLock<Regex> = OnceLock::new();

    let re_doi = RE_DOI.get_or_init(|| {
        Regex::new(r"(?i)\b(10\.\d{4,9}/[-._;()/:A-Z0-9]+)\b").unwrap()
    });
    if let Some(cap) = re_doi.captures(text) {
        let raw = cap[1].trim_end_matches(['.', ',', ';', ')', ']', '"', '\'']);
        return Some(raw.to_string());
    }

    let re_arxiv = RE_ARXIV.get_or_init(|| {
        Regex::new(r"(?i)(?:arxiv[:/]\s*)(\d{4}\.\d{4,5}(?:v\d+)?)").unwrap()
    });
    if let Some(cap) = re_arxiv.captures(text) {
        return Some(format!("arXiv:{}", &cap[1]));
    }
    None
}

pub fn fence_untrusted(source: &str, content: &str) -> String {
    let escaped = content
        .replace("</untrusted-content", "&lt;/untrusted-content")
        .replace("<untrusted-content", "&lt;untrusted-content");
    format!(
        "<untrusted-content source=\"{}\">\n{}\n</untrusted-content>",
        source.replace('"', "&quot;"),
        escaped
    )
}
