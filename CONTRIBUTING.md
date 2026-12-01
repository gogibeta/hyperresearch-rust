# Contributing to Hyperresearch (Rust Edition)

Thanks for contributing!

## Prerequisites

- Rust 1.80+ (`rustup` / `cargo`)
- Optional: `pdftotext` (from `poppler-utils`) for higher-fidelity PDF text extraction

## Local Development

```bash
git clone https://github.com/gogibeta/hyperresearch-rust.git
cd hyperresearch-rust

# Type-check all targets
cargo check --all-targets

# Run all unit and integration tests
cargo test --all-targets

# Build optimized release binaries (hyperresearch & hpr)
cargo build --release
```

## Code Guidelines

- Keep all external HTTP requests routed through `src/web/mod.rs` SSRF validation (`validate_safe_url`).
- Preserve unknown YAML frontmatter keys and original key ordering when modifying notes (`src/core/frontmatter.rs`).
- Keep CLI commands consistent with the standard JSON envelope (`src/models.rs` `Envelope<T>`) when `--json` is passed.
- Add integration tests in `tests/integration.rs` for new core features or bug fixes.
