//! Sync worker (M3 fills in fetch + change detection + recompute).
//!
//! M1 scope: open the DB read-write, run migrations, seed the leagues, then
//! idle on the configured interval. The fetch loop itself lands in M3.

use std::time::Duration;

use crate::config::Config;
use crate::db;

pub async fn run(config: &Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pool = db::connect(&config.database_path, false).await?;
    db::run_migrations(&pool).await?;
    db::seed_leagues(&pool).await?;
    tracing::info!("sync: database ready at {}, seeded leagues", config.database_path);

    loop {
        // M3: per-league fetch (getcurrentgroup / getmatchdata), change
        // detection via sync_state.last_update, recompute dirty seasons.
        tracing::debug!("sync: idle — fetch loop lands in M3");
        tokio::time::sleep(Duration::from_secs(config.sync_interval_secs)).await;
    }
}