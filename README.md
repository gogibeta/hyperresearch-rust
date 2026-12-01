# Hyperresearch (Rust Edition)

![Hyperresearch](assets/banner.png)

A complete, standalone Rust rewrite of [jordan-gibbs/hyperresearch](https://github.com/jordan-gibbs/hyperresearch) — a disciplined, adversarially-audited deep research knowledge base, CLI, MCP server, and agent harness with full provenance, bundled SQLite + FTS5, and zero Python runtime dependencies.

---

## Table of Contents

1. [Why Rust](#why-rust)
2. [Installation & Build](#installation--build)
3. [Architecture & Codebase Map](#architecture--codebase-map)
4. [How a Vault Works](#how-a-vault-works)
5. [CLI Reference](#cli-reference)
6. [Deep-Research Pipeline, Profiles & Agent Harness](#deep-research-pipeline-profiles--agent-harness)
7. [Search, Semantic Embeddings & Source Ranking](#search-semantic-embeddings--source-ranking)
8. [Web Fetching, Open-Access Recovery & Scholarly Discovery](#web-fetching-open-access-recovery--scholarly-discovery)
9. [MCP Server (`hpr mcp`)](#mcp-server-hpr-mcp)
10. [Local Web UI (`hpr serve`)](#local-web-ui-hpr-serve)
11. [Configuration (`config.toml`)](#configuration-configtoml)
12. [Environment Variables](#environment-variables)
13. [Development & Testing](#development--testing)
14. [License](#license)

---

## Why Rust

- **Single native binary (`hyperresearch` / `hpr`):** No virtualenvs, no `pip`, no Python version conflicts.
- **Bundled SQLite + FTS5 (`rusqlite`):** Compiles SQLite directly into the binary with WAL mode, foreign keys, and Porter + Unicode61 full-text search enabled out of the box.
- **Embedded Prompts:** All 17 agent prompts and 19 pipeline step skills are compiled into the executable via `include_str!` and rendered dynamically with MiniJinja (`<< ... >>` delimiters).
- **Fast & Safe:** Native async I/O (`tokio`), TLS via `rustls`, strict SSRF guards on all outbound fetches, and XSS-safe Markdown rendering in the local web UI.

---

## Installation & Build

### Prerequisites

- **Rust 1.80+** (`rustup` / `cargo`)
- **Optional:** `pdftotext` (`poppler-utils`) for high-fidelity PDF text extraction (falls back to built-in text extraction if absent)

### Install Globally

```bash
git clone https://github.com/gogibeta/hyperresearch-rust.git
cd hyperresearch-rust
cargo install --path .
```

This installs two identical binaries into `~/.cargo/bin/`:
- `hyperresearch`
- `hpr` (short alias)

### Build Release Binaries

```bash
cargo build --release
# Outputs:
#   target/release/hyperresearch
#   target/release/hpr
```

---

## Architecture & Codebase Map

```text
+-------------------------------------------------------------------+
|                   CLI (`hyperresearch` / `hpr`)                   |
|             src/cli/{args,mod,handlers_a,handlers_b}.rs           |
+---------+---------------+---------------+---------------+---------+
          |               |               |               |
          v               v               v               v
+-----------------+ +-----------+ +---------------+ +---------------+
|   Core Vault    | |  Search   | | Web & Scholar | |  MCP & WebUI  |
|   src/core/     | |src/search/| |src/web,scholar| |src/mcp, serve |
|                 | |           | |               | |               |
| - vault.rs      | | - FTS5    | | - SSRF guard  | | - JSON-RPC    |
| - db.rs (v13)   | | - BM25    | | - HTML -> MD  | |   stdio (12   |
| - sync.rs       | | - Filters | | - PDF extract | |   tools)      |
| - frontmatter   | | - Semantic| | - Junk gates  | | - Axum UI     |
| - profiles/runs | | - Token   | | - OA recovery | |   (7 routes)  |
| - claims/lint   | |   budget  | | - 8 scholar   | | - XSS-safe MD |
| - graph/quality | |           | |   providers   | |               |
+--------+--------+ +-----+-----+ +-------+-------+ +---------------+
         |                |               |
         v                v               v
+-------------------------------------------------------------------+
|  Markdown Files (Source of Truth)  <-->  .hyperresearch/vault.db  |
|  research/*.md, _runs/<tag>/*            SQLite WAL + FTS5 (v13)  |
+-------------------------------------------------------------------+
```

### Module Breakdown

| Path | Responsibility |
| :--- | :--- |
| `src/models.rs` | `NoteMeta`, `Note`, `NoteStatus`, `NoteType`, `Tier`, `ContentType`, `Envelope<T>`, `SearchResult`, Unicode-aware `slugify()` |
| `src/core/vault.rs` | Vault initialization (`Vault::init`), upward discovery (`Vault::discover` / `HYPERRESEARCH_VAULT`), auto-sync |
| `src/core/db.rs` | SQLite schema v13 (13 tables + `notes_fts` & `claims_fts`), WAL mode, foreign keys, automatic migrations |
| `src/core/frontmatter.rs` | YAML frontmatter parser & serializer preserving unknown user keys and original key order |
| `src/core/note.rs` | Atomic note reads/writes, metadata updates, moves, deletes, and header-less final report derivation |
| `src/core/sync.rs` | Incremental disk-to-SQLite sync via `mtime` + SHA-256, FTS5 updates, wiki-link resolution, and source tracking |
| `src/core/patterns.rs` | `[[wikilink]]` extraction (ignoring fenced code), Markdown stripping, DOI/arXiv regexes, `<untrusted-content>` fencing |
| `src/core/profiles.rs` | Built-in pipeline profiles (`light`, `full`, `premier`, `dissertation`) + `[profile.<name>]` TOML overlays |
| `src/core/render.rs` | MiniJinja renderer with `<< ... >>` variable delimiters and `dash` range filter |
| `src/core/hooks.rs` | Installs 17 embedded agent prompts, 19 step skills, and stop-gate hooks for Claude Code (`.claude/`) and Codex (`.codex/`) |
| `src/core/runs.rs` | Per-run workspaces (`_runs/<tag>/manifest.json`, `events.jsonl`), step tracking, budget/count ceilings, resume, verify, finish |
| `src/core/levers.rs` | Per-run style/domain/register levers (`levers.md`) |
| `src/core/claims.rs` | Claim ingestion (JSON/JSONL), FTS5 search, stance targets, and Markdown stance matrix |
| `src/core/citecheck.rs` | Extracts cited sentences from reports and flags missing `[[note-id]]` bindings |
| `src/core/escalation.rs` | Priority queue for paywalled/bot-blocked URLs (`queued` -> `in_progress` -> `fetched` / `needs_human` / `abandoned`) |
| `src/core/embed.rs` | OpenAI / Voyage embedding sync with deterministic `local-hash-256` offline fallback and cosine similarity |
| `src/core/graphrank.rs` | Iterative PageRank over wiki-links (`centrality_score`) |
| `src/core/independence.rs` | Domain diversity analysis (`independence = 1 / sqrt(domain_count)`) |
| `src/core/quality.rs` | Composite `quality_score` combining tier, utility, authority, centrality, and retraction floor |
| `src/core/oa.rs` | Open-Access full-text recovery via Unpaywall and Europe PMC |
| `src/core/linker.rs` | Automatic `[[id|Title]]` wiki-link discovery and insertion |
| `src/core/similarity.rs` | Word-shingle Jaccard near-duplicate note detector |
| `src/core/indexgen.rs` | Generates `_index.md` and per-tag index pages (`_tags/<tag>.md`) |
| `src/core/lint.rs` | Vault health checks (`broken-links`, `orphans`, `empty-body`, `stale-review`, `retracted-sources`) |
| `src/search/mod.rs` | FTS5 BM25 search, status boosts/penalties, evidence filters, semantic search, and `--max-tokens` budgeting |
| `src/web/mod.rs` | SSRF-guarded HTTP fetcher, HTML-to-Markdown (`scraper`), PDF extraction, junk/login-wall gates, Tavily & Exa adapters |
| `src/scholar/mod.rs` | 8 academic/specialist providers + DOI/title deduplication |
| `src/mcp/mod.rs` | Model Context Protocol JSON-RPC 2.0 server over stdio (12 tools) |
| `src/serve/mod.rs` | Axum web server (7 routes) with XSS-safe Markdown and `[[wikilink]]` rendering |
| `prompts/` | Embedded agent prompts (`prompts/agents/`) and pipeline step skills (`prompts/skills/`) |

---

## How a Vault Works

Markdown files on disk are always the **source of truth**. The SQLite database is a fast, rebuildable index that automatically syncs before queries when `auto_sync = true`.

### Directory Layout

```text
my-vault/
├── .hyperresearch/
│   ├── config.toml          # Vault & pipeline configuration
│   ├── vault.db             # SQLite + FTS5 index (schema v13)
│   ├── hooks/auto-sync.sh   # Auto-sync hook script
│   └── templates/           # Optional custom note templates (*.md)
├── .claude/                 # Installed Claude Code agents, skills & settings.json
├── .codex/                  # Installed Codex agents, skills & steps
├── research/                # Markdown notes (configurable via `research_dir`)
│   ├── _index.md            # Auto-generated master index
│   ├── _tags/               # Auto-generated tag index pages
│   └── *.md                 # Research notes, sources, interim analyses, reports
├── _runs/                   # Per-run workspaces (`manifest.json`, `events.jsonl`, `levers.md`)
├── _archive/                # Archived finished/aborted runs
├── assets/                  # Downloaded media & per-note assets
├── CLAUDE.md                # Generated agent instructions
└── AGENTS.md                # Generated agent instructions
```

### Frontmatter & Unicode Slugs

- Every note can carry YAML frontmatter (`title`, `id`, `tags`, `status`, `type`, `tier`, `content_type`, `source`, `doi`, `utility_score`, `citation_count`, `venue`, `is_retracted`, `oa_*`, `parent`, `aliases`, `summary`, `reviewed`, `expires`).
- **Key-order & extra-key preservation:** Custom user fields (e.g., `authors`, `year`, `custom_field`) and original key ordering are preserved whenever `hpr note update` rewrites a file.
- **Obsidian compatibility:** Comma-separated `tags: a, b` strings are parsed cleanly, while unquoted YAML booleans (`tags: [no, on]`) are flagged as broken frontmatter rather than silently mangled.
- **Header-less reports:** Final reports without frontmatter are still indexed cleanly, deriving `title` from the first `# H1` heading and preserving their original `created` timestamp across re-syncs.
- **Unicode-aware `slugify`:** Preserves CJK, Cyrillic, Arabic, and accented Latin characters using NFC normalization while enforcing filename byte limits.

### SQLite Schema (`v13`)

`vault.db` contains 13 relational tables (`_meta`, `notes`, `note_content`, `tags`, `aliases`, `links`, `embeddings`, `claims`, `api_cache`, `escalations`, `tag_aliases`, `sources`, `assets`) plus 2 FTS5 virtual tables (`notes_fts`, `claims_fts`) using `porter unicode61` tokenization.

---

## CLI Reference

Every command supports `--json` (`-j`), returning a uniform envelope:

```json
{
  "ok": true,
  "data": { ... },
  "error": null,
  "error_code": null,
  "count": 1,
  "vault": "/path/to/vault",
  "timestamp": "2026-12-01T12:00:00Z"
}
```

### Vault Lifecycle & Sync

```bash
hpr init [PATH] --name "My Research" --dir research
hpr setup [PATH]                                   # Init + agent docs + hooks
hpr status --json                                  # Notes, tags, links, orphans, words
hpr sync [--force] [--dry-run] --json              # Sync markdown <-> SQLite
hpr watch [--rebuild-index] [--run-lint]           # Real-time filesystem watcher
hpr repair [--stub-broken] [--rebuild-index] [--update-docs]
hpr import <SOURCE_DIR> [--prefix sub] [--dry-run]
```

### Notes & Templates

```bash
hpr note new "Title" --tags a,b --status draft --tier ground_truth --content-type paper --body "..."
hpr note new "Title" --template source --source https://example.com
hpr note show <id> [id2...] [--raw] [--meta] --json
hpr note list [--status evergreen] [--tag quantum] [--tier ground_truth] [--sort words]
hpr note update <id> --status evergreen --add-tag verified --remove-tag draft --summary "..."
hpr note mv <id> research/subdir/new-name.md
hpr note rm <id> --force
hpr template list / hpr template show <name>
```

### Search, Embeddings & Deduplication

```bash
hpr search "surface codes" --tag quantum --status evergreen --min-citations 10 --ranked --json
hpr search "error threshold" --semantic --limit 10 --max-tokens 4000 --json
hpr embed sync --json
hpr embed status --json
hpr dedup --threshold 0.6 --limit 20 --json
```

### Knowledge Graph, Links, Indexes & Linting

```bash
hpr graph backlinks <id>
hpr graph outlinks <id>
hpr graph orphans
hpr graph broken
hpr graph stub [--dry-run]
hpr graph hubs --limit 15
hpr graph rank --top 20
hpr link [--tag quantum] [--dry-run]               # Auto-insert [[wikilinks]]
hpr index build [--force] / hpr index list / hpr index show [_index]
hpr lint [--rule broken-links] --json
```

### Web Fetching, Scholarly Discovery & Source Quality

```bash
hpr fetch <url> --tags run-1 --utility-score 12 --json
hpr fetch-batch <url1> <url2> [--stdin] --tags run-1 --json
hpr research "topic query" --max-results 5 --tags run-1 --json
hpr scholar sources [--scope academic|biomedical|economics|regulatory|books|all] --json
hpr scholar search "query" --sources openalex,crossref --year-from 2022 --limit 15 --json
hpr sources list [--domain arxiv.org]
hpr sources check <url>
hpr sources score [--tag run-1] --json             # PageRank + independence + composite quality
hpr sources backfill-doi --json
hpr sources retractions --json
hpr sources independence [--tag run-1] --json
```

### Claims, Citation Checking & Escalation Queue

```bash
hpr claims ingest claims.json --vault-tag run-1
hpr claims list [--note <id>] [--vault-tag run-1]
hpr claims search "query"
hpr claims targets --vault-tag run-1 --min-sources 2
hpr claims matrix --vault-tag run-1 --out matrix.md
hpr citecheck extract research/final-report.md --sample-rate 1.0 --json
hpr escalation add <url> --reason login_wall --tag run-1 --utility 10
hpr escalation list [--status queued]
hpr escalation claim --claimed-by browser-fetcher
hpr escalation ingest <id> --title "..." --body-file page.md --tags run-1
hpr escalation human <id> / retry <id> / abandon <id>
```

### Runs, Profiles, Levers & Bulk Operations

```bash
hpr profile list / show [name] / use <name> / validate [name]
hpr vault-tag "my topic"                           # Generates canonical `run-YYYYMMDD-my-topic`
hpr run init <tag> --profile full --budget 15.0 --max-sources 120 --query-file query.md
hpr run status [tag] / list / resume [tag] / report [tag] [--all-runs]
hpr run step <tag> <step> <pending|running|done|skipped|failed> [--chapter ch1]
hpr run spend <tag> --usd 1.5 --sources 10 --notes 10 --agents 2
hpr run reconcile <tag> / verify <tag> / finish <tag> / abort <tag> / block <tag> --on "reason"
hpr run event <tag> --type custom --data '{"k":"v"}'
hpr archive-run
hpr levers set <tag> register=academic domain=physics --rerender
hpr levers render <tag>
hpr batch tag-add <tag> --status draft [--dry-run]
hpr batch tag-remove / set-status / deprecate / set-parent
hpr tag list / alias <from> <to> / suggest
hpr topic tree / list / show <topic>
hpr export json --output vault.json --pretty
hpr export vault ./exported --tag quantum [--dry-run]
hpr git log / blame <id> / changed
hpr config show / get <key> / set <key> <value> / agent-docs
hpr assets list / path <note_id>
```

---

## Deep-Research Pipeline, Profiles & Agent Harness

Running `hpr install --profile full --target all` renders all **17 specialized agent prompts** (`researcher`, `source-analyst`, `loci-analyst`, `depth-investigator`, `corpus-critic`, `dialectic-critic`, `depth-critic`, `width-critic`, `instruction-critic`, `draft-orchestrator`, `synthesizer`, `patcher`, `cite-checker`, `polish-auditor`, `readability-reformatter`, `browser-fetcher`) and **19 step skills** (`hyperresearch` entry + steps `1` through `16`, including `1.5` chapter partition and `14.5` cite-check) into `.claude/` and `.codex/`.

### Built-in Profiles

| Profile | Sources Target | Min Sources | Drafts | Chapters | Depth Budget | Est. Time |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| `light` | 15–30 | 12 | 1 | — | 12 | ~10–20 min |
| `full` *(default)* | 70–120 | 60 | 3 | — | 40 | ~35–60 min |
| `premier` | 120–200 | 100 | 3 | — | 70 | ~60–110 min |
| `dissertation` | 300–450 | 250 | 1 / ch | 4–10 | 160 | ~4–8 hours |

Custom profiles can be defined in `.hyperresearch/config.toml` under `[profile.<name>]` with `extends = "full"` to override any parameter.

### Stop-Gate Hook

`hpr install` registers `hpr run stop-gate` as a Claude Code `Stop` hook in `.claude/settings.json`. While a run has `status = "running"` and remaining pending steps, the stop gate exits non-zero to remind the agent to finish or pause cleanly.

---

## Search, Semantic Embeddings & Source Ranking

1. **Full-Text Search (FTS5 + BM25):** Weighted across title (`10.0`), tags (`5.0`), aliases (`3.0`), and body (`1.0`), then adjusted by status (`evergreen × 1.5`, `stale × 0.7`, `deprecated × 0.3`).
2. **Evidence Filters:** Filter by `--tag`, `--status`, `--type`, `--tier`, `--content-type`, `--doi`, `--venue`, `--min-citations`, `--retraction` (`only`/`exclude`), `--oa-version`, `--parent`, `--after`/`--before`, `--path-glob`, `--min-words`/`--max-words`, `--linked-from`, `--linked-to`, `--min-inbound`, `--has-backlinks`, and `--max-tokens`.
3. **Semantic Search (`--semantic`):** Uses OpenAI or Voyage embeddings when configured in `[embedding]`, or falls back to a deterministic, zero-dependency 256-dimensional local hashed embedding (`local-hash-256`) stored in the `embeddings` table.
4. **Composite Source Quality (`hpr sources score`):**
   - Computes PageRank `centrality_score` over wiki-links.
   - Computes domain diversity `independence = 1 / sqrt(count_in_domain)`.
   - Combines weighted `tier` (`0.35`), `utility_score` (`0.20`), log-scaled citation `authority_score` (`0.25`), and `centrality_score` (`0.20`), capping retracted sources at `retraction_floor` (`0.05`).

---

## Web Fetching, Open-Access Recovery & Scholarly Discovery

- **SSRF Protection (`validate_safe_url`):** Only `http` and `https` schemes are allowed. Blocks `localhost`, `.local`, `.internal`, loopback, RFC-1918 private networks, link-local / cloud metadata IPs (`169.254.169.254`), and IPv6 ULA/link-local addresses on both initial URLs and post-redirect final URLs (configurable via `fetch.allow_private_hosts`).
- **Junk & Paywall Detection (`check_junk`):** Flags login walls, bot/CAPTCHA walls, binary garbage, and short stub responses.
- **Open-Access Recovery (`src/core/oa.rs`):** When a fetched paper is shorter than `scholar.oa_min_full_text_chars` and has a DOI, Hyperresearch automatically queries **Unpaywall** and **Europe PMC** to substitute the full open-access text while preserving the original `source` URL and recording `oa_url`, `oa_source`, `oa_version`, `oa_license`, and `oa_recovery_kind`.
- **8 Scholar Providers (`hpr scholar search`):**

| Provider | Scope | API Key |
| :--- | :--- | :--- |
| `openalex` | `academic` | Optional |
| `crossref` | `academic` | None |
| `core` | `academic` | Optional (`CORE_API_KEY`) |
| `doab` | `books` | None |
| `clinicaltrials` | `biomedical` | None |
| `edgar` | `regulatory` | None |
| `fred` | `economics` | Required (`FRED_API_KEY`) |
| `repec` | `economics` | None |

---

## MCP Server (`hpr mcp`)

`hpr mcp` runs a Model Context Protocol (JSON-RPC 2.0) server over stdio.

### Claude Desktop / Claude Code Configuration

```json
{
  "mcpServers": {
    "hyperresearch": {
      "command": "hpr",
      "args": ["mcp"],
      "env": {
        "HYPERRESEARCH_VAULT": "/path/to/your/vault"
      }
    }
  }
}
```

### Exposed Tools (12)

`search_notes`, `read_note`, `read_many`, `list_notes`, `get_backlinks`, `get_hubs`, `vault_status`, `lint_vault`, `check_source`, `list_sources`, `create_note`, `update_note`.

---

## Local Web UI (`hpr serve`)

```bash
hpr serve --port 8420
# Listening on http://127.0.0.1:8420
```

| Route | Description |
| :--- | :--- |
| `GET /` | Vault dashboard listing recent notes with status and word counts |
| `GET /note/:id` | Rendered note view with clickable tags and `[[wikilink]]` resolution |
| `GET /tags` | All tags sorted by frequency |
| `GET /tag/:tag` | All notes carrying a specific tag |
| `GET /search?q=...` | Full-text search UI |
| `GET /graph` | Knowledge graph overview page |
| `GET /api/graph` | JSON `{ "nodes": [...], "edges": [...] }` graph endpoint |

All rendered HTML escapes titles/attributes and strips `<script>`, `<iframe>`, `<object>`, and `<embed>` tags.

---

## Configuration (`config.toml`)

Stored in `.hyperresearch/config.toml` and editable via `hpr config get <key>` / `hpr config set <key> <value>`:

- **Top-level:** `name`, `default_status`, `research_dir`, `auto_sync`, `web_provider`, `pipeline_profile`, `search_*`, `exclude_patterns`
- **`[fetch]`:** timeouts, `max_html_bytes`, `max_pdf_bytes`, `allow_private_hosts`
- **`[junk]`:** `min_content_chars`, `login_wall_max_chars`, `binary_garbage_ratio`, custom signals
- **`[dedup]`:** `shingle_size`, `default_threshold`
- **`[ranking]`:** `w_tier`, `w_utility`, `w_authority`, `w_centrality`, tier scores, `retraction_floor`
- **`[embedding]`:** `provider` (`none` | `openai` | `voyage`), `model`, `body_chars`
- **`[lint]`:** `stale_review_days`, extraction thresholds
- **`[scholar]`:** `oa_recovery`, `contact_email`, `oa_min_full_text_chars`

---

## Environment Variables

| Variable | Purpose |
| :--- | :--- |
| `HYPERRESEARCH_VAULT` | Override vault root directory discovery |
| `TAVILY_API_KEY` | Enables `--provider tavily` web search & extraction |
| `EXA_API_KEY` | Enables `--provider exa` web search & extraction |
| `OPENAI_API_KEY` | Enables OpenAI embeddings (`embedding.provider = "openai"`) |
| `VOYAGE_API_KEY` | Enables Voyage embeddings (`embedding.provider = "voyage"`) |
| `CORE_API_KEY` | Optional higher rate limits for CORE scholar provider |
| `FRED_API_KEY` | Enables the FRED economics scholar provider |

---

## Development & Testing

```bash
cargo check --all-targets
cargo test --all-targets
cargo build --release
```

## License

MIT — see [LICENSE](LICENSE).
