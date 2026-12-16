//! SQLite connection setup, migrations and league seeding.
//!
//! - writer (sync): create-if-missing, WAL, 5s busy_timeout.
//! - reader (serve): no create, no journal_mode, `PRAGMA query_only = ON`, so
//!   the API can never write (one-writer rule, REBUILD-PLAN §3).
//! - Migrations and seeding run ONLY in `sync` (the sole writer), at startup.

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{query, SqlitePool};
use std::str::FromStr;
use std::time::Duration;

pub static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// sync (sole writer): create-if-missing, WAL (persisted in the file),
/// busy_timeout. Foreign keys are ON (sqlx default).
pub async fn connect_writer(database_path: &str) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{database_path}"))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));
    SqlitePoolOptions::new().max_connections(4).connect_with(opts).await
}

/// api (reader): never creates the file, never sets journal_mode (that would
/// itself be a write), `PRAGMA query_only = ON`. Lazy: the pool is created
/// even if the file does not exist yet; queries fail until sync created it,
/// and the API maps that to 503 (REBUILD-PLAN §3, §6).
pub fn connect_reader(database_path: &str) -> Result<SqlitePool, sqlx::Error> {
    let opts = SqliteConnectOptions::from_str(&format!("sqlite:{database_path}"))?
        .create_if_missing(false)
        .busy_timeout(Duration::from_secs(5))
        .pragma("query_only", "ON");
    Ok(SqlitePoolOptions::new()
        .max_connections(4)
        .acquire_timeout(Duration::from_secs(5))
        .connect_lazy_with(opts))
}

pub async fn run_migrations(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    MIGRATOR.run(pool).await?;
    Ok(())
}

/// One league row as seeded from plan/API-CONNECTION-AND-LEAGUE-DATA.MD §1
/// (exact values from the old `src/lib/leagues.tsx`).
struct LeagueSeed {
    name: &'static str,
    top_league: bool,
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
        name: "1. Bundesliga",
        top_league: true,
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
        name: "2. Bundesliga",
        top_league: false,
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
        wordmark_url: "https://upload.wikimedia.org/wikipedia/commons/5/58/2._Bundesliga_Wordmark.svg",
    },
    LeagueSeed {
        name: "3. Liga",
        top_league: false,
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

/// Upsert the three German leagues. Idempotent; called on sync startup
/// (SETUP-PREREQUISITES §3.3). `DO UPDATE` (not `DO NOTHING`) so a corrected
/// seed value also fixes databases seeded by an older binary.
pub async fn seed_leagues(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for l in LEAGUE_SEEDS {
        query(
            "INSERT INTO leagues
               (country_code, country_name, shortcut, name, top_league, db_url, size,
                start_year, ucl, uel, uecl, up, relup, reldown, down, logo_url, wordmark_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
         ON CONFLICT(country_code, shortcut) DO UPDATE SET
               country_name = excluded.country_name,
               name         = excluded.name,
               top_league   = excluded.top_league,
               db_url       = excluded.db_url,
               size         = excluded.size,
               start_year   = excluded.start_year,
               ucl          = excluded.ucl,
               uel          = excluded.uel,
               uecl         = excluded.uecl,
               up           = excluded.up,
               relup        = excluded.relup,
               reldown      = excluded.reldown,
               down         = excluded.down,
               logo_url     = excluded.logo_url,
               wordmark_url = excluded.wordmark_url",
        )
        .bind(l.country_code)
        .bind(l.country_name)
        .bind(l.shortcut)
        .bind(l.name)
        .bind(l.top_league)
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

/// Temp-file databases for tests (not `:memory:` — each pooled connection
/// would get its own empty in-memory DB).
#[cfg(test)]
pub mod test_support {
    use super::*;

    pub struct TempDb {
        pub pool: SqlitePool,
        pub path: std::path::PathBuf,
    }

    impl TempDb {
        pub fn path_str(&self) -> &str {
            self.path.to_str().unwrap()
        }
    }

    impl Drop for TempDb {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
            }
        }
    }

    pub fn temp_path(tag: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "fls-test-{tag}-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    /// Migrated + seeded writer database.
    pub async fn temp_db(tag: &str) -> TempDb {
        let path = temp_path(tag);
        let pool = connect_writer(path.to_str().unwrap()).await.unwrap();
        run_migrations(&pool).await.unwrap();
        seed_leagues(&pool).await.unwrap();
        TempDb { pool, path }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::temp_db;
    use super::*;
    use sqlx::Row;

    /// Exact values from plan/API-CONNECTION-AND-LEAGUE-DATA.MD §1, written out
    /// independently of LEAGUE_SEEDS so a typo in either one fails the test.
    #[tokio::test]
    async fn seed_matches_plan_exactly() {
        let db = temp_db("seed").await;
        let pool = &db.pool;

        type Expected = (&'static str, &'static str, bool, i64, i64, [i64; 7], &'static str, &'static str);
        let expected: [Expected; 3] = [
            ("bl1", "1. Bundesliga", true, 18, 2003, [4, 1, 1, 0, 0, 1, 2],
             "https://www.bundesliga.com/assets/logo/bundesliga_pos.svg",
             "https://upload.wikimedia.org/wikipedia/commons/1/15/Bundesliga_logo.svg"),
            ("bl2", "2. Bundesliga", false, 18, 2006, [0, 0, 0, 2, 1, 1, 2],
             "https://www.bundesliga.com/assets/logo/2bundesliga_pos.svg",
             "https://upload.wikimedia.org/wikipedia/commons/5/58/2._Bundesliga_Wordmark.svg"),
            ("bl3", "3. Liga", false, 20, 2008, [0, 0, 0, 2, 1, 0, 4],
             "https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg",
             "https://upload.wikimedia.org/wikipedia/commons/e/ec/3._Liga_Wordmark.svg"),
        ];

        let rows = query("SELECT * FROM leagues ORDER BY shortcut").fetch_all(pool).await.unwrap();
        assert_eq!(rows.len(), 3);
        for (row, (sc, name, top, size, start, spots, logo, wordmark)) in rows.iter().zip(expected) {
            assert_eq!(row.get::<String, _>("country_code"), "de");
            assert_eq!(row.get::<String, _>("country_name"), "Deutschland");
            assert_eq!(row.get::<String, _>("shortcut"), sc);
            assert_eq!(row.get::<String, _>("name"), name);
            assert_eq!(row.get::<bool, _>("top_league"), top);
            assert_eq!(row.get::<String, _>("db_url"), "https://api.openligadb.de/");
            assert_eq!(row.get::<i64, _>("size"), size);
            assert_eq!(row.get::<i64, _>("start_year"), start);
            let got: Vec<i64> = ["ucl", "uel", "uecl", "up", "relup", "reldown", "down"]
                .iter()
                .map(|c| row.get::<i64, _>(*c))
                .collect();
            assert_eq!(got, spots, "{sc} spots");
            assert_eq!(row.get::<String, _>("logo_url"), logo);
            assert_eq!(row.get::<String, _>("wordmark_url"), wordmark);
        }
    }

    /// Re-seeding repairs stale values written by an older binary.
    #[tokio::test]
    async fn reseed_overwrites_stale_values() {
        let db = temp_db("reseed").await;
        let pool = &db.pool;
        query("UPDATE leagues SET wordmark_url = 'stale', name = '' WHERE shortcut = 'bl2'")
            .execute(pool)
            .await
            .unwrap();

        seed_leagues(pool).await.unwrap();

        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM leagues").fetch_one(pool).await.unwrap();
        assert_eq!(count, 3);
        let (name, wordmark): (String, String) =
            sqlx::query_as("SELECT name, wordmark_url FROM leagues WHERE shortcut = 'bl2'")
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(name, "2. Bundesliga");
        assert_eq!(wordmark, "https://upload.wikimedia.org/wikipedia/commons/5/58/2._Bundesliga_Wordmark.svg");
    }
}
