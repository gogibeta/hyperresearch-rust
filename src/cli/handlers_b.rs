use crate::cli::args::*;
use crate::cli::{emit_err, emit_ok};
use crate::core::citecheck::extract_citations;
use crate::core::claims::{claims_matrix_markdown, claims_targets, ingest_claims_from_files, list_claims, search_claims};
use crate::core::embed::{embed_status, sync_embeddings};
use crate::core::escalation::{add_escalation, claim_next, list_escalations, mark_escalation};
use crate::core::independence::analyze_independence;
use crate::core::levers::{render_levers, set_levers};
use crate::core::linker::auto_link;
use crate::core::note::{read_note, update_note_file, write_note};
use crate::core::patterns::extract_doi;
use crate::core::profiles::{list_profiles, resolve_profile};
use crate::core::quality::score_sources;
use crate::core::runs::*;
use crate::core::templates::{get_template, list_templates};
use crate::core::vault::Vault;
use crate::models::{slugify, NoteMeta, NoteStatus};
use crate::scholar::{format_provider_list, search_scholar};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub async fn dispatch(cmd: Commands) -> i32 {
    match cmd {
        Commands::Batch { cmd } => handle_batch(cmd),
        Commands::Template { cmd } => handle_template(cmd),
        Commands::Git { cmd } => handle_git(cmd),
        Commands::Tag { cmd } => handle_tag(cmd),
        Commands::Profile { cmd } => handle_profile(cmd),
        Commands::Claims { cmd } => handle_claims(cmd),
        Commands::Embed { cmd } => handle_embed(cmd).await,
        Commands::Run { cmd } => handle_run(cmd),
        Commands::Escalation { cmd } => handle_escalation(cmd),
        Commands::Citecheck { cmd } => handle_citecheck(cmd),
        Commands::Levers { cmd } => handle_levers(cmd),
        Commands::Scholar { cmd } => handle_scholar(cmd).await,
        Commands::Sources { cmd } => handle_sources(cmd),
        Commands::Assets { cmd } => handle_assets(cmd),
        Commands::Link { note_ids, auto: _, tag, dry_run, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            match auto_link(&vault, tag.as_deref(), &note_ids, dry_run) {
                Ok(s) => {
                    let _ = vault.auto_sync();
                    let human = format!("Link discovery: {} links{}", s.len(), if dry_run { " (dry-run)" } else { " applied" });
                    emit_ok(&s, Some(s.len()), Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "LINK_ERROR", json_output),
            }
        }
        _ => 1,
    }
}

pub fn handle_tag_list(min_count: usize, json_output: bool) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
    };
    let _ = vault.auto_sync();
    let mut stmt = vault.db.prepare("SELECT tag, COUNT(*) as c FROM tags GROUP BY tag HAVING c >= ?1 ORDER BY c DESC, tag ASC").unwrap();
    let rows: Vec<Value> = stmt.query_map([min_count as i64], |r| Ok(json!({ "tag": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))).unwrap().filter_map(|x| x.ok()).collect();
    let human = rows.iter().map(|r| format!("- #{} ({})", r["tag"].as_str().unwrap_or(""), r["count"])).collect::<Vec<_>>().join("\n");
    emit_ok(&rows, Some(rows.len()), Some(vault.root.display().to_string()), json_output, &human);
    0
}

fn select_batch_paths(vault: &Vault, status: Option<&str>, tag: Option<&str>, parent: Option<&str>) -> Vec<(String, String)> {
    let mut sql = String::from("SELECT id, path FROM notes WHERE 1=1");
    let mut p: Vec<String> = Vec::new();
    if let Some(s) = status { p.push(s.into()); sql.push_str(&format!(" AND status = ?{}", p.len())); }
    if let Some(t) = tag { p.push(t.to_lowercase()); sql.push_str(&format!(" AND id IN (SELECT note_id FROM tags WHERE tag = ?{})", p.len())); }
    if let Some(pa) = parent { p.push(pa.into()); sql.push_str(&format!(" AND parent = ?{}", p.len())); }
    vault.db.prepare(&sql)
        .and_then(|mut s| Ok(s.query_map(rusqlite::params_from_iter(p.iter()), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.filter_map(|x| x.ok()).collect()))
        .unwrap_or_default()
}

fn handle_batch(cmd: BatchCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let _ = vault.auto_sync();
    let vp = Some(vault.root.display().to_string());
    match cmd {
        BatchCmd::TagAdd { tag, status, filter_tag, parent, dry_run, json_output } => {
            let targets = select_batch_paths(&vault, status.as_deref(), filter_tag.as_deref(), parent.as_deref());
            let low = tag.to_lowercase();
            if !dry_run {
                for (_, rel) in &targets {
                    let _ = update_note_file(&vault.root, &vault.root.join(rel), |m, _| {
                        if !m.tags.contains(&low) { m.tags.push(low.clone()); }
                    });
                }
                let _ = vault.auto_sync();
            }
            emit_ok(json!({ "matched": targets.len(), "tag": low, "dry_run": dry_run }), Some(targets.len()), vp, json_output, &format!("Added tag #{} to {} notes", low, targets.len()));
            0
        }
        BatchCmd::TagRemove { tag, status, filter_tag, parent, dry_run, json_output } => {
            let targets = select_batch_paths(&vault, status.as_deref(), filter_tag.as_deref(), parent.as_deref());
            let low = tag.to_lowercase();
            if !dry_run {
                for (_, rel) in &targets {
                    let _ = update_note_file(&vault.root, &vault.root.join(rel), |m, _| { m.tags.retain(|t| t != &low); });
                }
                let _ = vault.auto_sync();
            }
            emit_ok(json!({ "matched": targets.len(), "tag": low, "dry_run": dry_run }), Some(targets.len()), vp, json_output, &format!("Removed tag #{} from {} notes", low, targets.len()));
            0
        }
        BatchCmd::SetStatus { new_status, status, tag, parent, dry_run, json_output } => {
            let Some(st) = NoteStatus::from_str_opt(&new_status) else {
                return emit_err(&format!("Invalid status: {}", new_status), "INVALID_STATUS", json_output);
            };
            let targets = select_batch_paths(&vault, status.as_deref(), tag.as_deref(), parent.as_deref());
            if !dry_run {
                for (_, rel) in &targets {
                    let _ = update_note_file(&vault.root, &vault.root.join(rel), |m, _| { m.status = st; });
                }
                let _ = vault.auto_sync();
            }
            emit_ok(json!({ "matched": targets.len(), "status": new_status, "dry_run": dry_run }), Some(targets.len()), vp, json_output, &format!("Set status={} on {} notes", new_status, targets.len()));
            0
        }
        BatchCmd::Deprecate { status, tag, parent, dry_run, json_output } => {
            let targets = select_batch_paths(&vault, status.as_deref(), tag.as_deref(), parent.as_deref());
            if !dry_run {
                for (_, rel) in &targets {
                    let _ = update_note_file(&vault.root, &vault.root.join(rel), |m, _| { m.deprecated = true; m.status = NoteStatus::Deprecated; });
                }
                let _ = vault.auto_sync();
            }
            emit_ok(json!({ "matched": targets.len(), "dry_run": dry_run }), Some(targets.len()), vp, json_output, &format!("Deprecated {} notes", targets.len()));
            0
        }
        BatchCmd::SetParent { new_parent, status, tag, parent, dry_run, json_output } => {
            let targets = select_batch_paths(&vault, status.as_deref(), tag.as_deref(), parent.as_deref());
            if !dry_run {
                for (_, rel) in &targets {
                    let _ = update_note_file(&vault.root, &vault.root.join(rel), |m, _| { m.parent = Some(new_parent.clone()); });
                }
                let _ = vault.auto_sync();
            }
            emit_ok(json!({ "matched": targets.len(), "parent": new_parent, "dry_run": dry_run }), Some(targets.len()), vp, json_output, &format!("Set parent={} on {} notes", new_parent, targets.len()));
            0
        }
    }
}

fn handle_template(cmd: TemplateCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    match cmd {
        TemplateCmd::List { json_output } => {
            let names = list_templates(&vault);
            emit_ok(&names, Some(names.len()), None, json_output, &names.join("\n"));
            0
        }
        TemplateCmd::Show { name } => match get_template(&vault, &name) {
            Ok(t) => { println!("{}", t); 0 }
            Err(e) => emit_err(&e.to_string(), "NOT_FOUND", false),
        },
    }
}

fn handle_git(cmd: GitCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    match cmd {
        GitCmd::Log { limit, since, json_output } => {
            let mut c = Command::new("git");
            c.current_dir(&vault.root).args(["log", &format!("-n{}", limit), "--pretty=format:%H|%ad|%an|%s", "--date=short"]);
            if let Some(s) = since { c.arg(format!("--since={}", s)); }
            let out = c.output();
            match out {
                Ok(o) if o.status.success() => {
                    let text = String::from_utf8_lossy(&o.stdout).to_string();
                    let entries: Vec<Value> = text.lines().filter_map(|l| {
                        let p: Vec<&str> = l.splitn(4, '|').collect();
                        if p.len() == 4 { Some(json!({ "hash": p[0], "date": p[1], "author": p[2], "subject": p[3] })) } else { None }
                    }).collect();
                    emit_ok(&entries, Some(entries.len()), None, json_output, &text);
                    0
                }
                _ => emit_err("git log failed (is this vault a git repo?)", "GIT_ERROR", json_output),
            }
        }
        GitCmd::Blame { note_id, json_output } => {
            let Ok(rel) = vault.db.query_row("SELECT path FROM notes WHERE id = ?1", [&note_id], |r| r.get::<_, String>(0)) else {
                return emit_err("Note not found", "NOT_FOUND", json_output);
            };
            match Command::new("git").current_dir(&vault.root).args(["blame", "--line-porcelain", &rel]).output() {
                Ok(o) if o.status.success() => {
                    let text = String::from_utf8_lossy(&o.stdout).to_string();
                    emit_ok(json!({ "note_id": note_id, "blame": text }), None, None, json_output, &text);
                    0
                }
                _ => emit_err("git blame failed", "GIT_ERROR", json_output),
            }
        }
        GitCmd::Changed { json_output } => {
            match Command::new("git").current_dir(&vault.root).args(["status", "--short"]).output() {
                Ok(o) if o.status.success() => {
                    let text = String::from_utf8_lossy(&o.stdout).to_string();
                    let lines: Vec<&str> = text.lines().collect();
                    emit_ok(&lines, Some(lines.len()), None, json_output, &text);
                    0
                }
                _ => emit_err("git status failed", "GIT_ERROR", json_output),
            }
        }
    }
}

fn handle_tag(cmd: TagCmd) -> i32 {
    match cmd {
        TagCmd::List { min_count, json_output } => handle_tag_list(min_count, json_output),
        TagCmd::Alias { from_tag, to_tag, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let _ = vault.db.execute(
                "INSERT OR REPLACE INTO tag_aliases (alias, canonical) VALUES (?1, ?2)",
                params![from_tag.to_lowercase(), to_tag.to_lowercase()],
            );
            emit_ok(json!({ "alias": from_tag, "canonical": to_tag }), None, None, json_output, &format!("Aliased #{} -> #{}", from_tag, to_tag));
            0
        }
        TagCmd::Suggest { threshold, json_output } => {
            let vault = match Vault::discover() {
                Ok(v) => v,
                Err(e) => return emit_err(&e.to_string(), "NO_VAULT", json_output),
            };
            let mut stmt = vault.db.prepare("SELECT DISTINCT tag FROM tags ORDER BY tag").unwrap();
            let tags: Vec<String> = stmt.query_map([], |r| r.get::<_, String>(0)).unwrap().filter_map(|x| x.ok()).collect();
            let mut pairs = Vec::new();
            for i in 0..tags.len() {
                for j in (i + 1)..tags.len() {
                    let a = &tags[i]; let b = &tags[j];
                    let common = a.chars().filter(|c| b.contains(*c)).count() as f64;
                    let sim = common / (a.len().max(b.len()).max(1) as f64);
                    if sim >= threshold && (a.starts_with(b) || b.starts_with(a) || a.replace('-', "") == b.replace('-', "")) {
                        pairs.push(json!({ "tag_a": a, "tag_b": b, "similarity": sim }));
                    }
                }
            }
            emit_ok(&pairs, Some(pairs.len()), None, json_output, &format!("Found {} similar tag pairs", pairs.len()));
            0
        }
    }
}

fn handle_profile(cmd: ProfileCmd) -> i32 {
    let vault_opt = Vault::discover().ok();
    let cfg_path = vault_opt.as_ref().map(|v| v.config_path());
    match cmd {
        ProfileCmd::List { json_output } => {
            let names = list_profiles(cfg_path.as_deref()).unwrap_or_default();
            let items: Vec<Value> = names.iter().filter_map(|n| resolve_profile(n, cfg_path.as_deref()).ok().map(|p| json!({
                "name": p.name, "description": p.description, "source_target": p.source_target, "time_estimate": p.time_estimate
            }))).collect();
            let human = items.iter().map(|i| format!("- {}: {} ({})", i["name"].as_str().unwrap_or(""), i["description"].as_str().unwrap_or(""), i["time_estimate"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
            emit_ok(&items, Some(items.len()), None, json_output, &human);
            0
        }
        ProfileCmd::Use { name, json_output } => {
            let Some(mut vault) = vault_opt else { return emit_err("No vault found", "NO_VAULT", json_output); };
            if let Err(e) = resolve_profile(&name, Some(&vault.config_path())) {
                return emit_err(&e.to_string(), "INVALID_PROFILE", json_output);
            }
            vault.config.pipeline_profile = name.clone();
            let p = vault.config_path();
            if let Err(e) = vault.config.save(&p) { return emit_err(&e.to_string(), "CONFIG_ERROR", json_output); }
            emit_ok(json!({ "pipeline_profile": name }), None, Some(vault.root.display().to_string()), json_output, &format!("Active profile set to '{}'", name));
            0
        }
        ProfileCmd::Show { name, json_output } => {
            let target = name.unwrap_or_else(|| vault_opt.as_ref().map(|v| v.config.pipeline_profile.clone()).unwrap_or_else(|| "full".into()));
            match resolve_profile(&target, cfg_path.as_deref()) {
                Ok(p) => {
                    let s = serde_json::to_string_pretty(&p).unwrap_or_default();
                    emit_ok(&p, None, None, json_output, &s);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "INVALID_PROFILE", json_output),
            }
        }
        ProfileCmd::Validate { name, json_output } => {
            let target = name.unwrap_or_else(|| vault_opt.as_ref().map(|v| v.config.pipeline_profile.clone()).unwrap_or_else(|| "full".into()));
            match resolve_profile(&target, cfg_path.as_deref()) {
                Ok(p) => {
                    emit_ok(json!({ "profile": p.name, "valid": true }), None, None, json_output, &format!("Profile '{}' is valid.", p.name));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "INVALID_PROFILE", json_output),
            }
        }
    }
}

fn handle_claims(cmd: ClaimsCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        ClaimsCmd::Ingest { paths, vault_tag, json_output } => match ingest_claims_from_files(&vault, &paths, vault_tag.as_deref()) {
            Ok(n) => { emit_ok(json!({ "ingested": n }), Some(n), vp, json_output, &format!("Ingested {} claims", n)); 0 }
            Err(e) => emit_err(&e.to_string(), "CLAIMS_ERROR", json_output),
        },
        ClaimsCmd::List { note, vault_tag, limit, json_output } => match list_claims(&vault, note.as_deref(), vault_tag.as_deref(), limit) {
            Ok(rows) => {
                let human = rows.iter().map(|c| format!("- [{}] {}", c.note_id, c.claim)).collect::<Vec<_>>().join("\n");
                emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
                0
            }
            Err(e) => emit_err(&e.to_string(), "CLAIMS_ERROR", json_output),
        },
        ClaimsCmd::Search { query, limit, json_output } => match search_claims(&vault, &query, limit) {
            Ok(rows) => {
                let human = rows.iter().map(|c| format!("- [{}] {}", c.note_id, c.claim)).collect::<Vec<_>>().join("\n");
                emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
                0
            }
            Err(e) => emit_err(&e.to_string(), "CLAIMS_ERROR", json_output),
        },
        ClaimsCmd::Matrix { vault_tag, out, json_output } => match claims_matrix_markdown(&vault, vault_tag.as_deref()) {
            Ok(md) => {
                if let Some(ref p) = out { let _ = fs::write(p, &md); }
                emit_ok(json!({ "markdown": md, "out": out }), None, vp, json_output, &md);
                0
            }
            Err(e) => emit_err(&e.to_string(), "CLAIMS_ERROR", json_output),
        },
        ClaimsCmd::Targets { vault_tag, min_sources, json_output } => match claims_targets(&vault, vault_tag.as_deref(), min_sources) {
            Ok(t) => { emit_ok(&t, Some(t.len()), vp, json_output, &format!("{} stance targets", t.len())); 0 }
            Err(e) => emit_err(&e.to_string(), "CLAIMS_ERROR", json_output),
        },
    }
}

async fn handle_embed(cmd: EmbedCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        EmbedCmd::Sync { json_output } => match sync_embeddings(&vault).await {
            Ok(v) => { emit_ok(v.clone(), None, vp, json_output, &format!("Embedded {} notes", v["embedded"])); 0 }
            Err(e) => emit_err(&e.to_string(), "EMBED_ERROR", json_output),
        },
        EmbedCmd::Status { json_output } => match embed_status(&vault) {
            Ok(v) => { emit_ok(v.clone(), None, vp, json_output, &format!("Embeddings: {}/{} (provider={})", v["notes_embedded"], v["notes_total"], v["provider"])); 0 }
            Err(e) => emit_err(&e.to_string(), "EMBED_ERROR", json_output),
        },
    }
}

fn handle_run(cmd: RunCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        RunCmd::Init { vault_tag, profile, budget, max_sources, max_notes, query_file, json_output } => {
            match init_run(&vault, &vault_tag, profile.as_deref(), budget, max_sources, max_notes, query_file.as_deref()) {
                Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Initialized run '{}' (profile={})", m.vault_tag, m.profile)); 0 }
                Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
            }
        }
        RunCmd::Status { vault_tag, json_output } => {
            let tag = vault_tag.or_else(|| latest_run_tag(&vault).ok().flatten());
            let Some(tag) = tag else { return emit_err("No runs found", "NOT_FOUND", json_output); };
            match load_manifest(&vault, &tag) {
                Ok(m) => {
                    let pos = resume_position(&m);
                    emit_ok(json!({ "manifest": m, "position": pos }), None, vp, json_output, &format!("Run '{}': status={}, next_step={}", m.vault_tag, m.status, pos["next_step"]));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
            }
        }
        RunCmd::List { json_output } => match list_runs(&vault) {
            Ok(runs) => {
                let human = runs.iter().map(|r| format!("- {} [{}] (profile={}, notes={}, sources={})", r.vault_tag, r.status, r.profile, r.notes_count, r.sources_count)).collect::<Vec<_>>().join("\n");
                emit_ok(&runs, Some(runs.len()), vp, json_output, &human);
                0
            }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Resume { vault_tag, json_output } => {
            let tag = vault_tag.or_else(|| latest_run_tag(&vault).ok().flatten());
            let Some(tag) = tag else { return emit_err("No runs found", "NOT_FOUND", json_output); };
            match load_manifest(&vault, &tag) {
                Ok(m) => {
                    let pos = resume_position(&m);
                    emit_ok(&pos, None, vp, json_output, &format!("Resume '{}' at step {}", tag, pos["next_step"]));
                    0
                }
                Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
            }
        }
        RunCmd::StopGate => {
            if let Ok(Some(tag)) = latest_run_tag(&vault) {
                if let Ok(m) = load_manifest(&vault, &tag) {
                    if m.status == "running" {
                        let pos = resume_position(&m);
                        if pos["next_step"].is_string() {
                            eprintln!("Active hyperresearch run '{}' still has pending step {}", tag, pos["next_step"]);
                            return 2;
                        }
                    }
                }
            }
            0
        }
        RunCmd::Abort { vault_tag, json_output } => match set_run_status(&vault, &vault_tag, "aborted", None) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Aborted run '{}'", vault_tag)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Step { vault_tag, step, status, chapter, json_output } => match set_step(&vault, &vault_tag, &step, &status, chapter.as_deref()) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Run '{}' step {} -> {}", vault_tag, step, status)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Spend { vault_tag, usd, sources, notes, agents, json_output } => match add_spend(&vault, &vault_tag, usd, sources, notes, agents) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Run '{}' spend: ${:.2}, sources={}, notes={}", vault_tag, m.spend_usd, m.sources_count, m.notes_count)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Reconcile { vault_tag, json_output } => match reconcile_spend(&vault, &vault_tag) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Reconciled '{}': sources={}, notes={}", vault_tag, m.sources_count, m.notes_count)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Event { vault_tag, event_type, data, json_output } => {
            let val: Value = data.as_deref().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| json!({}));
            match record_event(&vault, &vault_tag, &event_type, val) {
                Ok(_) => { emit_ok(json!({ "vault_tag": vault_tag, "type": event_type }), None, vp, json_output, "Recorded event"); 0 }
                Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
            }
        }
        RunCmd::Block { vault_tag, on, json_output } => match set_run_status(&vault, &vault_tag, "blocked", Some(on.clone())) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Blocked run '{}' on: {}", vault_tag, on)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Report { vault_tag, all_runs, json_output } => {
            let runs = if all_runs {
                list_runs(&vault).unwrap_or_default()
            } else {
                let tag = vault_tag.or_else(|| latest_run_tag(&vault).ok().flatten());
                tag.and_then(|t| load_manifest(&vault, &t).ok()).into_iter().collect()
            };
            let reports: Vec<Value> = runs.iter().map(|m| json!({
                "vault_tag": m.vault_tag, "profile": m.profile, "status": m.status,
                "spend_usd": m.spend_usd, "sources_count": m.sources_count, "notes_count": m.notes_count,
                "duration_minutes": run_duration_minutes(m),
            })).collect();
            emit_ok(&reports, Some(reports.len()), vp, json_output, &serde_json::to_string_pretty(&reports).unwrap_or_default());
            0
        }
        RunCmd::Verify { vault_tag, json_output } => match verify_run(&vault, &vault_tag) {
            Ok(v) => {
                let passed = v["passed"].as_bool().unwrap_or(false);
                emit_ok(&v, None, vp, json_output, &format!("Verify '{}': {}", vault_tag, if passed { "PASSED" } else { "FAILED" }));
                if passed { 0 } else { 1 }
            }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
        RunCmd::Finish { vault_tag, json_output } => match finish_run(&vault, &vault_tag) {
            Ok(m) => { emit_ok(&m, None, vp, json_output, &format!("Finished run '{}'", vault_tag)); 0 }
            Err(e) => emit_err(&e.to_string(), "RUN_ERROR", json_output),
        },
    }
}

fn handle_escalation(cmd: EscalationCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        EscalationCmd::List { status, tag, limit, json_output } => match list_escalations(&vault, status.as_deref(), tag.as_deref(), limit) {
            Ok(items) => {
                let human = items.iter().map(|i| format!("#{} [{}] {} ({})", i.id, i.status, i.url, i.reason)).collect::<Vec<_>>().join("\n");
                emit_ok(&items, Some(items.len()), vp, json_output, &human);
                0
            }
            Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
        },
        EscalationCmd::Add { url, reason, tag, utility, suggested_by, detail, json_output } => {
            match add_escalation(&vault, &url, &reason, tag.as_deref(), utility, suggested_by.as_deref(), detail.as_deref()) {
                Ok(id) => { emit_ok(json!({ "id": id, "url": url }), None, vp, json_output, &format!("Queued escalation #{}: {}", id, url)); 0 }
                Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
            }
        }
        EscalationCmd::Claim { claimed_by, tag, json_output } => match claim_next(&vault, &claimed_by, tag.as_deref()) {
            Ok(item) => { emit_ok(&item, None, vp, json_output, &format!("Claimed: {:?}", item.as_ref().map(|i| &i.url))); 0 }
            Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
        },
        EscalationCmd::Ingest { item_id, title, body_file, tags, json_output } => {
            let body = fs::read_to_string(&body_file).unwrap_or_default();
            let id = slugify(&title);
            let mut m = NoteMeta { title: title.clone(), id: id.clone(), tags, created: Utc::now(), ..Default::default() };
            let rel = PathBuf::from(&vault.config.research_dir).join(format!("{}.md", id));
            if let Err(e) = write_note(&vault.root, &rel, &mut m, &body) { return emit_err(&e.to_string(), "WRITE_ERROR", json_output); }
            let _ = mark_escalation(&vault, item_id, "fetched", Some(&id), None);
            let _ = vault.auto_sync();
            emit_ok(json!({ "item_id": item_id, "note_id": id, "path": rel }), None, vp, json_output, &format!("Ingested escalation #{} -> {}", item_id, id));
            0
        }
        EscalationCmd::Human { item_id, detail, json_output } => match mark_escalation(&vault, item_id, "needs_human", None, detail.as_deref()) {
            Ok(_) => { emit_ok(json!({ "item_id": item_id, "status": "needs_human" }), None, vp, json_output, "Marked needs_human"); 0 }
            Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
        },
        EscalationCmd::Retry { item_id, json_output } => match mark_escalation(&vault, item_id, "queued", None, None) {
            Ok(_) => { emit_ok(json!({ "item_id": item_id, "status": "queued" }), None, vp, json_output, "Re-queued"); 0 }
            Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
        },
        EscalationCmd::Abandon { item_id, detail, json_output } => match mark_escalation(&vault, item_id, "abandoned", None, detail.as_deref()) {
            Ok(_) => { emit_ok(json!({ "item_id": item_id, "status": "abandoned" }), None, vp, json_output, "Marked abandoned"); 0 }
            Err(e) => emit_err(&e.to_string(), "ESCALATION_ERROR", json_output),
        },
    }
}

fn handle_citecheck(cmd: CitecheckCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    match cmd {
        CitecheckCmd::Extract { vault_tag: _, report, sample_rate, json_output } => {
            match extract_citations(&vault, Path::new(&report), sample_rate) {
                Ok(bindings) => {
                    let missing: usize = bindings.iter().map(|b| b.missing_ids.len()).sum();
                    let human = format!("Extracted {} cited sentences ({} missing note IDs)", bindings.len(), missing);
                    emit_ok(&bindings, Some(bindings.len()), Some(vault.root.display().to_string()), json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "CITECHECK_ERROR", json_output),
            }
        }
    }
}

fn handle_levers(cmd: LeversCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        LeversCmd::Render { vault_tag, json_output } => match render_levers(&vault, &vault_tag) {
            Ok(md) => { emit_ok(json!({ "vault_tag": vault_tag, "markdown": md }), None, vp, json_output, &md); 0 }
            Err(e) => emit_err(&e.to_string(), "LEVERS_ERROR", json_output),
        },
        LeversCmd::Set { vault_tag, assignments, rerender, json_output } => match set_levers(&vault, &vault_tag, &assignments) {
            Ok(levers) => {
                if rerender { let _ = render_levers(&vault, &vault_tag); }
                emit_ok(&levers, Some(levers.len()), vp, json_output, &format!("Updated {} levers for {}", levers.len(), vault_tag));
                0
            }
            Err(e) => emit_err(&e.to_string(), "LEVERS_ERROR", json_output),
        },
    }
}

async fn handle_scholar(cmd: ScholarCmd) -> i32 {
    match cmd {
        ScholarCmd::Search { query, sources, limit, scope, year_from, json_output } => {
            let srcs = if sources.is_empty() { None } else { Some(sources.as_slice()) };
            match search_scholar(&query, srcs, scope.as_deref(), limit, year_from).await {
                Ok(res) => {
                    let human = res.iter().map(|r| format!("- [{}] {} ({:?}) {}", r.source, r.title, r.year, r.doi.as_deref().unwrap_or(""))).collect::<Vec<_>>().join("\n");
                    emit_ok(&res, Some(res.len()), None, json_output, &human);
                    0
                }
                Err(e) => emit_err(&e.to_string(), "SCHOLAR_ERROR", json_output),
            }
        }
        ScholarCmd::Sources { scope, json_output } => {
            let v = format_provider_list(scope.as_deref());
            emit_ok(&v, None, None, json_output, &serde_json::to_string_pretty(&v).unwrap_or_default());
            0
        }
    }
}

fn handle_sources(cmd: SourcesCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let _ = vault.auto_sync();
    let vp = Some(vault.root.display().to_string());
    match cmd {
        SourcesCmd::List { domain, limit, json_output } => {
            let mut sql = String::from("SELECT url, note_id, domain, status FROM sources");
            if domain.is_some() { sql.push_str(" WHERE domain = ?1"); }
            sql.push_str(&format!(" ORDER BY fetched_at DESC LIMIT {}", limit));
            let mut stmt = vault.db.prepare(&sql).unwrap();
            let mapper = |r: &rusqlite::Row| Ok(json!({ "url": r.get::<_, String>(0)?, "note_id": r.get::<_, Option<String>>(1)?, "domain": r.get::<_, Option<String>>(2)?, "status": r.get::<_, String>(3)? }));
            let rows: Vec<Value> = if let Some(d) = domain {
                stmt.query_map([d], mapper).unwrap().filter_map(|x| x.ok()).collect()
            } else {
                stmt.query_map([], mapper).unwrap().filter_map(|x| x.ok()).collect()
            };
            let human = rows.iter().map(|r| format!("- {} -> {:?}", r["url"].as_str().unwrap_or(""), r["note_id"])).collect::<Vec<_>>().join("\n");
            emit_ok(&rows, Some(rows.len()), vp, json_output, &human);
            0
        }
        SourcesCmd::Check { url, json_output } => {
            let found: Option<String> = vault.db.query_row("SELECT note_id FROM sources WHERE url = ?1", [&url], |r| r.get(0)).optional().unwrap_or(None);
            emit_ok(json!({ "url": url, "exists": found.is_some(), "note_id": found }), None, vp, json_output, if found.is_some() { "Source exists in vault" } else { "Source not found" });
            0
        }
        SourcesCmd::Score { tag, limit, json_output } => match score_sources(&vault, tag.as_deref(), limit) {
            Ok(v) => { emit_ok(&v, None, vp, json_output, &format!("Scored {} sources", v["scored"])); 0 }
            Err(e) => emit_err(&e.to_string(), "SCORE_ERROR", json_output),
        },
        SourcesCmd::BackfillDoi { tag: _, json_output } => {
            let mut stmt = vault.db.prepare("SELECT id, path FROM notes WHERE doi IS NULL").unwrap();
            let rows: Vec<(String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(|x| x.ok()).collect();
            let mut updated = 0usize;
            for (_, rel) in rows {
                let abs = vault.root.join(&rel);
                if let Ok(n) = read_note(&vault.root, &abs) {
                    let found = n.meta.source.as_deref().and_then(extract_doi).or_else(|| extract_doi(&n.body));
                    if let Some(doi) = found {
                        let _ = update_note_file(&vault.root, &abs, |m, _| { m.doi = Some(doi.clone()); });
                        updated += 1;
                    }
                }
            }
            let _ = vault.auto_sync();
            emit_ok(json!({ "backfilled": updated }), Some(updated), vp, json_output, &format!("Backfilled DOI on {} notes", updated));
            0
        }
        SourcesCmd::Retractions { tag: _, json_output } => {
            let mut stmt = vault.db.prepare("SELECT id, title, doi FROM notes WHERE is_retracted = 1").unwrap();
            let rows: Vec<Value> = stmt.query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "doi": r.get::<_, Option<String>>(2)? }))).unwrap().filter_map(|x| x.ok()).collect();
            emit_ok(&rows, Some(rows.len()), vp, json_output, &format!("{} retracted sources", rows.len()));
            0
        }
        SourcesCmd::Independence { tag, json_output } => match analyze_independence(&vault, tag.as_deref()) {
            Ok(v) => { emit_ok(&v, None, vp, json_output, &serde_json::to_string_pretty(&v).unwrap_or_default()); 0 }
            Err(e) => emit_err(&e.to_string(), "INDEPENDENCE_ERROR", json_output),
        },
    }
}

fn handle_assets(cmd: AssetsCmd) -> i32 {
    let vault = match Vault::discover() {
        Ok(v) => v,
        Err(e) => return emit_err(&e.to_string(), "NO_VAULT", false),
    };
    let vp = Some(vault.root.display().to_string());
    match cmd {
        AssetsCmd::List { note_id, asset_type, json_output } => {
            let mut sql = String::from("SELECT id, note_id, type, filename, size_bytes FROM assets WHERE 1=1");
            let mut p: Vec<String> = Vec::new();
            if let Some(n) = note_id { p.push(n); sql.push_str(&format!(" AND note_id = ?{}", p.len())); }
            if let Some(t) = asset_type { p.push(t); sql.push_str(&format!(" AND type = ?{}", p.len())); }
            let mut stmt = vault.db.prepare(&sql).unwrap();
            let rows: Vec<Value> = stmt.query_map(rusqlite::params_from_iter(p.iter()), |r| Ok(json!({
                "id": r.get::<_, i64>(0)?, "note_id": r.get::<_, String>(1)?, "type": r.get::<_, String>(2)?,
                "filename": r.get::<_, String>(3)?, "size_bytes": r.get::<_, Option<i64>>(4)?,
            }))).unwrap().filter_map(|x| x.ok()).collect();
            emit_ok(&rows, Some(rows.len()), vp, json_output, &format!("{} assets", rows.len()));
            0
        }
        AssetsCmd::Path { note_id, asset_type: _, json_output } => {
            let dir = vault.assets_dir().join(&note_id);
            emit_ok(json!({ "path": dir }), None, vp, json_output, &dir.display().to_string());
            0
        }
    }
}
