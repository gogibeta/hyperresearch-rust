use crate::core::vault::Vault;
use anyhow::Result;
use std::fs;
use std::path::PathBuf;

pub fn generate_agent_docs(vault: &Vault) -> Result<Vec<PathBuf>> {
    let content = format!(
        r#"# {name} — Hyperresearch Vault

This directory is a **hyperresearch** knowledge vault (Rust edition v{ver}).

## Essential Commands
- `hpr status --json` — inspect vault health, note counts, and graph stats
- `hpr sync` — synchronize markdown files on disk with the SQLite + FTS5 index
- `hpr search "<query>" --json` — full-text and evidence-filtered search
- `hpr note new "<title>" --tags ... --body-file ...` — create a structured note
- `hpr note show <id>` — read a note by ID
- `hpr fetch <url> --tags ...` — fetch a web page or PDF into a vault note
- `hpr scholar search "<query>" --json` — search academic and specialist databases
- `hpr run init <tag>` / `hpr run status <tag>` / `hpr run verify <tag>` — manage deep-research runs
- `hpr lint --json` — audit vault integrity, broken links, and stale notes
"#,
        name = vault.config.name,
        ver = env!("CARGO_PKG_VERSION"),
    );

    let mut written = Vec::new();
    for fname in ["CLAUDE.md", "AGENTS.md"] {
        let p = vault.root.join(fname);
        fs::write(&p, &content)?;
        written.push(p);
    }
    Ok(written)
}
