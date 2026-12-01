# Hyperresearch (Rust Edition)

![Hyperresearch](assets/banner.png)

A complete Rust rewrite of [jordan-gibbs/hyperresearch](https://github.com/jordan-gibbs/hyperresearch) — a disciplined, adversarially-audited deep research knowledge base and agent harness with full provenance, bundled SQLite + FTS5, MCP server, local web UI, scholarly discovery, and zero Python runtime dependencies.

## Install & Build

Requires Rust 1.80+ (`rustup` / `cargo`).

```bash
git clone https://github.com/gogibeta/hyperresearch-rust.git
cd hyperresearch-rust
cargo install --path .
```

This installs both `hyperresearch` and its short alias `hpr`.

To build release binaries directly:

```bash
cargo build --release
# Binaries: target/release/hyperresearch and target/release/hpr
```

## Quick Start

```bash
# Initialize a new vault
hpr init my-vault --name "My Research"
cd my-vault

# Install Claude Code / Codex agents, hooks, and step skills
hpr install --profile full --target all

# Create, sync, and search notes
hpr note new "Quantum Error Correction" --tags quantum,research --body "Surface codes..."
hpr search "surface codes" --json
hpr status --json

# Academic & web discovery
hpr scholar search "surface code threshold" --sources openalex --json
hpr fetch https://example.com/article --tags web --json

# Knowledge graph, claims, runs, and quality scoring
hpr graph rank --json
hpr sources score --json
hpr run init run-2026-demo --profile light
hpr lint --json

# Local web UI & MCP stdio server
hpr serve --port 8420
hpr mcp
```

## Feature Parity

- **Vault & SQLite + FTS5 (`schema v13`):** Bundled SQLite with WAL mode, foreign keys, `notes_fts`, `claims_fts`, key-order-preserving YAML frontmatter, and Unicode-aware slugification.
- **Full CLI (`hyperresearch` / `hpr`):** `init`, `status`, `sync`, `install`, `setup`, `search`, `fetch`, `fetch-batch`, `research`, `note`, `graph`, `index`, `lint`, `export`, `config`, `topic`, `batch`, `template`, `git`, `tag`, `tags`, `profile`, `claims`, `embed`, `run`, `escalation`, `citecheck`, `levers`, `scholar`, `sources`, `assets`, `link`, `dedup`, `archive-run`, `vault-tag`, `import`, `repair`, `watch`, `serve`, `mcp`.
- **Embedded Agent & Step Prompts:** All 17 agent prompts and 19 pipeline step skills compiled into the binary and rendered via MiniJinja (`<< ... >>` syntax + `dash` filter) across `light`, `full`, `premier`, and `dissertation` profiles.
- **Scholar Providers:** OpenAlex, Crossref, CORE, DOAB, ClinicalTrials.gov, SEC EDGAR, FRED, and RePEc with DOI/title deduplication and Open-Access recovery (Unpaywall & Europe PMC).
- **Safe Web Fetcher:** SSRF-guarded HTTP client, HTML-to-Markdown conversion, PDF text extraction, junk/login-wall detection, plus Tavily & Exa provider support.
- **MCP Server (`hpr mcp`):** JSON-RPC 2.0 over stdio exposing all 12 vault tools.
- **Web UI (`hpr serve`):** Axum server with XSS-safe Markdown + `[[wikilink]]` rendering and `/api/graph`.

## Testing

```bash
cargo test --all-targets
```

## License

MIT — see [LICENSE](LICENSE).
