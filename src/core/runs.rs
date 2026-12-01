use crate::core::profiles::resolve_profile;
use crate::core::vault::Vault;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

pub const STEP_STATUSES: &[&str] = &["pending", "running", "done", "skipped", "failed"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunManifest {
    pub vault_tag: String,
    pub profile: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_on: Option<String>,
    #[serde(default)]
    pub budget_usd: Option<f64>,
    #[serde(default)]
    pub max_sources: Option<usize>,
    #[serde(default)]
    pub max_notes: Option<usize>,
    #[serde(default)]
    pub spend_usd: f64,
    #[serde(default)]
    pub sources_count: usize,
    #[serde(default)]
    pub notes_count: usize,
    #[serde(default)]
    pub agents_spawned: usize,
    #[serde(default)]
    pub steps: BTreeMap<String, Value>,
    #[serde(default)]
    pub chapters: BTreeMap<String, Value>,
    #[serde(default)]
    pub levers: BTreeMap<String, String>,
}

pub fn run_dir(vault: &Vault, vault_tag: &str) -> PathBuf {
    vault.runs_dir().join(vault_tag)
}

pub fn manifest_path(vault: &Vault, vault_tag: &str) -> PathBuf {
    run_dir(vault, vault_tag).join("manifest.json")
}

pub fn events_path(vault: &Vault, vault_tag: &str) -> PathBuf {
    run_dir(vault, vault_tag).join("events.jsonl")
}

pub fn init_run(
    vault: &Vault,
    vault_tag: &str,
    profile_name: Option<&str>,
    budget: Option<f64>,
    max_sources: Option<usize>,
    max_notes: Option<usize>,
    query_file: Option<&str>,
) -> Result<RunManifest> {
    let tag = vault_tag.trim();
    if tag.is_empty() || tag.contains('/') || tag.contains('\\') || tag.contains("..") {
        return Err(anyhow!("Invalid vault_tag: '{}'", vault_tag));
    }
    let dir = run_dir(vault, tag);
    let mpath = manifest_path(vault, tag);
    if mpath.exists() {
        return Err(anyhow!("Run '{}' already exists at {}", tag, dir.display()));
    }
    fs::create_dir_all(&dir)?;

    let prof_name = profile_name.unwrap_or(&vault.config.pipeline_profile);
    let profile = resolve_profile(prof_name, Some(&vault.config_path()))?;

    let mut steps = BTreeMap::new();
    for s in &profile.steps {
        steps.insert(
            s.to_string(),
            json!({ "status": "pending", "updated_at": null }),
        );
    }

    if let Some(qf) = query_file {
        let src = PathBuf::from(qf);
        if src.exists() {
            fs::copy(&src, dir.join("query.md"))?;
        }
    }

    let now = Utc::now().to_rfc3339();
    let manifest = RunManifest {
        vault_tag: tag.to_string(),
        profile: profile.name,
        status: "running".into(),
        created_at: now.clone(),
        updated_at: now,
        finished_at: None,
        blocked_on: None,
        budget_usd: budget,
        max_sources,
        max_notes,
        spend_usd: 0.0,
        sources_count: 0,
        notes_count: 0,
        agents_spawned: 0,
        steps,
        chapters: BTreeMap::new(),
        levers: BTreeMap::new(),
    };

    save_manifest(vault, &manifest)?;
    record_event(vault, tag, "run_init", json!({ "profile": manifest.profile }))?;
    Ok(manifest)
}

pub fn load_manifest(vault: &Vault, vault_tag: &str) -> Result<RunManifest> {
    let p = manifest_path(vault, vault_tag);
    if !p.exists() {
        return Err(anyhow!("Run '{}' not found", vault_tag));
    }
    let raw = fs::read_to_string(&p)?;
    let m: RunManifest = serde_json::from_str(&raw)?;
    Ok(m)
}

pub fn save_manifest(vault: &Vault, manifest: &RunManifest) -> Result<()> {
    let p = manifest_path(vault, &manifest.vault_tag);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(manifest)?)?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

pub fn record_event(vault: &Vault, vault_tag: &str, event_type: &str, data: Value) -> Result<()> {
    let p = events_path(vault, vault_tag);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(&p)?;
    let entry = json!({
        "timestamp": Utc::now().to_rfc3339(),
        "type": event_type,
        "data": data,
    });
    writeln!(f, "{}", serde_json::to_string(&entry)?)?;
    Ok(())
}

pub fn set_step(
    vault: &Vault,
    vault_tag: &str,
    step: &str,
    status: &str,
    chapter: Option<&str>,
) -> Result<RunManifest> {
    if !STEP_STATUSES.contains(&status) {
        return Err(anyhow!(
            "Invalid step status '{}'. Expected one of: {}",
            status,
            STEP_STATUSES.join(", ")
        ));
    }
    let mut m = load_manifest(vault, vault_tag)?;
    let now = Utc::now().to_rfc3339();
    let key = match chapter {
        Some(ch) => format!("{}:{}", ch, step),
        None => step.to_string(),
    };
    m.steps.insert(
        key.clone(),
        json!({ "status": status, "updated_at": now }),
    );
    m.updated_at = now;
    save_manifest(vault, &m)?;
    record_event(vault, vault_tag, "step", json!({ "step": key, "status": status }))?;
    Ok(m)
}

pub fn add_spend(
    vault: &Vault,
    vault_tag: &str,
    usd: f64,
    sources: usize,
    notes: usize,
    agents: usize,
) -> Result<RunManifest> {
    let mut m = load_manifest(vault, vault_tag)?;
    m.spend_usd += usd;
    m.sources_count += sources;
    m.notes_count += notes;
    m.agents_spawned += agents;
    m.updated_at = Utc::now().to_rfc3339();

    if let Some(budget) = m.budget_usd {
        if m.spend_usd >= budget {
            m.status = "blocked".into();
            m.blocked_on = Some(format!("budget ceiling reached (${:.2} / ${:.2})", m.spend_usd, budget));
        }
    }
    if let Some(max_s) = m.max_sources {
        if m.sources_count >= max_s {
            m.status = "blocked".into();
            m.blocked_on = Some(format!("max_sources reached ({}/{})", m.sources_count, max_s));
        }
    }
    if let Some(max_n) = m.max_notes {
        if m.notes_count >= max_n {
            m.status = "blocked".into();
            m.blocked_on = Some(format!("max_notes reached ({}/{})", m.notes_count, max_n));
        }
    }

    save_manifest(vault, &m)?;
    record_event(
        vault,
        vault_tag,
        "spend",
        json!({ "usd": usd, "sources": sources, "notes": notes, "agents": agents }),
    )?;
    Ok(m)
}

pub fn reconcile_spend(vault: &Vault, vault_tag: &str) -> Result<RunManifest> {
    vault.auto_sync()?;
    let mut m = load_manifest(vault, vault_tag)?;
    let notes_count: i64 = vault.db.query_row(
        "SELECT COUNT(DISTINCT note_id) FROM tags WHERE tag = ?1",
        [vault_tag],
        |r| r.get(0),
    )?;
    let sources_count: i64 = vault.db.query_row(
        "SELECT COUNT(DISTINCT n.id) FROM notes n JOIN tags t ON n.id = t.note_id WHERE t.tag = ?1 AND n.source IS NOT NULL",
        [vault_tag],
        |r| r.get(0),
    )?;
    m.notes_count = notes_count as usize;
    m.sources_count = sources_count as usize;
    m.updated_at = Utc::now().to_rfc3339();
    save_manifest(vault, &m)?;
    Ok(m)
}

pub fn list_runs(vault: &Vault) -> Result<Vec<RunManifest>> {
    let dir = vault.runs_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let mp = entry.path().join("manifest.json");
            if mp.exists() {
                if let Ok(raw) = fs::read_to_string(&mp) {
                    if let Ok(m) = serde_json::from_str::<RunManifest>(&raw) {
                        out.push(m);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(out)
}

pub fn latest_run_tag(vault: &Vault) -> Result<Option<String>> {
    Ok(list_runs(vault)?.into_iter().next().map(|m| m.vault_tag))
}

pub fn resume_position(m: &RunManifest) -> Value {
    let mut next_step: Option<String> = None;
    let mut done = 0usize;
    let total = m.steps.len();
    for (k, v) in &m.steps {
        let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("pending");
        if st == "done" || st == "skipped" {
            done += 1;
        } else if next_step.is_none() {
            next_step = Some(k.clone());
        }
    }
    json!({
        "vault_tag": m.vault_tag,
        "status": m.status,
        "blocked_on": m.blocked_on,
        "next_step": next_step,
        "steps_done": done,
        "steps_total": total,
    })
}

pub fn verify_run(vault: &Vault, vault_tag: &str) -> Result<Value> {
    vault.auto_sync()?;
    let m = load_manifest(vault, vault_tag)?;
    let profile = resolve_profile(&m.profile, Some(&vault.config_path()))?;
    let mut issues = Vec::new();

    let incomplete: Vec<String> = m
        .steps
        .iter()
        .filter(|(_, v)| {
            let st = v.get("status").and_then(|s| s.as_str()).unwrap_or("pending");
            st != "done" && st != "skipped"
        })
        .map(|(k, _)| k.clone())
        .collect();
    if !incomplete.is_empty() {
        issues.push(format!("Incomplete steps: {}", incomplete.join(", ")));
    }

    let source_count: i64 = vault.db.query_row(
        "SELECT COUNT(DISTINCT n.id) FROM notes n JOIN tags t ON n.id = t.note_id WHERE t.tag = ?1 AND n.source IS NOT NULL",
        [vault_tag],
        |r| r.get(0),
    )?;
    if (source_count as usize) < profile.source_min {
        issues.push(format!(
            "Source count {} below profile minimum {}",
            source_count, profile.source_min
        ));
    }

    let passed = issues.is_empty();
    Ok(json!({
        "vault_tag": vault_tag,
        "profile": m.profile,
        "passed": passed,
        "source_count": source_count,
        "source_min": profile.source_min,
        "incomplete_steps": incomplete,
        "issues": issues,
    }))
}

pub fn finish_run(vault: &Vault, vault_tag: &str) -> Result<RunManifest> {
    let mut m = load_manifest(vault, vault_tag)?;
    let now = Utc::now().to_rfc3339();
    m.status = "finished".into();
    m.blocked_on = None;
    m.finished_at = Some(now.clone());
    m.updated_at = now;
    save_manifest(vault, &m)?;
    record_event(vault, vault_tag, "finish", json!({}))?;
    Ok(m)
}

pub fn set_run_status(
    vault: &Vault,
    vault_tag: &str,
    status: &str,
    blocked_on: Option<String>,
) -> Result<RunManifest> {
    let mut m = load_manifest(vault, vault_tag)?;
    m.status = status.to_string();
    m.blocked_on = blocked_on;
    m.updated_at = Utc::now().to_rfc3339();
    save_manifest(vault, &m)?;
    record_event(vault, vault_tag, "status", json!({ "status": status, "blocked_on": m.blocked_on }))?;
    Ok(m)
}

pub fn run_duration_minutes(m: &RunManifest) -> Option<f64> {
    let start = DateTime::parse_from_rfc3339(&m.created_at).ok()?;
    let end = m
        .finished_at
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .unwrap_or_else(|| Utc::now().into());
    Some((end.signed_duration_since(start).num_seconds() as f64) / 60.0)
}
