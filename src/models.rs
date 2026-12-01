use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NoteStatus {
    #[default]
    Draft,
    Review,
    Evergreen,
    Stale,
    Deprecated,
    Archive,
}

impl NoteStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Review => "review",
            Self::Evergreen => "evergreen",
            Self::Stale => "stale",
            Self::Deprecated => "deprecated",
            Self::Archive => "archive",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "draft" => Some(Self::Draft),
            "review" => Some(Self::Review),
            "evergreen" => Some(Self::Evergreen),
            "stale" => Some(Self::Stale),
            "deprecated" => Some(Self::Deprecated),
            "archive" => Some(Self::Archive),
            _ => None,
        }
    }
}

impl std::fmt::Display for NoteStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum NoteType {
    #[default]
    Note,
    Raw,
    Index,
    Moc,
    Interim,
    SourceAnalysis,
}

impl NoteType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Note => "note",
            Self::Raw => "raw",
            Self::Index => "index",
            Self::Moc => "moc",
            Self::Interim => "interim",
            Self::SourceAnalysis => "source-analysis",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "note" => Some(Self::Note),
            "raw" => Some(Self::Raw),
            "index" => Some(Self::Index),
            "moc" => Some(Self::Moc),
            "interim" => Some(Self::Interim),
            "source-analysis" | "source_analysis" => Some(Self::SourceAnalysis),
            _ => None,
        }
    }
}

impl std::fmt::Display for NoteType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    GroundTruth,
    Institutional,
    Practitioner,
    Commentary,
    Unknown,
}

impl Tier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::GroundTruth => "ground_truth",
            Self::Institutional => "institutional",
            Self::Practitioner => "practitioner",
            Self::Commentary => "commentary",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "ground_truth" | "ground-truth" => Some(Self::GroundTruth),
            "institutional" => Some(Self::Institutional),
            "practitioner" => Some(Self::Practitioner),
            "commentary" => Some(Self::Commentary),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

impl std::fmt::Display for Tier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContentType {
    Paper,
    Docs,
    Article,
    Blog,
    Forum,
    Dataset,
    Policy,
    Code,
    Book,
    Transcript,
    Review,
    Unknown,
}

impl ContentType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Paper => "paper",
            Self::Docs => "docs",
            Self::Article => "article",
            Self::Blog => "blog",
            Self::Forum => "forum",
            Self::Dataset => "dataset",
            Self::Policy => "policy",
            Self::Code => "code",
            Self::Book => "book",
            Self::Transcript => "transcript",
            Self::Review => "review",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "paper" => Some(Self::Paper),
            "docs" => Some(Self::Docs),
            "article" => Some(Self::Article),
            "blog" => Some(Self::Blog),
            "forum" => Some(Self::Forum),
            "dataset" => Some(Self::Dataset),
            "policy" => Some(Self::Policy),
            "code" => Some(Self::Code),
            "book" => Some(Self::Book),
            "transcript" => Some(Self::Transcript),
            "review" => Some(Self::Review),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

impl std::fmt::Display for ContentType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unicode-aware slugify matching hyperresearch Python semantics.
pub fn slugify(text: &str) -> String {
    static RE_STRIP: OnceLock<Regex> = OnceLock::new();
    static RE_WS: OnceLock<Regex> = OnceLock::new();
    static RE_DASH: OnceLock<Regex> = OnceLock::new();

    let re_strip = RE_STRIP.get_or_init(|| Regex::new(r"[^\w\s-]").unwrap());
    let re_ws = RE_WS.get_or_init(|| Regex::new(r"\s+").unwrap());
    let re_dash = RE_DASH.get_or_init(|| Regex::new(r"-+").unwrap());

    let nfc: String = text.nfc().collect();
    let lower = nfc.to_lowercase();
    let trimmed = lower.trim();
    let stripped = re_strip.replace_all(trimmed, "");
    let dashed = re_ws.replace_all(&stripped, "-");
    let collapsed = re_dash.replace_all(&dashed, "-");
    let mut result = collapsed.trim_matches('-').to_string();

    if result.is_empty() {
        let mut hasher = Sha256::new();
        hasher.update(trimmed.as_bytes());
        let hex_hash = hex::encode(hasher.finalize());
        result = format!("note-{}", &hex_hash[..8]);
    }

    if result.chars().count() > 80 {
        result = result.chars().take(80).collect();
    }
    if result.len() > 200 {
        let mut end = 200;
        while !result.is_char_boundary(end) && end > 0 {
            end -= 1;
        }
        result.truncate(end);
    }
    result.trim_end_matches('-').to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteMeta {
    pub title: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default = "Utc::now")]
    pub created: DateTime<Utc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fetch_provider: Option<String>,
    #[serde(default)]
    pub status: NoteStatus,
    #[serde(default, rename = "type")]
    pub note_type: NoteType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_type: Option<ContentType>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default)]
    pub deprecated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utility_score: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub citation_count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub venue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_retracted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_license: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oa_recovery_kind: Option<String>,
    #[serde(skip)]
    pub extra: BTreeMap<String, serde_yaml::Value>,
    #[serde(skip)]
    pub key_order: Vec<String>,
}

impl Default for NoteMeta {
    fn default() -> Self {
        Self {
            title: "Untitled".to_string(),
            id: String::new(),
            tags: Vec::new(),
            created: Utc::now(),
            updated: None,
            source: None,
            source_domain: None,
            fetched_at: None,
            fetch_provider: None,
            status: NoteStatus::Draft,
            note_type: NoteType::Note,
            tier: None,
            content_type: None,
            aliases: Vec::new(),
            parent: None,
            deprecated: false,
            reviewed: None,
            expires: None,
            summary: None,
            raw_file: None,
            doi: None,
            utility_score: None,
            citation_count: None,
            venue: None,
            is_retracted: None,
            oa_url: None,
            oa_source: None,
            oa_version: None,
            oa_license: None,
            oa_recovery_kind: None,
            extra: BTreeMap::new(),
            key_order: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub meta: NoteMeta,
    pub body: String,
    pub path: String,
    #[serde(default)]
    pub frontmatter_broken: bool,
    #[serde(default)]
    pub id_declared: bool,
    #[serde(default)]
    pub content_hash: String,
    #[serde(default)]
    pub word_count: usize,
    #[serde(default)]
    pub outgoing_links: Vec<String>,
    #[serde(default)]
    pub meta_derived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkEntry {
    pub source_id: String,
    pub target_ref: String,
    pub target_id: Option<String>,
    pub line_number: i64,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BacklinkEntry {
    pub source_id: String,
    pub source_title: String,
    pub source_path: String,
    pub line_number: i64,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub path: String,
    pub status: String,
    pub tags: Vec<String>,
    pub created: String,
    pub updated: Option<String>,
    pub score: f64,
    pub snippet: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope<T: Serialize> {
    pub ok: bool,
    pub data: Option<T>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub count: Option<usize>,
    pub vault: Option<String>,
    pub timestamp: String,
}

impl<T: Serialize> Envelope<T> {
    pub fn success(data: T, count: Option<usize>, vault: Option<String>) -> Self {
        Self {
            ok: true,
            data: Some(data),
            error: None,
            error_code: None,
            count,
            vault,
            timestamp: Utc::now().to_rfc3339(),
        }
    }
}

impl Envelope<serde_json::Value> {
    pub fn err(message: impl Into<String>, code: impl Into<String>, vault: Option<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(message.into()),
            error_code: Some(code.into()),
            count: None,
            vault,
            timestamp: Utc::now().to_rfc3339(),
        }
    }
}
