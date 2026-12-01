use crate::core::profiles::{resolve_profile, Profile};
use crate::core::render::render_template;
use anyhow::Result;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub const AGENTS: &[(&str, &str)] = &[
    ("loci-analyst.md", include_str!("../../prompts/agents/loci_analyst_agent.md")),
    ("depth-investigator.md", include_str!("../../prompts/agents/depth_investigator_agent.md")),
    ("dialectic-critic.md", include_str!("../../prompts/agents/dialectic_critic_agent.md")),
    ("depth-critic.md", include_str!("../../prompts/agents/depth_critic_agent.md")),
    ("width-critic.md", include_str!("../../prompts/agents/width_critic_agent.md")),
    ("instruction-critic.md", include_str!("../../prompts/agents/instruction_critic_agent.md")),
    ("patcher.md", include_str!("../../prompts/agents/patcher_agent.md")),
    ("polish-auditor.md", include_str!("../../prompts/agents/polish_auditor_agent.md")),
    ("draft-orchestrator.md", include_str!("../../prompts/agents/draft_orchestrator_agent.md")),
    ("synthesizer.md", include_str!("../../prompts/agents/synthesizer_agent.md")),
    ("readability-reformatter.md", include_str!("../../prompts/agents/readability_reformatter_agent.md")),
    ("source-analyst.md", include_str!("../../prompts/agents/source_analyst_agent.md")),
    ("researcher.md", include_str!("../../prompts/agents/researcher_agent.md")),
    ("corpus-critic.md", include_str!("../../prompts/agents/corpus_critic_agent.md")),
    ("browser-fetcher.md", include_str!("../../prompts/agents/browser_fetcher_agent.md")),
    ("cite-checker.md", include_str!("../../prompts/agents/cite_checker_agent.md")),
];

pub const HOOK_SCRIPT_TEMPLATE: &str =
    include_str!("../../prompts/agents/hook_script_template.sh");

pub const ENTRY_SKILL: &str = include_str!("../../prompts/skills/hyperresearch.md");

pub const STEP_SKILLS: &[(&str, &str)] = &[
    ("hyperresearch-1-decompose", include_str!("../../prompts/skills/hyperresearch-1-decompose.md")),
    ("hyperresearch-1-5-chapter-partition", include_str!("../../prompts/skills/hyperresearch-1-5-chapter-partition.md")),
    ("hyperresearch-2-width-sweep", include_str!("../../prompts/skills/hyperresearch-2-width-sweep.md")),
    ("hyperresearch-3-contradiction-graph", include_str!("../../prompts/skills/hyperresearch-3-contradiction-graph.md")),
    ("hyperresearch-4-loci-analysis", include_str!("../../prompts/skills/hyperresearch-4-loci-analysis.md")),
    ("hyperresearch-5-depth-investigation", include_str!("../../prompts/skills/hyperresearch-5-depth-investigation.md")),
    ("hyperresearch-6-cross-locus-reconcile", include_str!("../../prompts/skills/hyperresearch-6-cross-locus-reconcile.md")),
    ("hyperresearch-7-source-tensions", include_str!("../../prompts/skills/hyperresearch-7-source-tensions.md")),
    ("hyperresearch-8-corpus-critic", include_str!("../../prompts/skills/hyperresearch-8-corpus-critic.md")),
    ("hyperresearch-9-evidence-digest", include_str!("../../prompts/skills/hyperresearch-9-evidence-digest.md")),
    ("hyperresearch-10-triple-draft", include_str!("../../prompts/skills/hyperresearch-10-triple-draft.md")),
    ("hyperresearch-11-synthesize", include_str!("../../prompts/skills/hyperresearch-11-synthesize.md")),
    ("hyperresearch-12-critics", include_str!("../../prompts/skills/hyperresearch-12-critics.md")),
    ("hyperresearch-13-gap-fetch", include_str!("../../prompts/skills/hyperresearch-13-gap-fetch.md")),
    ("hyperresearch-14-patcher", include_str!("../../prompts/skills/hyperresearch-14-patcher.md")),
    ("hyperresearch-14-5-cite-check", include_str!("../../prompts/skills/hyperresearch-14-5-cite-check.md")),
    ("hyperresearch-15-polish", include_str!("../../prompts/skills/hyperresearch-15-polish.md")),
    ("hyperresearch-16-readability-audit", include_str!("../../prompts/skills/hyperresearch-16-readability-audit.md")),
];

pub fn install_hooks(
    vault_root: &Path,
    hpr_path: &str,
    profile_name: &str,
    target: &str,
    steps_only: bool,
) -> Result<Vec<String>> {
    let config_path = vault_root.join(".hyperresearch").join("config.toml");
    let profile = resolve_profile(profile_name, Some(&config_path))?;
    let mut installed = Vec::new();

    let do_claude = target == "all" || target == "claude";
    let do_codex = target == "all" || target == "codex";

    if do_claude {
        installed.extend(install_claude(vault_root, hpr_path, &profile, steps_only)?);
    }
    if do_codex {
        installed.extend(install_codex(vault_root, hpr_path, &profile, steps_only)?);
    }

    Ok(installed)
}

fn provenance_header(profile_name: &str) -> String {
    format!(
        "<!-- rendered from profile: {} (hyperresearch v{}) -->\n",
        profile_name,
        env!("CARGO_PKG_VERSION")
    )
}

fn install_claude(
    vault_root: &Path,
    hpr_path: &str,
    profile: &Profile,
    steps_only: bool,
) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let claude_dir = vault_root.join(".claude");
    let skills_dir = claude_dir.join("skills");
    fs::create_dir_all(&skills_dir)?;

    let header = provenance_header(&profile.name);

    // Entry skill
    if !steps_only {
        let entry_dir = skills_dir.join("hyperresearch");
        fs::create_dir_all(&entry_dir)?;
        let rendered = render_template(ENTRY_SKILL, profile, hpr_path, "claude")?;
        fs::write(entry_dir.join("SKILL.md"), format!("{}{}", header, rendered))?;
        out.push(".claude/skills/hyperresearch/SKILL.md".into());
    }

    // Step skills
    for (slug, body) in STEP_SKILLS {
        let d = skills_dir.join(slug);
        fs::create_dir_all(&d)?;
        let rendered = render_template(body, profile, hpr_path, "claude")?;
        fs::write(d.join("SKILL.md"), format!("{}{}", header, rendered))?;
        out.push(format!(".claude/skills/{}/SKILL.md", slug));
    }

    if !steps_only {
        // Agents
        let agents_dir = claude_dir.join("agents");
        fs::create_dir_all(&agents_dir)?;
        for (fname, body) in AGENTS {
            let rendered = render_template(body, profile, hpr_path, "claude")?;
            fs::write(agents_dir.join(fname), format!("{}{}", header, rendered))?;
            out.push(format!(".claude/agents/{}", fname));
        }

        // Hook script
        let hooks_dir = vault_root.join(".hyperresearch").join("hooks");
        fs::create_dir_all(&hooks_dir)?;
        let script = HOOK_SCRIPT_TEMPLATE.replace("{hpr_path}", hpr_path);
        let script_path = hooks_dir.join("auto-sync.sh");
        fs::write(&script_path, script)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
        }
        out.push(".hyperresearch/hooks/auto-sync.sh".into());

        // Merge .claude/settings.json
        let settings_path = claude_dir.join("settings.json");
        let mut settings: Value = if settings_path.exists() {
            serde_json::from_str(&fs::read_to_string(&settings_path)?).unwrap_or_else(|_| json!({}))
        } else {
            json!({})
        };
        if let Some(obj) = settings.as_object_mut() {
            let hooks = obj.entry("hooks").or_insert_with(|| json!({}));
            if let Some(hobj) = hooks.as_object_mut() {
                hobj.entry("Stop").or_insert_with(|| {
                    json!([{
                        "hooks": [{
                            "type": "command",
                            "command": format!("{} run stop-gate", hpr_path)
                        }]
                    }])
                });
            }
        }
        fs::write(&settings_path, serde_json::to_string_pretty(&settings)?)?;
        out.push(".claude/settings.json".into());
    }

    Ok(out)
}

fn install_codex(
    vault_root: &Path,
    hpr_path: &str,
    profile: &Profile,
    steps_only: bool,
) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let codex_dir = vault_root.join(".codex");
    let skills_dir = codex_dir.join("skills");
    fs::create_dir_all(&skills_dir)?;
    let header = provenance_header(&profile.name);

    if !steps_only {
        let entry_dir = skills_dir.join("hyperresearch");
        fs::create_dir_all(&entry_dir)?;
        let rendered = render_template(ENTRY_SKILL, profile, hpr_path, "codex")?;
        fs::write(entry_dir.join("SKILL.md"), format!("{}{}", header, rendered))?;
        out.push(".codex/skills/hyperresearch/SKILL.md".into());
    }

    let steps_dir = codex_dir.join("steps");
    fs::create_dir_all(&steps_dir)?;
    for (slug, body) in STEP_SKILLS {
        let rendered = render_template(body, profile, hpr_path, "codex")?;
        fs::write(steps_dir.join(format!("{}.md", slug)), format!("{}{}", header, rendered))?;
        out.push(format!(".codex/steps/{}.md", slug));
    }

    if !steps_only {
        let agents_dir = codex_dir.join("agents");
        fs::create_dir_all(&agents_dir)?;
        for (fname, body) in AGENTS {
            let rendered = render_template(body, profile, hpr_path, "codex")?;
            fs::write(agents_dir.join(fname), format!("{}{}", header, rendered))?;
            out.push(format!(".codex/agents/{}", fname));
        }
    }

    Ok(out)
}

pub fn install_global_hooks(
    hpr_path: &str,
    profile_name: &str,
    target: &str,
    steps_only: bool,
) -> Result<Vec<String>> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    install_hooks(&home, hpr_path, profile_name, target, steps_only)
}
