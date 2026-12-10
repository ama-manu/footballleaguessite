//! SQLite connection setup, migrations and league seeding.
//!
//! Shared connection setup, migrations and league seeding:
//! - WAL mode + 5s busy_timeout, always (REBUILD-PLAN §3).
//! - `serve` additionally sets `PRAGMA query_only = ON` so the API can never
//!   write; only `sync` writes (one-writer rule, SETUP-PREREQUISITES §6).
//! - Migrations and seeding run ONLY in `sync` (the sole writer), at startup.

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{query, Executor, SqlitePool};
use std::str::FromStr;
use std::time::Duration;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

pub async fn connect(database_path: &str, read_only: bool) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{database_path}"))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));

    let pool = if read_only {
        SqlitePoolOptions::new()
            .max_connections(4)
            .after_connect(|conn, _meta| {
                Box::pin(async move {
                    conn.execute("PRAGMA query_only = ON").await?;
                    Ok(())
                })
            })
            .connect_with(opts)
            .await?
    } else {
        SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(opts)
            .await?
    };

    Ok(pool)
}

pub async fn run_migrations(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// One league row as seeded from plan/API-CONNECTION-AND-LEAGUE-DATA.MD §1
/// (exact values from the old `src/lib/leagues.tsx`).
struct LeagueSeed {
    country_code: &'static str,
    country_name: &'static str,
    shortcut: &'static str,
    db_url: &'static str,
    size: i64,
    start_year: i64,
    ucl: i64,
    uel: i64,
    uecl: i64,
    up: i64,
    relup: i64,
    reldown: i64,
    down: i64,
    logo_url: &'static str,
    wordmark_url: &'static str,
}

const LEAGUE_SEEDS: &[LeagueSeed] = &[
    LeagueSeed {
        country_code: "de",
        country_name: "Deutschland",
        shortcut: "bl1",
        db_url: "https://api.openligadb.de/",
        size: 18,
        start_year: 2003,
        ucl: 4,
        uel: 1,
        uecl: 1,
        up: 0,
        relup: 0,
        reldown: 1,
        down: 2,
        logo_url: "https://www.bundesliga.com/assets/logo/bundesliga_pos.svg",
        wordmark_url: "https://upload.wikimedia.org/wikipedia/commons/1/15/Bundesliga_logo.svg",
    },
    LeagueSeed {
        country_code: "de",
        country_name: "Deutschland",
        shortcut: "bl2",
        db_url: "https://api.openligadb.de/",
        size: 18,
        start_year: 2006,
        ucl: 0,
        uel: 0,
        uecl: 0,
        up: 2,
        relup: 1,
        reldown: 1,
        down: 2,
        logo_url: "https://www.bundesliga.com/assets/logo/2bundesliga_pos.svg",
        wordmark_url: "https://www.bundesliga.com/assets/logo/2._Bundesliga_Wordmark.svg",
    },
    LeagueSeed {
        country_code: "de",
        country_name: "Deutschland",
        shortcut: "bl3",
        db_url: "https://api.openligadb.de/",
        size: 20,
        start_year: 2008,
        ucl: 0,
        uel: 0,
        uecl: 0,
        up: 2,
        relup: 1,
        reldown: 0,
        down: 4,
        logo_url: "https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg",
        wordmark_url: "https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg",
    },
];

/// Insert the three German leagues. Idempotent (`ON CONFLICT DO NOTHING`);
/// called on sync startup (SETUP-PREREQUISITES §3.3).
pub async fn seed_leagues(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for l in LEAGUE_SEEDS {
        query(
            "INSERT INTO leagues
               (country_code, country_name, shortcut, db_url, size, start_year,
                ucl, uel, uecl, up, relup, reldown, down, logo_url, wordmark_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         ON CONFLICT(country_code, shortcut) DO NOTHING",
        )
        .bind(l.country_code)
        .bind(l.country_name)
        .bind(l.shortcut)
        .bind(l.db_url)
        .bind(l.size)
        .bind(l.start_year)
        .bind(l.ucl)
        .bind(l.uel)
        .bind(l.uecl)
        .bind(l.up)
        .bind(l.relup)
        .bind(l.reldown)
        .bind(l.down)
        .bind(l.logo_url)
        .bind(l.wordmark_url)
        .execute(pool)
        .await?;
    }
    Ok(())
}