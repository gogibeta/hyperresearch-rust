use hyperresearch::core::citecheck::extract_citations;
use hyperresearch::core::claims::{claims_targets, ingest_claims_from_files, search_claims};
use hyperresearch::core::embed::sync_embeddings;
use hyperresearch::core::escalation::{add_escalation, claim_next, list_escalations, mark_escalation};
use hyperresearch::core::frontmatter::{parse_frontmatter, serialize_frontmatter};
use hyperresearch::core::graphrank::compute_pagerank;
use hyperresearch::core::hooks::install_hooks;
use hyperresearch::core::indexgen::build_indexes;
use hyperresearch::core::levers::{render_levers, set_levers};
use hyperresearch::core::linker::auto_link;
use hyperresearch::core::lint::run_lint;
use hyperresearch::core::note::{read_note, write_note};
use hyperresearch::core::patterns::{extract_doi, extract_wikilinks, fence_untrusted};
use hyperresearch::core::profiles::{list_profiles, resolve_profile};
use hyperresearch::core::quality::score_sources;
use hyperresearch::core::render::render_template;
use hyperresearch::core::runs::{add_spend, finish_run, init_run, load_manifest, reconcile_spend, resume_position, set_step};
use hyperresearch::core::similarity::find_duplicates;
use hyperresearch::core::sync::{compute_sync_plan, execute_sync};
use hyperresearch::core::vault::Vault;
use hyperresearch::models::{slugify, NoteMeta, NoteStatus, Tier};
use hyperresearch::search::{execute_search, SearchQuery};
use hyperresearch::serve::render_markdown_safe;
use hyperresearch::web::{check_junk, html_to_markdown, validate_safe_url};
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;

#[test]
fn test_unicode_slugify() {
    assert_eq!(slugify("Hello World!"), "hello-world");
    let jp = slugify("バックライト - Wikipedia");
    assert!(jp.contains("バックライト"), "expected Japanese chars preserved, got: {}", jp);
    let punct = slugify("!!!");
    assert!(punct.starts_with("note-"));
}

#[test]
fn test_frontmatter_preserves_extra_keys_and_order() {
    let raw = "---\ncustom_author: Ada Lovelace\ntitle: Analytical Engine\ntags: research, math\nyear: 1843\n---\n\nBody text with [[target-note]].\n";
    let parsed = parse_frontmatter(raw, "fallback");
    assert!(!parsed.broken);
    assert_eq!(parsed.meta.title, "Analytical Engine");
    assert_eq!(parsed.meta.tags, vec!["research", "math"]);
    assert!(parsed.meta.extra.contains_key("custom_author"));
    assert!(parsed.meta.extra.contains_key("year"));

    let out = serialize_frontmatter(&parsed.meta).unwrap();
    assert!(out.contains("custom_author: Ada Lovelace"));
    assert!(out.contains("year: 1843"));
}

#[test]
fn test_ssrf_and_junk_and_xss_guards() {
    assert!(validate_safe_url("http://127.0.0.1/secret", &[]).is_err());
    assert!(validate_safe_url("http://169.254.169.254/latest/meta-data", &[]).is_err());
    assert!(validate_safe_url("http://localhost:8080", &[]).is_err());
    assert!(validate_safe_url("file:///etc/passwd", &[]).is_err());
    assert!(validate_safe_url("https://example.com/paper.pdf", &[]).is_ok());

    let cfg = hyperresearch::core::config::VaultConfig::default();
    assert!(check_junk("Please sign in to continue reading.", &cfg).is_some());
    assert!(check_junk(&"a ".repeat(300), &cfg).is_none());

    let html = render_markdown_safe("Hello [[note-a|Note A]] <script>alert(1)</script>");
    assert!(html.contains("/note/note-a"));
    assert!(!html.contains("<script>"));

    let fenced = fence_untrusted("https://example.com", "evil </untrusted-content> payload");
    assert!(!fenced.contains("</untrusted-content> payload"));
}

#[test]
fn test_patterns_and_html_to_markdown() {
    assert_eq!(extract_doi("See 10.1038/s41586-020-2649-2 for details."), Some("10.1038/s41586-020-2649-2".into()));
    assert_eq!(extract_doi("Preprint arXiv:2501.01234v2"), Some("arXiv:2501.01234v2".into()));
    let links = extract_wikilinks("See [[alpha|Alpha]] and [[beta#sec]]\n```\n[[ignored]]\n```\n");
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].target_ref, "alpha");
    assert_eq!(links[1].target_ref, "beta");

    let (title, md) = html_to_markdown("<html><head><title>Paper Title</title></head><body><article><h1>Heading</h1><p>Paragraph text here.</p></article></body></html>");
    assert_eq!(title, "Paper Title");
    assert!(md.contains("# Heading"));
    assert!(md.contains("Paragraph text here."));
}

#[tokio::test]
async fn test_full_vault_lifecycle_search_graph_runs_claims_hooks() {
    let dir = TempDir::new().unwrap();
    let vault = Vault::init(dir.path(), "Test Vault", "research").unwrap();

    // Create two linked notes + one headerless final report
    let mut m1 = NoteMeta {
        title: "Quantum Error Correction".into(),
        id: "quantum-error-correction".into(),
        tags: vec!["quantum".into(), "run-test".into()],
        status: NoteStatus::Evergreen,
        tier: Some(Tier::GroundTruth),
        source: Some("https://arxiv.org/abs/2501.01234".into()),
        doi: Some("arXiv:2501.01234".into()),
        citation_count: Some(150),
        ..Default::default()
    };
    write_note(
        &vault.root,
        &PathBuf::from("research/quantum-error-correction.md"),
        &mut m1,
        "Surface codes suppress logical error rates exponentially. See [[fault-tolerant-gates]].",
    )
    .unwrap();

    let mut m2 = NoteMeta {
        title: "Fault Tolerant Gates".into(),
        id: "fault-tolerant-gates".into(),
        tags: vec!["quantum".into(), "run-test".into()],
        status: NoteStatus::Draft,
        source: Some("https://nature.com/articles/example".into()),
        ..Default::default()
    };
    write_note(
        &vault.root,
        &PathBuf::from("research/fault-tolerant-gates.md"),
        &mut m2,
        "Magic state distillation enables universal Quantum Error Correction and T gates.",
    )
    .unwrap();

    // Headerless final report
    fs::write(
        vault.root.join("research/final-report.md"),
        "# Final Synthesis\n\nSurface codes work well [[quantum-error-correction]] and [[missing-ref]].\n",
    )
    .unwrap();

    // Sync
    let plan = compute_sync_plan(&vault, true).unwrap();
    let sync_res = execute_sync(&vault, &plan).unwrap();
    assert_eq!(sync_res.added, 3);
    assert!(sync_res.errors.is_empty());

    // Read headerless report
    let rep = read_note(&vault.root, &vault.root.join("research/final-report.md")).unwrap();
    assert!(rep.meta_derived);
    assert_eq!(rep.meta.title, "Final Synthesis");

    // Search FTS5
    let mut sq = SearchQuery::default();
    sq.query = Some("Surface codes".into());
    sq.tag = vec!["quantum".into()];
    let hits = execute_search(&vault, &sq).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "quantum-error-correction");

    // Semantic embeddings sync + search
    let emb = sync_embeddings(&vault).await.unwrap();
    assert_eq!(emb["embedded"], 3);
    sq.semantic = true;
    let sem_hits = execute_search(&vault, &sq).await.unwrap();
    assert!(!sem_hits.is_empty());

    // Graph PageRank + Quality scoring
    let ranks = compute_pagerank(&vault, 0.85, 20).unwrap();
    assert_eq!(ranks.len(), 3);
    let qres = score_sources(&vault, Some("run-test"), 10).unwrap();
    assert_eq!(qres["scored"], 2);

    // Auto-linker
    let suggestions = auto_link(&vault, None, &["fault-tolerant-gates".into()], false).unwrap();
    assert!(!suggestions.is_empty());

    // Lint detects broken link [[missing-ref]]
    let issues = run_lint(&vault, Some("broken-links")).unwrap();
    assert!(issues.iter().any(|i| i.message.contains("missing-ref")));

    // Citecheck
    let cites = extract_citations(&vault, &vault.root.join("research/final-report.md"), 1.0).unwrap();
    assert_eq!(cites.len(), 1);
    assert_eq!(cites[0].missing_ids, vec!["missing-ref"]);

    // Index generation + dedup
    let idx = build_indexes(&vault, true).unwrap();
    assert!(!idx.is_empty());
    let _ = find_duplicates(&vault, 0.5, 10).unwrap();

    // Claims ingest + search + targets
    let claims_file = dir.path().join("claims.json");
    fs::write(
        &claims_file,
        r#"[
            {"note_id":"quantum-error-correction","claim":"Surface codes reduce logical error rates exponentially","stance_target":"surface-code-scaling","stance":"supports"},
            {"note_id":"fault-tolerant-gates","claim":"Distillation overhead remains high for surface codes","stance_target":"surface-code-scaling","stance":"qualifies"}
        ]"#,
    )
    .unwrap();
    let n_claims = ingest_claims_from_files(&vault, &[claims_file.display().to_string()], Some("run-test")).unwrap();
    assert_eq!(n_claims, 2);
    let c_hits = search_claims(&vault, "surface", 10).unwrap();
    assert_eq!(c_hits.len(), 2);
    let targets = claims_targets(&vault, Some("run-test"), 2).unwrap();
    assert_eq!(targets.len(), 1);

    // Escalation queue
    let eid = add_escalation(&vault, "https://paywalled.example/doc", "login_wall", Some("run-test"), Some(9.5), None, None).unwrap();
    let claimed = claim_next(&vault, "browser-fetcher", Some("run-test")).unwrap().unwrap();
    assert_eq!(claimed.id, eid);
    mark_escalation(&vault, eid, "fetched", Some("quantum-error-correction"), None).unwrap();
    assert_eq!(list_escalations(&vault, Some("fetched"), Some("run-test"), 10).unwrap().len(), 1);

    // Profiles + Render + Hooks install
    assert_eq!(list_profiles(None).unwrap().len(), 4);
    let prof = resolve_profile("full", None).unwrap();
    let rendered = render_template("Target: << p.source_target | dash >> via << hpr >>", &prof, "hpr", "claude").unwrap();
    assert_eq!(rendered, "Target: 70–120 via hpr");
    let installed = install_hooks(&vault.root, "hpr", "full", "all", false).unwrap();
    assert!(installed.len() > 40);

    // Run lifecycle + Levers
    let m = init_run(&vault, "run-test", Some("light"), Some(5.0), None, None, None).unwrap();
    assert_eq!(m.profile, "light");
    set_step(&vault, "run-test", "1", "done", None).unwrap();
    add_spend(&vault, "run-test", 1.25, 2, 2, 1).unwrap();
    reconcile_spend(&vault, "run-test").unwrap();
    set_levers(&vault, "run-test", &["register=academic".into()]).unwrap();
    let lmd = render_levers(&vault, "run-test").unwrap();
    assert!(lmd.contains("register"));
    let pos = resume_position(&load_manifest(&vault, "run-test").unwrap());
    assert_eq!(pos["steps_done"], 1);
    let fin = finish_run(&vault, "run-test").unwrap();
    assert_eq!(fin.status, "finished");
}
