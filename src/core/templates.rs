use crate::core::vault::Vault;
use anyhow::{anyhow, Result};
use std::collections::BTreeMap;
use std::fs;

pub fn builtin_templates() -> BTreeMap<&'static str, &'static str> {
    let mut m = BTreeMap::new();
    m.insert(
        "note",
        "# {title}\n\n## Key Findings\n\n- \n\n## Evidence & Quotes\n\n## Open Questions\n",
    );
    m.insert(
        "source",
        "# {title}\n\n## Metadata\n- Source: {source}\n\n## Summary\n\n## Extracted Claims\n\n## Methodological Notes\n",
    );
    m.insert(
        "comparison",
        "# {title}\n\n## Criteria\n\n## Comparison Matrix\n\n| Dimension | Option A | Option B |\n|---|---|---|\n\n## Synthesis\n",
    );
    m.insert(
        "moc",
        "# {title}\n\n## Core Concepts\n\n## Key Sources\n\n## Tensions & Open Questions\n",
    );
    m.insert(
        "interim",
        "# {title}\n\n## Hypothesis / Locus\n\n## Supporting Evidence\n\n## Contradicting Evidence\n\n## Assessment\n",
    );
    m.insert(
        "source-analysis",
        "# {title}\n\n## Thesis & Scope\n\n## Methodology & Data\n\n## Limitations & Biases\n\n## Verbatim Anchors\n",
    );
    m
}

pub fn list_templates(vault: &Vault) -> Vec<String> {
    let mut names: Vec<String> = builtin_templates().keys().map(|s| (*s).to_string()).collect();
    let custom_dir = vault.root.join(".hyperresearch").join("templates");
    if let Ok(entries) = fs::read_dir(custom_dir) {
        for e in entries.flatten() {
            if e.path().extension().and_then(|s| s.to_str()) == Some("md") {
                if let Some(stem) = e.path().file_stem().and_then(|s| s.to_str()) {
                    if !names.contains(&stem.to_string()) {
                        names.push(stem.to_string());
                    }
                }
            }
        }
    }
    names.sort();
    names
}

pub fn get_template(vault: &Vault, name: &str) -> Result<String> {
    let custom = vault
        .root
        .join(".hyperresearch")
        .join("templates")
        .join(format!("{}.md", name));
    if custom.exists() {
        return Ok(fs::read_to_string(custom)?);
    }
    if let Some(t) = builtin_templates().get(name) {
        return Ok((*t).to_string());
    }
    Err(anyhow!("Template '{}' not found", name))
}
