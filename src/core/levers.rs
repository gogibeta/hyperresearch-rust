use crate::core::runs::{load_manifest, run_dir, save_manifest};
use crate::core::vault::Vault;
use anyhow::{anyhow, Result};
use std::collections::BTreeMap;
use std::fs;

pub fn set_levers(vault: &Vault, vault_tag: &str, assignments: &[String]) -> Result<BTreeMap<String, String>> {
    let mut m = load_manifest(vault, vault_tag)?;
    for item in assignments {
        let (k, v) = item
            .split_once('=')
            .ok_or_else(|| anyhow!("Invalid lever assignment '{}'; expected key=value", item))?;
        m.levers.insert(k.trim().to_string(), v.trim().to_string());
    }
    save_manifest(vault, &m)?;
    Ok(m.levers)
}

pub fn render_levers(vault: &Vault, vault_tag: &str) -> Result<String> {
    let m = load_manifest(vault, vault_tag)?;
    let mut lines = vec![format!("# Run Levers — {}\n", vault_tag)];
    if m.levers.is_empty() {
        lines.push("_No custom levers configured; using profile defaults._\n".into());
    } else {
        for (k, v) in &m.levers {
            lines.push(format!("- **{}**: {}", k, v));
        }
    }
    let out = lines.join("\n") + "\n";
    let dir = run_dir(vault, vault_tag);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("levers.md"), &out)?;
    Ok(out)
}
