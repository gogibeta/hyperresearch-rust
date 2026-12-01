pub mod args;
pub mod handlers_a;
pub mod handlers_b;

use crate::models::Envelope;
use args::{Cli, Commands};
use clap::Parser;
use serde::Serialize;

pub fn emit_ok<T: Serialize>(data: T, count: Option<usize>, vault: Option<String>, json_mode: bool, human: &str) {
    if json_mode {
        let env = Envelope::success(data, count, vault);
        println!("{}", serde_json::to_string_pretty(&env).unwrap_or_else(|_| "{}".into()));
    } else if !human.is_empty() {
        println!("{}", human);
    }
}

pub fn emit_err(msg: &str, code: &str, json_mode: bool) -> i32 {
    if json_mode {
        let env = Envelope::err(msg, code, None);
        println!("{}", serde_json::to_string_pretty(&env).unwrap_or_else(|_| "{}".into()));
    } else {
        eprintln!("Error: {}", msg);
    }
    1
}

pub async fn run() -> i32 {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init { .. }
        | Commands::Status { .. }
        | Commands::Sync { .. }
        | Commands::Install { .. }
        | Commands::Setup { .. }
        | Commands::Search { .. }
        | Commands::Fetch { .. }
        | Commands::FetchBatch { .. }
        | Commands::Research { .. }
        | Commands::Tags { .. }
        | Commands::Show { .. }
        | Commands::Dedup { .. }
        | Commands::ArchiveRun { .. }
        | Commands::VaultTag { .. }
        | Commands::Import { .. }
        | Commands::Repair { .. }
        | Commands::Watch { .. }
        | Commands::Serve { .. }
        | Commands::Mcp
        | Commands::Note { .. }
        | Commands::Graph { .. }
        | Commands::Index { .. }
        | Commands::Lint { .. }
        | Commands::Export { .. }
        | Commands::Config { .. }
        | Commands::Topic { .. } => handlers_a::dispatch(cli.command).await,
        other => handlers_b::dispatch(other).await,
    }
}
