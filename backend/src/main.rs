//! One binary, two subcommands (REBUILD-PLAN §1):
//! - `sync`  — periodic OpenLigaDB fetch + recompute; the ONLY DB writer.
//! - `serve` — read-only JSON API over the computed tables.

mod api;
mod calc;
mod config;
mod db;
mod openligadb;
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
        Command::Sync => sync::run(&config, shutdown_signal()).await,
        Command::Serve => api::serve(&config, shutdown_signal()).await,
    }
}

/// Resolves on SIGTERM (`docker compose stop/down`) or Ctrl-C.
///
/// The binary is PID 1 in its container, and the kernel ignores signals
/// without an explicit handler for PID 1 — without this, every stop waits out
/// Docker's 10s grace period and ends in SIGKILL.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::error!("failed to listen for Ctrl-C: {e}");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(e) => {
                tracing::error!("failed to listen for SIGTERM: {e}");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("shutdown signal received");
}