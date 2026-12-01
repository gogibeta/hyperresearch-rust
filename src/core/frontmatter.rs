use crate::models::{slugify, ContentType, NoteMeta, NoteStatus, NoteType, Tier};
use anyhow::{anyhow, Result};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use serde_yaml::{Mapping, Value};
use std::collections::BTreeMap;

pub struct ParsedFrontmatter {
    pub meta: NoteMeta,
    pub body: String,
    pub id_declared: bool,
    pub broken: bool,
}

fn parse_dt(v: &Value) -> Option<DateTime<Utc>> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    if let Ok(dt) = DateTime::parse_from_rfc3339(&s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(&s, "%Y-%m-%d") {
        return Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0)?).into();
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%d %H:%M:%S") {
        return Some(Utc.from_utc_datetime(&dt));
    }
    None
}

fn val_as_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn parse_tags(v: &Value) -> Result<Vec<String>> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::String(s) => Ok(s
            .split(',')
            .map(|t| t.trim().to_lowercase())
            .filter(|t| !t.is_empty())
            .collect()),
        Value::Sequence(seq) => {
            let mut out = Vec::new();
            for item in seq {
                if item.is_bool() {
                    return Err(anyhow!("YAML boolean tag is not allowed; quote tags like 'no' or 'on'"));
                }
                if let Some(s) = val_as_string(item) {
                    let t = s.trim().to_lowercase();
                    if !t.is_empty() {
                        out.push(t);
                    }
                } else if !item.is_null() {
                    return Err(anyhow!("Invalid tag value in frontmatter"));
                }
            }
            Ok(out)
        }
        Value::Bool(_) => Err(anyhow!("YAML boolean tag is not allowed")),
        other => {
            if let Some(s) = val_as_string(other) {
                Ok(vec![s.trim().to_lowercase()])
            } else {
                Err(anyhow!("Invalid tags value"))
            }
        }
    }
}

pub fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let trimmed = content.strip_prefix('\u{feff}').unwrap_or(content);
    if !trimmed.starts_with("---\n") && !trimmed.starts_with("---\r\n") {
        return (None, trimmed);
    }
    let after_open = if trimmed.starts_with("---\r\n") {
        &trimmed[5..]
    } else {
        &trimmed[4..]
    };

    let mut pos = 0;
    for line in after_open.split_inclusive('\n') {
        let stripped = line.trim_end_matches(['\r', '\n']);
        if stripped == "---" || stripped == "..." {
            let yaml = &after_open[..pos];
            let rest = &after_open[pos + line.len()..];
            return (Some(yaml), rest.trim_start_matches(['\r', '\n']));
        }
        pos += line.len();
    }
    (None, trimmed)
}

const KNOWN_KEYS: &[&str] = &[
    "title", "id", "tags", "created", "updated", "source", "source_domain",
    "fetched_at", "fetch_provider", "status", "type", "tier", "content_type",
    "aliases", "parent", "deprecated", "reviewed", "expires", "summary",
    "raw_file", "doi", "utility_score", "citation_count", "venue",
    "is_retracted", "oa_url", "oa_source", "oa_version", "oa_license",
    "oa_recovery_kind",
];

pub fn parse_frontmatter(content: &str, fallback_id: &str) -> ParsedFrontmatter {
    let (yaml_opt, body) = split_frontmatter(content);
    let Some(yaml_str) = yaml_opt else {
        let mut meta = NoteMeta::default();
        meta.id = slugify(fallback_id);
        meta.title = extract_h1(body).unwrap_or_else(|| fallback_id.to_string());
        return ParsedFrontmatter {
            meta,
            body: body.to_string(),
            id_declared: false,
            broken: false,
        };
    };

    let parsed: Result<Value, _> = serde_yaml::from_str(yaml_str);
    let Ok(Value::Mapping(map)) = parsed else {
        let mut meta = NoteMeta::default();
        meta.id = slugify(fallback_id);
        meta.title = extract_h1(body).unwrap_or_else(|| fallback_id.to_string());
        return ParsedFrontmatter {
            meta,
            body: body.to_string(),
            id_declared: false,
            broken: true,
        };
    };

    let mut meta = NoteMeta::default();
    let mut id_declared = false;
    let mut broken = false;
    let mut key_order = Vec::new();
    let mut extra = BTreeMap::new();

    for (k, v) in &map {
        let Some(ks) = k.as_str() else { continue };
        key_order.push(ks.to_string());
        match ks {
            "title" => {
                if let Some(s) = val_as_string(v) {
                    meta.title = s;
                }
            }
            "id" => {
                if let Some(s) = val_as_string(v) {
                    if !s.trim().is_empty() {
                        meta.id = slugify(&s);
                        id_declared = true;
                    }
                }
            }
            "tags" => match parse_tags(v) {
                Ok(t) => meta.tags = t,
                Err(_) => broken = true,
            },
            "created" => {
                if let Some(dt) = parse_dt(v) {
                    meta.created = dt;
                }
            }
            "updated" => meta.updated = parse_dt(v),
            "source" => meta.source = val_as_string(v),
            "source_domain" => meta.source_domain = val_as_string(v),
            "fetched_at" => meta.fetched_at = parse_dt(v),
            "fetch_provider" => meta.fetch_provider = val_as_string(v),
            "status" => {
                if let Some(s) = val_as_string(v) {
                    if let Some(st) = NoteStatus::from_str_opt(&s) {
                        meta.status = st;
                    }
                }
            }
            "type" => {
                if let Some(s) = val_as_string(v) {
                    if let Some(nt) = NoteType::from_str_opt(&s) {
                        meta.note_type = nt;
                    }
                }
            }
            "tier" => {
                if let Some(s) = val_as_string(v) {
                    meta.tier = Tier::from_str_opt(&s);
                }
            }
            "content_type" => {
                if let Some(s) = val_as_string(v) {
                    meta.content_type = ContentType::from_str_opt(&s);
                }
            }
            "aliases" => {
                if let Value::Sequence(seq) = v {
                    meta.aliases = seq.iter().filter_map(val_as_string).collect();
                } else if let Some(s) = val_as_string(v) {
                    meta.aliases = vec![s];
                }
            }
            "parent" => meta.parent = val_as_string(v),
            "deprecated" => {
                if let Some(b) = v.as_bool() {
                    meta.deprecated = b;
                }
            }
            "reviewed" => meta.reviewed = parse_dt(v),
            "expires" => meta.expires = parse_dt(v),
            "summary" => meta.summary = val_as_string(v),
            "raw_file" => meta.raw_file = val_as_string(v),
            "doi" => meta.doi = val_as_string(v),
            "utility_score" => meta.utility_score = v.as_f64(),
            "citation_count" => meta.citation_count = v.as_i64(),
            "venue" => meta.venue = val_as_string(v),
            "is_retracted" => meta.is_retracted = v.as_bool(),
            "oa_url" => meta.oa_url = val_as_string(v),
            "oa_source" => meta.oa_source = val_as_string(v),
            "oa_version" => meta.oa_version = val_as_string(v),
            "oa_license" => meta.oa_license = val_as_string(v),
            "oa_recovery_kind" => meta.oa_recovery_kind = val_as_string(v),
            _ => {
                extra.insert(ks.to_string(), v.clone());
            }
        }
    }

    if meta.id.is_empty() {
        meta.id = slugify(fallback_id);
    }
    if meta.title == "Untitled" || meta.title.trim().is_empty() {
        if let Some(h1) = extract_h1(body) {
            meta.title = h1;
        } else if !fallback_id.is_empty() {
            meta.title = fallback_id.to_string();
        }
    }
    meta.key_order = key_order;
    meta.extra = extra;

    ParsedFrontmatter {
        meta,
        body: body.to_string(),
        id_declared,
        broken,
    }
}

pub fn extract_h1(body: &str) -> Option<String> {
    for line in body.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("# ") {
            let h = rest.trim();
            if !h.is_empty() {
                return Some(h.to_string());
            }
        }
    }
    None
}

fn meta_field_value(meta: &NoteMeta, key: &str) -> Option<Value> {
    match key {
        "title" => Some(Value::String(meta.title.clone())),
        "id" => {
            if meta.id.is_empty() { None } else { Some(Value::String(meta.id.clone())) }
        }
        "tags" => {
            if meta.tags.is_empty() {
                None
            } else {
                Some(Value::Sequence(meta.tags.iter().map(|t| Value::String(t.clone())).collect()))
            }
        }
        "created" => Some(Value::String(meta.created.to_rfc3339())),
        "updated" => meta.updated.map(|d| Value::String(d.to_rfc3339())),
        "source" => meta.source.clone().map(Value::String),
        "source_domain" => meta.source_domain.clone().map(Value::String),
        "fetched_at" => meta.fetched_at.map(|d| Value::String(d.to_rfc3339())),
        "fetch_provider" => meta.fetch_provider.clone().map(Value::String),
        "status" => Some(Value::String(meta.status.as_str().to_string())),
        "type" => Some(Value::String(meta.note_type.as_str().to_string())),
        "tier" => meta.tier.map(|t| Value::String(t.as_str().to_string())),
        "content_type" => meta.content_type.map(|c| Value::String(c.as_str().to_string())),
        "aliases" => {
            if meta.aliases.is_empty() {
                None
            } else {
                Some(Value::Sequence(meta.aliases.iter().map(|a| Value::String(a.clone())).collect()))
            }
        }
        "parent" => meta.parent.clone().map(Value::String),
        "deprecated" => if meta.deprecated { Some(Value::Bool(true)) } else { None },
        "reviewed" => meta.reviewed.map(|d| Value::String(d.to_rfc3339())),
        "expires" => meta.expires.map(|d| Value::String(d.to_rfc3339())),
        "summary" => meta.summary.clone().map(Value::String),
        "raw_file" => meta.raw_file.clone().map(Value::String),
        "doi" => meta.doi.clone().map(Value::String),
        "utility_score" => meta.utility_score.map(Value::from),
        "citation_count" => meta.citation_count.map(Value::from),
        "venue" => meta.venue.clone().map(Value::String),
        "is_retracted" => meta.is_retracted.map(Value::Bool),
        "oa_url" => meta.oa_url.clone().map(Value::String),
        "oa_source" => meta.oa_source.clone().map(Value::String),
        "oa_version" => meta.oa_version.clone().map(Value::String),
        "oa_license" => meta.oa_license.clone().map(Value::String),
        "oa_recovery_kind" => meta.oa_recovery_kind.clone().map(Value::String),
        other => meta.extra.get(other).cloned(),
    }
}

pub fn serialize_frontmatter(meta: &NoteMeta) -> Result<String> {
    let mut map = Mapping::new();
    let mut seen = std::collections::HashSet::new();

    for key in &meta.key_order {
        if seen.insert(key.clone()) {
            if let Some(v) = meta_field_value(meta, key) {
                map.insert(Value::String(key.clone()), v);
            }
        }
    }

    for &key in KNOWN_KEYS {
        if seen.insert(key.to_string()) {
            if let Some(v) = meta_field_value(meta, key) {
                map.insert(Value::String(key.to_string()), v);
            }
        }
    }

    for (k, v) in &meta.extra {
        if seen.insert(k.clone()) {
            map.insert(Value::String(k.clone()), v.clone());
        }
    }

    let yaml = serde_yaml::to_string(&Value::Mapping(map))?;
    let yaml_clean = yaml.strip_prefix("---\n").unwrap_or(&yaml);
    Ok(format!("---\n{}---\n", yaml_clean))
}
