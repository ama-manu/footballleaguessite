//! One binary, two subcommands (REBUILD-PLAN §1):
//! - `sync`  — periodic OpenLigaDB fetch + recompute; the ONLY DB writer.
//! - `serve` — read-only JSON API over the computed tables.

mod api;
mod calc;
mod config;
mod db;
mod sync;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "footballleaguessite", version, about = "Football leagues site backend")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fetch OpenLigaDB, store to SQLite, recompute tables (sole writer)
    Sync,
    /// Serve the read-only JSON API
    Serve,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let config = config::Config::from_env();

    match cli.command {
        Command::Sync => sync::run(&config).await,
        Command::Serve => api::serve(&config).await,
    }
}