use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FetchSettings {
    pub page_timeout_ms: u64,
    pub pdf_timeout_s: u64,
    pub pdf_verify_tls: bool,
    pub browser_verify_tls: bool,
    pub min_pdf_bytes: usize,
    pub max_html_bytes: usize,
    pub max_pdf_bytes: usize,
    pub max_image_bytes: usize,
    pub allow_private_hosts: Vec<String>,
    pub wait_initial_ms: u64,
    pub poll_interval_ms: u64,
    pub stable_checks: usize,
    pub max_checks: usize,
    pub image_timeout_s: u64,
    pub visible_browser_domains: Vec<String>,
}

impl Default for FetchSettings {
    fn default() -> Self {
        Self {
            page_timeout_ms: 30_000,
            pdf_timeout_s: 30,
            pdf_verify_tls: true,
            browser_verify_tls: true,
            min_pdf_bytes: 100,
            max_html_bytes: 10 * 1024 * 1024,
            max_pdf_bytes: 25 * 1024 * 1024,
            max_image_bytes: 2 * 1024 * 1024,
            allow_private_hosts: Vec::new(),
            wait_initial_ms: 2000,
            poll_interval_ms: 500,
            stable_checks: 2,
            max_checks: 16,
            image_timeout_s: 15,
            visible_browser_domains: vec![
                "linkedin.com".into(),
                "twitter.com".into(),
                "x.com".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct JunkGates {
    pub min_content_chars: usize,
    pub login_wall_max_chars: usize,
    pub cookie_wall_max_chars: usize,
    pub binary_garbage_ratio: f64,
    pub sample_window: usize,
    pub login_sample_chars: usize,
    pub extra_login_signals: Vec<String>,
    pub extra_junk_signals: Vec<String>,
}

impl Default for JunkGates {
    fn default() -> Self {
        Self {
            min_content_chars: 300,
            login_wall_max_chars: 1000,
            cookie_wall_max_chars: 1500,
            binary_garbage_ratio: 0.05,
            sample_window: 2000,
            login_sample_chars: 500,
            extra_login_signals: Vec::new(),
            extra_junk_signals: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AssetSettings {
    pub max_images: usize,
    pub min_image_bytes: usize,
}

impl Default for AssetSettings {
    fn default() -> Self {
        Self {
            max_images: 5,
            min_image_bytes: 50_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DedupSettings {
    pub shingle_size: usize,
    pub minhash_perm: usize,
    pub lsh_bands: usize,
    pub lsh_switchover: usize,
    pub default_threshold: f64,
}

impl Default for DedupSettings {
    fn default() -> Self {
        Self {
            shingle_size: 3,
            minhash_perm: 128,
            lsh_bands: 16,
            lsh_switchover: 200,
            default_threshold: 0.6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ChromeSettings {
    pub enabled: bool,
    pub escalation_utility_threshold: f64,
    pub max_items_per_run: usize,
    pub drain_batch_size: usize,
    pub scholar_enabled: bool,
}

impl Default for ChromeSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            escalation_utility_threshold: 8.0,
            max_items_per_run: 25,
            drain_batch_size: 10,
            scholar_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RankingSettings {
    pub w_tier: f64,
    pub w_utility: f64,
    pub w_authority: f64,
    pub w_centrality: f64,
    pub tier_ground_truth: f64,
    pub tier_institutional: f64,
    pub tier_practitioner: f64,
    pub tier_commentary: f64,
    pub tier_unknown: f64,
    pub retraction_floor: f64,
    pub api_cache_ttl_days: i64,
}

impl Default for RankingSettings {
    fn default() -> Self {
        Self {
            w_tier: 0.35,
            w_utility: 0.20,
            w_authority: 0.25,
            w_centrality: 0.20,
            tier_ground_truth: 1.0,
            tier_institutional: 0.85,
            tier_practitioner: 0.7,
            tier_commentary: 0.4,
            tier_unknown: 0.6,
            retraction_floor: 0.05,
            api_cache_ttl_days: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EmbeddingSettings {
    pub provider: String,
    pub model: String,
    pub body_chars: usize,
}

impl Default for EmbeddingSettings {
    fn default() -> Self {
        Self {
            provider: "none".into(),
            model: String::new(),
            body_chars: 1500,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LintSettings {
    pub extract_min_words: usize,
    pub extract_coverage_divisor: usize,
    pub stale_review_days: i64,
}

impl Default for LintSettings {
    fn default() -> Self {
        Self {
            extract_min_words: 150,
            extract_coverage_divisor: 3,
            stale_review_days: 90,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ScholarSettings {
    pub oa_recovery: bool,
    pub contact_email: String,
    pub oa_min_full_text_chars: usize,
    pub oa_prefer_published: bool,
    pub oa_max_attempts: usize,
    pub oa_rescue_blocked: bool,
}

impl Default for ScholarSettings {
    fn default() -> Self {
        Self {
            oa_recovery: true,
            contact_email: String::new(),
            oa_min_full_text_chars: 6000,
            oa_prefer_published: true,
            oa_max_attempts: 3,
            oa_rescue_blocked: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultConfig {
    pub name: String,
    pub default_status: String,
    pub research_dir: String,
    pub search_title_weight: f64,
    pub search_body_weight: f64,
    pub search_tags_weight: f64,
    pub search_aliases_weight: f64,
    pub search_boost_evergreen: f64,
    pub search_penalize_deprecated: f64,
    pub search_penalize_stale: f64,
    pub search_default_limit: usize,
    pub search_chars_per_token: usize,
    pub search_snippet_len: usize,
    pub auto_sync: bool,
    pub exclude_patterns: Vec<String>,
    pub web_provider: String,
    pub web_profile: String,
    pub web_magic: bool,
    pub pipeline_profile: String,
    #[serde(default, rename = "profile")]
    pub profile_overlays: BTreeMap<String, toml::Value>,
    pub fetch: FetchSettings,
    pub junk: JunkGates,
    pub assets: AssetSettings,
    pub dedup: DedupSettings,
    pub chrome: ChromeSettings,
    pub ranking: RankingSettings,
    pub embedding: EmbeddingSettings,
    pub lint: LintSettings,
    pub scholar: ScholarSettings,
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            name: "Research Base".into(),
            default_status: "draft".into(),
            research_dir: "research".into(),
            search_title_weight: 10.0,
            search_body_weight: 1.0,
            search_tags_weight: 5.0,
            search_aliases_weight: 3.0,
            search_boost_evergreen: 1.5,
            search_penalize_deprecated: 0.3,
            search_penalize_stale: 0.7,
            search_default_limit: 20,
            search_chars_per_token: 4,
            search_snippet_len: 200,
            auto_sync: true,
            exclude_patterns: vec![
                ".hyperresearch".into(),
                ".git".into(),
                ".claude".into(),
                ".codex".into(),
                "node_modules".into(),
                "assets".into(),
                "raw".into(),
                "_runs".into(),
            ],
            web_provider: "builtin".into(),
            web_profile: String::new(),
            web_magic: false,
            pipeline_profile: "full".into(),
            profile_overlays: BTreeMap::new(),
            fetch: FetchSettings::default(),
            junk: JunkGates::default(),
            assets: AssetSettings::default(),
            dedup: DedupSettings::default(),
            chrome: ChromeSettings::default(),
            ranking: RankingSettings::default(),
            embedding: EmbeddingSettings::default(),
            lint: LintSettings::default(),
            scholar: ScholarSettings::default(),
        }
    }
}

impl VaultConfig {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let cfg: VaultConfig = toml::from_str(&raw)?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let s = toml::to_string_pretty(self)?;
        fs::write(path, s)?;
        Ok(())
    }

    pub fn get_key(&self, key: &str) -> Result<serde_json::Value> {
        let val = serde_json::to_value(self)?;
        let mut cur = &val;
        for part in key.split('.') {
            cur = cur
                .get(part)
                .ok_or_else(|| anyhow!("Unknown config key: {}", key))?;
        }
        Ok(cur.clone())
    }

    pub fn set_key(&mut self, key: &str, raw_value: &str) -> Result<()> {
        let mut val = serde_json::to_value(&*self)?;
        let parsed: serde_json::Value = if raw_value == "true" {
            serde_json::Value::Bool(true)
        } else if raw_value == "false" {
            serde_json::Value::Bool(false)
        } else if let Ok(n) = raw_value.parse::<i64>() {
            serde_json::Value::Number(n.into())
        } else if let Ok(f) = raw_value.parse::<f64>() {
            serde_json::Number::from_f64(f)
                .map(serde_json::Value::Number)
                .unwrap_or_else(|| serde_json::Value::String(raw_value.into()))
        } else if raw_value.starts_with('[') || raw_value.starts_with('{') {
            serde_json::from_str(raw_value)
                .unwrap_or_else(|_| serde_json::Value::String(raw_value.into()))
        } else {
            serde_json::Value::String(raw_value.into())
        };

        let parts: Vec<&str> = key.split('.').collect();
        let mut cur = &mut val;
        for part in &parts[..parts.len() - 1] {
            cur = cur
                .get_mut(*part)
                .ok_or_else(|| anyhow!("Unknown config section: {}", part))?;
        }
        let leaf = parts[parts.len() - 1];
        if let Some(obj) = cur.as_object_mut() {
            if !obj.contains_key(leaf) {
                return Err(anyhow!("Unknown config key: {}", key));
            }
            obj.insert(leaf.to_string(), parsed);
        } else {
            return Err(anyhow!("Config path is not a table: {}", key));
        }

        let updated: VaultConfig = serde_json::from_value(val)?;
        *self = updated;
        Ok(())
    }
}
