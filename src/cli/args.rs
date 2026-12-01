use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "hyperresearch",
    version = env!("CARGO_PKG_VERSION"),
    about = "Agent-driven research knowledge base (Rust edition).",
    arg_required_else_help = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Initialize a new hyperresearch vault
    Init {
        #[arg(default_value = ".")]
        path: String,
        #[arg(short = 'n', long, default_value = "Research Base")]
        name: String,
        #[arg(short = 'd', long = "dir", default_value = "research")]
        research_dir: String,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Show vault health and statistics
    Status {
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Sync database with markdown files on disk
    Sync {
        #[arg(short = 'f', long)]
        force: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Install Claude Code / Codex hooks, agents, and skills
    Install {
        #[arg(default_value = ".")]
        path: String,
        #[arg(short = 'n', long, default_value = "Research Base")]
        name: String,
        #[arg(long = "global")]
        global_install: bool,
        #[arg(long)]
        steps_only: bool,
        #[arg(long)]
        create: bool,
        #[arg(long, default_value = "full")]
        profile: String,
        #[arg(long, default_value = "all")]
        target: String,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Guided vault setup and environment check
    Setup {
        #[arg(default_value = ".")]
        path: String,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Full-text and evidence-filtered search
    Search {
        query: Option<String>,
        #[arg(short = 't', long)]
        tag: Vec<String>,
        #[arg(short = 's', long)]
        status: Option<String>,
        #[arg(long = "type")]
        note_type: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        doi: Option<String>,
        #[arg(long)]
        venue: Option<String>,
        #[arg(long)]
        min_citations: Option<i64>,
        #[arg(long)]
        retraction: Option<String>,
        #[arg(long)]
        oa_version: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        before: Option<String>,
        #[arg(long)]
        path_glob: Option<String>,
        #[arg(long)]
        min_words: Option<i64>,
        #[arg(long)]
        max_words: Option<i64>,
        #[arg(long)]
        linked_from: Option<String>,
        #[arg(long)]
        linked_to: Option<String>,
        #[arg(long)]
        min_inbound: Option<i64>,
        #[arg(long)]
        has_backlinks: bool,
        #[arg(long)]
        include_body: bool,
        #[arg(long)]
        ranked: bool,
        #[arg(long)]
        semantic: bool,
        #[arg(short = 'l', long, default_value_t = 20)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long)]
        max_tokens: Option<usize>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Fetch a web URL or PDF into a vault note
    Fetch {
        url: String,
        #[arg(short = 't', long)]
        tags: Vec<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long = "provider")]
        provider_name: Option<String>,
        #[arg(long)]
        utility_score: Option<f64>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Fetch multiple URLs in batch
    FetchBatch {
        urls: Vec<String>,
        #[arg(long)]
        stdin: bool,
        #[arg(short = 't', long)]
        tags: Vec<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long = "provider")]
        provider_name: Option<String>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Search web for a topic and fetch top results into vault
    Research {
        topic: String,
        #[arg(short = 'n', long, default_value_t = 5)]
        max_results: usize,
        #[arg(short = 't', long)]
        tags: Vec<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long = "provider")]
        provider_name: Option<String>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// List tags (shortcut for `tag list`)
    Tags {
        #[arg(long, default_value_t = 1)]
        min_count: usize,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Show note(s) (hidden shortcut for `note show`)
    #[command(hide = true)]
    Show {
        note_ids: Vec<String>,
        #[arg(long)]
        raw: bool,
        #[arg(long)]
        meta: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Find near-duplicate notes in the vault
    Dedup {
        #[arg(short = 't', long)]
        threshold: Option<f64>,
        #[arg(short = 'l', long, default_value_t = 20)]
        limit: usize,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Archive completed run artifacts
    ArchiveRun {
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Generate a canonical run vault-tag slug
    VaultTag {
        slug: String,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Import markdown files from another directory or Obsidian vault
    Import {
        source: String,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Repair vault issues (rebuild indexes, docs, stub broken links)
    Repair {
        #[arg(long)]
        stub_broken: bool,
        #[arg(long)]
        rebuild_index: bool,
        #[arg(long)]
        update_docs: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Watch vault for filesystem changes and auto-sync
    Watch {
        #[arg(long)]
        rebuild_index: bool,
        #[arg(long)]
        run_lint: bool,
    },
    /// Start local HTTP web UI server
    Serve {
        #[arg(short = 'p', long, default_value_t = 8420)]
        port: u16,
    },
    /// Start Model Context Protocol (MCP) server over stdio
    Mcp,
    /// Note CRUD operations
    Note { #[command(subcommand)] cmd: NoteCmd },
    /// Knowledge graph and link analysis
    Graph { #[command(subcommand)] cmd: GraphCmd },
    /// Auto-generated index pages
    Index { #[command(subcommand)] cmd: IndexCmd },
    /// Health-check the vault
    Lint {
        #[arg(long)]
        rule: Option<String>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    /// Export notes
    Export { #[command(subcommand)] cmd: ExportCmd },
    /// Configuration
    Config { #[command(subcommand)] cmd: ConfigCmd },
    /// Topic hierarchy
    Topic { #[command(subcommand)] cmd: TopicCmd },
    /// Bulk operations
    Batch { #[command(subcommand)] cmd: BatchCmd },
    /// Note templates
    Template { #[command(subcommand)] cmd: TemplateCmd },
    /// Git integration
    Git { #[command(subcommand)] cmd: GitCmd },
    /// Tag management
    Tag { #[command(subcommand)] cmd: TagCmd },
    /// Pipeline profiles
    Profile { #[command(subcommand)] cmd: ProfileCmd },
    /// Fetcher-extracted claims
    Claims { #[command(subcommand)] cmd: ClaimsCmd },
    /// Semantic-search embeddings
    Embed { #[command(subcommand)] cmd: EmbedCmd },
    /// Per-run workspaces and manifest
    Run { #[command(subcommand)] cmd: RunCmd },
    /// Browser-lane escalation queue
    Escalation { #[command(subcommand)] cmd: EscalationCmd },
    /// Citation-sentence binding verification
    Citecheck { #[command(subcommand)] cmd: CitecheckCmd },
    /// Run levers
    Levers { #[command(subcommand)] cmd: LeversCmd },
    /// Academic and specialist source discovery
    Scholar { #[command(subcommand)] cmd: ScholarCmd },
    /// Fetched web sources
    Sources { #[command(subcommand)] cmd: SourcesCmd },
    /// Downloaded images, screenshots, and media
    Assets { #[command(subcommand)] cmd: AssetsCmd },
    /// Auto-discover and insert wiki-links
    Link {
        note_ids: Vec<String>,
        #[arg(long)]
        auto: bool,
        #[arg(short = 't', long)]
        tag: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum NoteCmd {
    New {
        title: String,
        #[arg(short = 'b', long = "body")]
        body_text: Option<String>,
        #[arg(long)]
        body_file: Option<String>,
        #[arg(long)]
        body_stdin: bool,
        #[arg(short = 't', long)]
        tags: Vec<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long = "type", default_value = "note")]
        note_type: String,
        #[arg(short = 's', long, default_value = "draft")]
        status: String,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long)]
        source: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long)]
        template: Option<String>,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    Show {
        note_ids: Vec<String>,
        #[arg(long)]
        raw: bool,
        #[arg(long)]
        meta: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    List {
        #[arg(short = 's', long)]
        status: Option<String>,
        #[arg(long = "type")]
        note_type: Option<String>,
        #[arg(short = 't', long)]
        tag: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        tier: Option<String>,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long, default_value = "updated")]
        sort: String,
        #[arg(short = 'l', long, default_value_t = 50)]
        limit: usize,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    Update {
        note_id: String,
        #[arg(long = "status")]
        set_status: Option<String>,
        #[arg(long)]
        add_tag: Vec<String>,
        #[arg(long)]
        remove_tag: Vec<String>,
        #[arg(long = "summary")]
        set_summary: Option<String>,
        #[arg(long = "parent")]
        set_parent: Option<String>,
        #[arg(long = "source")]
        set_source: Option<String>,
        #[arg(long = "tier")]
        set_tier: Option<String>,
        #[arg(long = "content-type")]
        set_content_type: Option<String>,
        #[arg(long)]
        deprecate: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    Mv {
        note_id: String,
        new_path: String,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    Rm {
        note_id: String,
        #[arg(short = 'f', long)]
        force: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum GraphCmd {
    Backlinks { note_id: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Outlinks { note_id: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Orphans { #[arg(short = 'j', long = "json")] json_output: bool },
    Broken { #[arg(short = 'j', long = "json")] json_output: bool },
    Stub { #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    Hubs { #[arg(short = 'l', long, default_value_t = 15)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Rank { #[arg(long, default_value_t = 20)] top: usize, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum IndexCmd {
    Build { #[arg(short = 'f', long)] force: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    List { #[arg(short = 'j', long = "json")] json_output: bool },
    Show { #[arg(default_value = "_index")] name: String, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum ExportCmd {
    Json {
        #[arg(short = 'o', long = "output")]
        output_path: Option<String>,
        #[arg(long)]
        pretty: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
    Vault {
        output_path: String,
        #[arg(short = 't', long)]
        tag: Option<String>,
        #[arg(short = 's', long)]
        status: Option<String>,
        #[arg(long)]
        parent: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    Show { #[arg(short = 'j', long = "json")] json_output: bool },
    Get { key: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Set { key: String, value: String, #[arg(short = 'j', long = "json")] json_output: bool },
    AgentDocs { #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum TopicCmd {
    Tree { #[arg(long, default_value_t = 4)] depth: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    List { #[arg(short = 'j', long = "json")] json_output: bool },
    Show { topic: String, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum BatchCmd {
    TagAdd { tag: String, #[arg(long)] status: Option<String>, #[arg(long)] filter_tag: Option<String>, #[arg(long)] parent: Option<String>, #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    TagRemove { tag: String, #[arg(long)] status: Option<String>, #[arg(long)] filter_tag: Option<String>, #[arg(long)] parent: Option<String>, #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    SetStatus { new_status: String, #[arg(long)] status: Option<String>, #[arg(long)] tag: Option<String>, #[arg(long)] parent: Option<String>, #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    Deprecate { #[arg(long)] status: Option<String>, #[arg(long)] tag: Option<String>, #[arg(long)] parent: Option<String>, #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    SetParent { new_parent: String, #[arg(long)] status: Option<String>, #[arg(long)] tag: Option<String>, #[arg(long)] parent: Option<String>, #[arg(long)] dry_run: bool, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum TemplateCmd {
    List { #[arg(short = 'j', long = "json")] json_output: bool },
    Show { name: String },
}

#[derive(Subcommand, Debug)]
pub enum GitCmd {
    Log { #[arg(short = 'l', long, default_value_t = 20)] limit: usize, #[arg(long)] since: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Blame { note_id: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Changed { #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum TagCmd {
    List { #[arg(long, default_value_t = 1)] min_count: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Alias { from_tag: String, to_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Suggest { #[arg(long, default_value_t = 0.7)] threshold: f64, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum ProfileCmd {
    List { #[arg(short = 'j', long = "json")] json_output: bool },
    Use { name: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Show { name: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Validate { name: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum ClaimsCmd {
    Ingest { paths: Vec<String>, #[arg(long)] vault_tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    List { #[arg(long)] note: Option<String>, #[arg(long)] vault_tag: Option<String>, #[arg(short = 'l', long, default_value_t = 50)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Search { query: String, #[arg(short = 'l', long, default_value_t = 20)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Matrix { #[arg(long)] vault_tag: Option<String>, #[arg(short = 'o', long)] out: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Targets { #[arg(long)] vault_tag: Option<String>, #[arg(long, default_value_t = 2)] min_sources: usize, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum EmbedCmd {
    Sync { #[arg(short = 'j', long = "json")] json_output: bool },
    Status { #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum RunCmd {
    Init { vault_tag: String, #[arg(long)] profile: Option<String>, #[arg(long)] budget: Option<f64>, #[arg(long)] max_sources: Option<usize>, #[arg(long)] max_notes: Option<usize>, #[arg(long)] query_file: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Status { vault_tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    List { #[arg(short = 'j', long = "json")] json_output: bool },
    Resume { vault_tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    #[command(hide = true)]
    StopGate,
    Abort { vault_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Step { vault_tag: String, step: String, status: String, #[arg(long)] chapter: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Spend { vault_tag: String, #[arg(long, default_value_t = 0.0)] usd: f64, #[arg(long, default_value_t = 0)] sources: usize, #[arg(long, default_value_t = 0)] notes: usize, #[arg(long, default_value_t = 0)] agents: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Reconcile { vault_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Event { vault_tag: String, #[arg(long = "type")] event_type: String, #[arg(long)] data: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Block { vault_tag: String, #[arg(long)] on: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Report { vault_tag: Option<String>, #[arg(long)] all_runs: bool, #[arg(short = 'j', long = "json")] json_output: bool },
    Verify { vault_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Finish { vault_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum EscalationCmd {
    List { #[arg(long)] status: Option<String>, #[arg(long)] tag: Option<String>, #[arg(short = 'l', long, default_value_t = 50)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Add { url: String, #[arg(long, default_value = "fetch_failed")] reason: String, #[arg(long)] tag: Option<String>, #[arg(long)] utility: Option<f64>, #[arg(long)] suggested_by: Option<String>, #[arg(long)] detail: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Claim { #[arg(long, default_value = "browser-fetcher")] claimed_by: String, #[arg(long)] tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Ingest { item_id: i64, #[arg(long)] title: String, #[arg(long)] body_file: String, #[arg(short = 't', long)] tags: Vec<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Human { item_id: i64, #[arg(long)] detail: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Retry { item_id: i64, #[arg(short = 'j', long = "json")] json_output: bool },
    Abandon { item_id: i64, #[arg(long)] detail: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum CitecheckCmd {
    Extract {
        #[arg(long)]
        vault_tag: Option<String>,
        report: String,
        #[arg(long, default_value_t = 1.0)]
        sample_rate: f64,
        #[arg(short = 'j', long = "json")]
        json_output: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum LeversCmd {
    Render { vault_tag: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Set { vault_tag: String, assignments: Vec<String>, #[arg(long)] rerender: bool, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum ScholarCmd {
    Search { query: String, #[arg(short = 's', long)] sources: Vec<String>, #[arg(short = 'l', long, default_value_t = 10)] limit: usize, #[arg(long)] scope: Option<String>, #[arg(long)] year_from: Option<i64>, #[arg(short = 'j', long = "json")] json_output: bool },
    Sources { #[arg(long)] scope: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum SourcesCmd {
    List { #[arg(long)] domain: Option<String>, #[arg(short = 'l', long, default_value_t = 50)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    Check { url: String, #[arg(short = 'j', long = "json")] json_output: bool },
    Score { #[arg(short = 't', long)] tag: Option<String>, #[arg(short = 'l', long, default_value_t = 30)] limit: usize, #[arg(short = 'j', long = "json")] json_output: bool },
    BackfillDoi { #[arg(short = 't', long)] tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Retractions { #[arg(short = 't', long)] tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Independence { #[arg(short = 't', long)] tag: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
}

#[derive(Subcommand, Debug)]
pub enum AssetsCmd {
    List { #[arg(long)] note_id: Option<String>, #[arg(long = "type")] asset_type: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
    Path { note_id: String, #[arg(long = "type")] asset_type: Option<String>, #[arg(short = 'j', long = "json")] json_output: bool },
}
