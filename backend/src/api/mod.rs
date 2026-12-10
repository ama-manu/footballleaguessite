//! Read-only JSON API (M4 fills in the endpoint tree; this skeleton wires the
//! server, the read-only DB connection and /health).
//!
//! Not published to the host — only `web` reaches it over the compose network
//! (REBUILD-PLAN §6).

use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::db;

pub async fn serve(config: &Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // read_only=true -> PRAGMA query_only = ON (one-writer rule). Migrations
    // and seeding are the sync worker's job (sole writer); the API never
    // writes, so it must not attempt either.
    let pool = db::connect(&config.database_path, true).await?;

    let app = Router::new()
        .route("/health", get(health))
        .layer(TraceLayer::new_for_http())
        .with_state(pool);

    let listener = tokio::net::TcpListener::bind(&config.listen_addr).await?;
    tracing::info!("api listening on {}", config.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}