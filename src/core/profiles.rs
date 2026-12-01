use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub type Range = (usize, usize);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelMap {
    pub fetcher: String,
    pub source_analyst: String,
    pub loci_analyst: String,
    pub depth_investigator: String,
    pub corpus_critic: String,
    pub cite_checker: String,
    pub browser_fetcher: String,
    pub draft_orchestrator: String,
    pub synthesizer: String,
    pub critics: String,
    pub patcher: String,
    pub polish_auditor: String,
    pub readability_recommender: String,
}

impl Default for ModelMap {
    fn default() -> Self {
        Self {
            fetcher: "sonnet".into(),
            source_analyst: "sonnet".into(),
            loci_analyst: "sonnet".into(),
            depth_investigator: "sonnet".into(),
            corpus_critic: "sonnet".into(),
            cite_checker: "sonnet".into(),
            browser_fetcher: "sonnet".into(),
            draft_orchestrator: "opus".into(),
            synthesizer: "opus".into(),
            critics: "opus".into(),
            patcher: "opus".into(),
            polish_auditor: "opus".into(),
            readability_recommender: "opus".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CodexModelMap {
    pub fetcher: Option<String>,
    pub source_analyst: Option<String>,
    pub loci_analyst: Option<String>,
    pub depth_investigator: Option<String>,
    pub corpus_critic: Option<String>,
    pub cite_checker: Option<String>,
    pub browser_fetcher: Option<String>,
    pub draft_orchestrator: Option<String>,
    pub synthesizer: Option<String>,
    pub critics: Option<String>,
    pub patcher: Option<String>,
    pub polish_auditor: Option<String>,
    pub readability_recommender: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    pub description: String,
    pub steps: Vec<u32>,
    pub chapters: Range,
    pub chapter_concurrency: usize,
    pub chapter_source_target: Range,
    pub source_min: usize,
    pub source_target: Range,
    pub planned_searches: Range,
    pub candidate_urls: Range,
    pub deduped_urls: Range,
    pub batch_size: Range,
    pub batch_count: Range,
    pub waves: Range,
    pub adversarial_searches_min: usize,
    pub utility_scoring: bool,
    pub source_analyst_cap: usize,
    pub source_analyst_word_trigger: usize,
    pub fetcher_chase: Range,
    pub fetcher_chase_cap: usize,
    pub loci_analysts: usize,
    pub loci_max: usize,
    pub depth_budget_total: usize,
    pub depth_budget_brackets: Vec<Range>,
    pub investigator_max: usize,
    pub depth_default_budget: usize,
    pub comparisons_tensions: Range,
    pub source_tensions: Range,
    pub tension_survey: Range,
    pub tension_full_reads: Range,
    pub corpus_critic_gaps: Range,
    pub corpus_critic_fetchers: Range,
    pub claims_cap: Range,
    pub claims_min: usize,
    pub draft_count: usize,
    pub single_draft_reads: Range,
    pub must_read: BTreeMap<String, Range>,
    pub word_targets: BTreeMap<String, Range>,
    pub char_targets_no_word_boundary: BTreeMap<String, Range>,
    pub chars_per_word_no_word_boundary: f64,
    pub citation_density_min: f64,
    pub citation_totals: BTreeMap<String, Range>,
    pub critic_finding_caps: BTreeMap<String, usize>,
    pub gap_fetch_cap: usize,
    pub gap_fetch_fetchers: Range,
    pub readability_rec_cap: usize,
    pub vault_check_interval_s: usize,
    pub wave_done_ratio: f64,
    pub time_estimate: String,
    #[serde(default)]
    pub models: ModelMap,
    #[serde(default)]
    pub codex_models: CodexModelMap,
}

pub const GEAR_PROFILES: &[&str] = &["full", "premier"];

fn map_ranges(pairs: &[(&str, Range)]) -> BTreeMap<String, Range> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), *v)).collect()
}

fn map_caps(pairs: &[(&str, usize)]) -> BTreeMap<String, usize> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), *v)).collect()
}

pub fn builtin_profile(name: &str) -> Option<Profile> {
    let full = Profile {
        name: "full".into(),
        extends: None,
        description: "Default deep-research pipeline — 70–120 sources, full adversarial critics, triple-draft synthesis.".into(),
        steps: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        chapters: (0, 0),
        chapter_concurrency: 1,
        chapter_source_target: (40, 80),
        source_min: 60,
        source_target: (70, 120),
        planned_searches: (18, 30),
        candidate_urls: (120, 220),
        deduped_urls: (80, 150),
        batch_size: (8, 12),
        batch_count: (8, 14),
        waves: (2, 4),
        adversarial_searches_min: 4,
        utility_scoring: true,
        source_analyst_cap: 12,
        source_analyst_word_trigger: 4000,
        fetcher_chase: (2, 4),
        fetcher_chase_cap: 3,
        loci_analysts: 3,
        loci_max: 8,
        depth_budget_total: 40,
        depth_budget_brackets: vec![(3, 5), (5, 8), (8, 12)],
        investigator_max: 8,
        depth_default_budget: 5,
        comparisons_tensions: (4, 8),
        source_tensions: (5, 10),
        tension_survey: (8, 15),
        tension_full_reads: (4, 8),
        corpus_critic_gaps: (3, 6),
        corpus_critic_fetchers: (2, 4),
        claims_cap: (120, 220),
        claims_min: 40,
        draft_count: 3,
        single_draft_reads: (25, 45),
        must_read: map_ranges(&[("light", (8, 15)), ("full", (25, 45)), ("premier", (35, 60))]),
        word_targets: map_ranges(&[("light", (2000, 4000)), ("full", (5000, 10000)), ("premier", (8000, 16000))]),
        char_targets_no_word_boundary: map_ranges(&[("light", (6000, 12000)), ("full", (15000, 30000)), ("premier", (24000, 48000))]),
        chars_per_word_no_word_boundary: 3.0,
        citation_density_min: 0.6,
        citation_totals: map_ranges(&[("light", (15, 35)), ("full", (50, 120)), ("premier", (80, 180))]),
        critic_finding_caps: map_caps(&[("dialectic", 12), ("depth", 12), ("width", 10), ("instruction", 16)]),
        gap_fetch_cap: 6,
        gap_fetch_fetchers: (2, 4),
        readability_rec_cap: 40,
        vault_check_interval_s: 45,
        wave_done_ratio: 0.85,
        time_estimate: "~35–60 minutes".into(),
        models: ModelMap::default(),
        codex_models: CodexModelMap::default(),
    };

    match name {
        "full" => Some(full),
        "light" => {
            let mut p = full;
            p.name = "light".into();
            p.description = "Fast research pass — 15–30 sources, single draft, streamlined verification.".into();
            p.steps = vec![1, 2, 3, 9, 10, 12, 14, 15];
            p.source_min = 12;
            p.source_target = (15, 30);
            p.planned_searches = (6, 12);
            p.candidate_urls = (30, 60);
            p.deduped_urls = (20, 40);
            p.batch_size = (5, 8);
            p.batch_count = (3, 6);
            p.waves = (1, 2);
            p.adversarial_searches_min = 2;
            p.loci_analysts = 1;
            p.loci_max = 4;
            p.depth_budget_total = 12;
            p.claims_cap = (30, 60);
            p.claims_min = 12;
            p.draft_count = 1;
            p.time_estimate = "~10–20 minutes".into();
            Some(p)
        }
        "premier" => {
            let mut p = full;
            p.name = "premier".into();
            p.description = "Maximum-depth single-report pipeline — 120–200 sources, expanded critics and depth budget.".into();
            p.source_min = 100;
            p.source_target = (120, 200);
            p.planned_searches = (28, 45);
            p.candidate_urls = (200, 350);
            p.deduped_urls = (140, 240);
            p.loci_max = 12;
            p.depth_budget_total = 70;
            p.claims_cap = (200, 350);
            p.claims_min = 70;
            p.critic_finding_caps = map_caps(&[("dialectic", 18), ("depth", 18), ("width", 14), ("instruction", 22)]);
            p.gap_fetch_cap = 8;
            p.readability_rec_cap = 60;
            p.vault_check_interval_s = 60;
            p.time_estimate = "~60–110 minutes".into();
            Some(p)
        }
        "dissertation" => {
            let mut p = full;
            p.name = "dissertation".into();
            p.description = "Chaptered dissertation-scale runs — 300–450 sources across 4–10 chapters, 25K–80K words.".into();
            p.chapters = (4, 10);
            p.chapter_concurrency = 2;
            p.chapter_source_target = (40, 80);
            p.source_min = 250;
            p.source_target = (300, 450);
            p.loci_max = 20;
            p.depth_budget_total = 160;
            p.claims_cap = (400, 600);
            p.claims_min = 100;
            p.draft_count = 1;
            p.must_read.insert("dissertation".into(), (35, 50));
            p.word_targets.insert("dissertation".into(), (25000, 80000));
            p.char_targets_no_word_boundary.insert("dissertation".into(), (75000, 240000));
            p.citation_totals.insert("dissertation".into(), (300, 600));
            p.critic_finding_caps = map_caps(&[("dialectic", 24), ("depth", 24), ("width", 20), ("instruction", 30)]);
            p.gap_fetch_cap = 10;
            p.readability_rec_cap = 100;
            p.vault_check_interval_s = 120;
            p.time_estimate = "~4–8 hours".into();
            Some(p)
        }
        _ => None,
    }
}

pub fn builtin_names() -> &'static [&'static str] {
    &["light", "full", "premier", "dissertation"]
}

fn load_overlays(config_path: Option<&Path>) -> Result<BTreeMap<String, toml::Value>> {
    let Some(path) = config_path else {
        return Ok(BTreeMap::new());
    };
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let raw = fs::read_to_string(path)?;
    let val: toml::Value = toml::from_str(&raw)?;
    let mut out = BTreeMap::new();
    if let Some(tbl) = val.get("profile").and_then(|v| v.as_table()) {
        for (k, v) in tbl {
            out.insert(k.clone(), v.clone());
        }
    }
    Ok(out)
}

pub fn list_profiles(config_path: Option<&Path>) -> Result<Vec<String>> {
    let mut names: Vec<String> = builtin_names().iter().map(|s| (*s).to_string()).collect();
    for k in load_overlays(config_path)?.keys() {
        if !names.contains(k) {
            names.push(k.clone());
        }
    }
    Ok(names)
}

pub fn resolve_profile(name: &str, config_path: Option<&Path>) -> Result<Profile> {
    let overlays = load_overlays(config_path)?;
    let base = if let Some(b) = builtin_profile(name) {
        b
    } else if let Some(ov) = overlays.get(name) {
        let ext = ov
            .get("extends")
            .and_then(|v| v.as_str())
            .unwrap_or("full");
        let mut b = builtin_profile(ext)
            .ok_or_else(|| anyhow!("profile '{}' extends unknown base '{}'", name, ext))?;
        b.name = name.to_string();
        b.extends = Some(ext.to_string());
        b
    } else {
        let avail = list_profiles(config_path)?.join(", ");
        return Err(anyhow!("unknown profile '{}'. Available: {}", name, avail));
    };

    if let Some(ov) = overlays.get(name) {
        let mut base_json = serde_json::to_value(&base)?;
        let ov_json = serde_json::to_value(ov)?;
        if let (Some(bo), Some(oo)) = (base_json.as_object_mut(), ov_json.as_object()) {
            for (k, v) in oo {
                if k != "extends" {
                    bo.insert(k.clone(), v.clone());
                }
            }
        }
        let merged: Profile = serde_json::from_value(base_json)?;
        Ok(merged)
    } else {
        Ok(base)
    }
}
