//! Sync worker (REBUILD-PLAN §4): the ONLY database writer.
//!
//! Per league and run: fetch due seasons, detect changes by response hash,
//! replace a changed season's raw data and recompute it in ONE transaction,
//! re-evaluate the league-wide flags, then resolve getcurrentgroup.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use sha2::{Digest, Sha256};
use sqlx::{query, query_as, Sqlite, SqlitePool, Transaction};

use crate::calc::{self, CalcMatch, CalcResult, SeasonOut, CALC_VERSION};
use crate::config::Config;
use crate::db;
use crate::openligadb::{self, HttpSource, RawMatch, Source};

type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Complete / data_incomplete seasons are refetched at most this often.
const SETTLED_RECHECK: chrono::TimeDelta = chrono::TimeDelta::hours(24);

pub async fn run(config: &Config, shutdown: impl Future<Output = ()>) -> Result<(), BoxError> {
    let pool = db::connect_writer(&config.database_path).await?;
    db::run_migrations(&pool).await?;
    db::seed_leagues(&pool).await?;
    tracing::info!("sync: database ready at {}, seeded leagues", config.database_path);

    merge_duplicate_teams(&pool).await?;
    recompute_outdated(&pool).await?;

    let source = HttpSource::new()?;
    tokio::pin!(shutdown);
    loop {
        // Shutdown is only checked between runs, so a season transaction is
        // never interrupted by a stop request.
        let started = std::time::Instant::now();
        if let Err(e) = run_once(&pool, &source, Utc::now()).await {
            tracing::error!("sync run failed: {e}");
        }
        tracing::info!("sync run finished in {:.1}s", started.elapsed().as_secs_f64());
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(config.sync_interval_secs)) => {}
            _ = &mut shutdown => break,
        }
    }

    pool.close().await;
    tracing::info!("sync: stopped");
    Ok(())
}

#[derive(Debug, Clone)]
pub struct League {
    pub shortcut: String,
    pub db_url: String,
    pub start_year: i32,
}

pub async fn run_once(pool: &SqlitePool, source: &impl Source, now: DateTime<Utc>) -> Result<(), BoxError> {
    let leagues: Vec<(String, String, i64)> =
        query_as("SELECT shortcut, db_url, start_year FROM leagues ORDER BY country_code, shortcut")
            .fetch_all(pool)
            .await?;
    for (shortcut, db_url, start_year) in leagues {
        let league = League { shortcut, db_url, start_year: start_year as i32 };
        if let Err(e) = sync_league(pool, source, &league, now).await {
            tracing::error!("sync {}: {e}", league.shortcut);
        }
    }
    Ok(())
}

/// What happened to one season in a run (returned for logging and tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonOutcome {
    /// Settled season, checked less than SETTLED_RECHECK ago.
    NotDue,
    /// Hash and calc_version unchanged.
    Unchanged,
    /// Raw data replaced and tables recomputed.
    Replaced,
    /// `[]` for a season without stored data: the season does not exist.
    NoSuchSeason,
    /// Fetch/parse error, or `[]` for a season WITH stored data. Data kept.
    Failed,
}

struct StoredSeason {
    content_hash: String,
    calc_version: i64,
    is_complete: bool,
    data_incomplete: bool,
    checked_at: Option<DateTime<Utc>>,
}

fn ts(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub async fn sync_league(
    pool: &SqlitePool,
    source: &impl Source,
    league: &League,
    now: DateTime<Utc>,
) -> Result<Vec<(i32, SeasonOutcome)>, BoxError> {
    let (mut seasons, probe) = calc::season_plan(league.start_year, now.date_naive());
    if let Some(p) = probe {
        seasons.push(p);
    }

    let stored = load_stored(pool, &league.shortcut).await?;
    let mut outcomes = Vec::with_capacity(seasons.len());
    for season in seasons {
        let outcome = sync_season(pool, source, league, season, stored.get(&season), now).await;
        match outcome {
            Ok(o) => {
                if o == SeasonOutcome::Replaced {
                    tracing::info!("{} {season}: updated", league.shortcut);
                }
                outcomes.push((season, o));
            }
            Err(e) => {
                tracing::error!("{} {season}: {e}", league.shortcut);
                outcomes.push((season, SeasonOutcome::Failed));
            }
        }
    }

    flag_pass(pool, &league.shortcut).await?;
    update_league_state(pool, source, league, now).await?;
    Ok(outcomes)
}

async fn load_stored(pool: &SqlitePool, league: &str) -> Result<HashMap<i32, StoredSeason>, sqlx::Error> {
    let rows: Vec<(i64, String, i64, bool, bool, String)> = query_as(
        "SELECT season, content_hash, calc_version, is_complete, data_incomplete, checked_at
           FROM seasons WHERE league = $1",
    )
    .bind(league)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(season, content_hash, calc_version, is_complete, data_incomplete, checked_at)| {
            let checked_at = DateTime::parse_from_rfc3339(&checked_at).ok().map(|t| t.with_timezone(&Utc));
            (season as i32, StoredSeason { content_hash, calc_version, is_complete, data_incomplete, checked_at })
        })
        .collect())
}

async fn sync_season(
    pool: &SqlitePool,
    source: &impl Source,
    league: &League,
    season: i32,
    stored: Option<&StoredSeason>,
    now: DateTime<Utc>,
) -> Result<SeasonOutcome, BoxError> {
    let sc = &league.shortcut;
    if let Some(s) = stored {
        let settled = s.is_complete || s.data_incomplete;
        let recent = s.checked_at.is_some_and(|t| now - t < SETTLED_RECHECK);
        if settled && recent && s.calc_version == CALC_VERSION {
            return Ok(SeasonOutcome::NotDue);
        }
    }

    let body = match source.match_data(&league.db_url, sc, season).await {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("{sc} {season}: fetch failed: {e}");
            mark_checked(pool, sc, season, now).await?;
            return Ok(SeasonOutcome::Failed);
        }
    };
    let raw = match openligadb::parse_matches(&body) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("{sc} {season}: unparsable response: {e}");
            mark_checked(pool, sc, season, now).await?;
            return Ok(SeasonOutcome::Failed);
        }
    };
    if raw.is_empty() {
        if stored.is_some() {
            // A transient empty answer must never wipe a stored season.
            tracing::warn!("{sc} {season}: empty response for a stored season, keeping data");
            mark_checked(pool, sc, season, now).await?;
            return Ok(SeasonOutcome::Failed);
        }
        return Ok(SeasonOutcome::NoSuchSeason);
    }

    let hash = format!("{:x}", Sha256::digest(&body));
    if let Some(s) = stored {
        if s.content_hash == hash && s.calc_version == CALC_VERSION {
            mark_checked(pool, sc, season, now).await?;
            return Ok(SeasonOutcome::Unchanged);
        }
    }

    replace_season(pool, sc, season, &raw, &hash, now).await?;
    Ok(SeasonOutcome::Replaced)
}

async fn mark_checked(pool: &SqlitePool, league: &str, season: i32, now: DateTime<Utc>) -> Result<(), sqlx::Error> {
    query("UPDATE seasons SET checked_at = $1 WHERE league = $2 AND season = $3")
        .bind(ts(now))
        .bind(league)
        .bind(season)
        .execute(pool)
        .await?;
    Ok(())
}

/// One transaction: replace the season's raw data, recompute everything.
async fn replace_season(
    pool: &SqlitePool,
    league: &str,
    season: i32,
    raw: &[RawMatch],
    hash: &str,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;

    // Delete in FK order: goals/results -> matches; season_teams.
    for sql in [
        "DELETE FROM goals WHERE match_id IN (SELECT match_id FROM matches WHERE league = $1 AND season = $2)",
        "DELETE FROM match_results WHERE match_id IN (SELECT match_id FROM matches WHERE league = $1 AND season = $2)",
        "DELETE FROM matches WHERE league = $1 AND season = $2",
        "DELETE FROM season_teams WHERE league = $1 AND season = $2",
    ] {
        query(sql).bind(league).bind(season).execute(&mut *tx).await?;
    }

    // Teams: snapshot for this season, then refresh `teams` with each team's
    // values from its NEWEST stored season (an old season's daily recheck must
    // not overwrite current names).
    let teams = openligadb::season_teams(raw);
    for t in &teams {
        query("INSERT OR IGNORE INTO teams (team_id, name, short_name, icon_url) VALUES ($1, $2, $3, $4)")
            .bind(t.team_id)
            .bind(&t.team_name)
            .bind(&t.short_name)
            .bind(&t.team_icon_url)
            .execute(&mut *tx)
            .await?;
        query(
            "INSERT INTO season_teams (league, season, team_id, name, short_name, icon_url)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(league)
        .bind(season)
        .bind(t.team_id)
        .bind(&t.team_name)
        .bind(&t.short_name)
        .bind(&t.team_icon_url)
        .execute(&mut *tx)
        .await?;
        query(
            "UPDATE teams SET (name, short_name, icon_url) =
               (SELECT name, short_name, icon_url FROM season_teams st
                 WHERE st.team_id = teams.team_id ORDER BY st.season DESC LIMIT 1)
             WHERE team_id = $1",
        )
        .bind(t.team_id)
        .execute(&mut *tx)
        .await?;
    }

    for m in raw {
        query(
            "INSERT INTO matches (match_id, league, season, matchday, group_id, group_name, match_date_utc,
                                  team1_id, team2_id, finished, location, viewers, last_update)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(m.match_id)
        .bind(league)
        .bind(season)
        .bind(m.group.group_order_id)
        .bind(m.group.group_id)
        .bind(&m.group.group_name)
        .bind(&m.match_date_time_utc)
        .bind(m.team1.team_id)
        .bind(m.team2.team_id)
        .bind(m.match_is_finished)
        .bind(m.location.as_ref().and_then(|l| l.display()))
        .bind(m.number_of_viewers)
        .bind(&m.last_update_date_time)
        .execute(&mut *tx)
        .await?;
        for r in &m.match_results {
            query(
                "INSERT INTO match_results (result_id, match_id, result_order_id, result_type_id, result_name,
                                            points_team1, points_team2)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(r.result_id)
            .bind(m.match_id)
            .bind(r.result_order_id)
            .bind(r.result_type_id)
            .bind(&r.result_name)
            .bind(r.points_team1)
            .bind(r.points_team2)
            .execute(&mut *tx)
            .await?;
        }
        for g in &m.goals {
            query(
                "INSERT INTO goals (goal_id, match_id, goal_getter_id, score_team1, score_team2, match_minute)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(g.goal_id)
            .bind(m.match_id)
            .bind(g.goal_getter_id)
            .bind(g.score_team1)
            .bind(g.score_team2)
            .bind(g.match_minute)
            .execute(&mut *tx)
            .await?;
        }
    }

    let calc_matches: Vec<CalcMatch> = raw.iter().map(RawMatch::to_calc).collect();
    let names: HashMap<i64, String> = teams.iter().map(|t| (t.team_id, t.team_name.clone())).collect();
    let last_update = raw.iter().filter_map(|m| m.last_update_date_time.clone()).max();
    write_derived(&mut tx, league, season, &calc_matches, &names, last_update.as_deref(), Some(hash), now).await?;

    tx.commit().await
}

/// Recompute and replace matchday_tables, matchdays and the seasons row.
/// `hash = None` keeps the stored content_hash (recompute without refetch).
#[allow(clippy::too_many_arguments)]
async fn write_derived(
    tx: &mut Transaction<'static, Sqlite>,
    league: &str,
    season: i32,
    matches: &[CalcMatch],
    names: &HashMap<i64, String>,
    last_update: Option<&str>,
    hash: Option<&str>,
    now: DateTime<Utc>,
) -> Result<SeasonOut, sqlx::Error> {
    let (has_newer,): (bool,) = query_as("SELECT EXISTS(SELECT 1 FROM seasons WHERE league = $1 AND season > $2)")
        .bind(league)
        .bind(season)
        .fetch_one(&mut **tx)
        .await?;
    let out = calc::compute_season(matches, names, has_newer);

    for sql in [
        "DELETE FROM matchday_tables WHERE league = $1 AND season = $2",
        "DELETE FROM matchdays WHERE league = $1 AND season = $2",
    ] {
        query(sql).bind(league).bind(season).execute(&mut **tx).await?;
    }
    for md in &out.matchdays {
        query("INSERT INTO matchdays (league, season, matchday, is_finished) VALUES ($1, $2, $3, $4)")
            .bind(league)
            .bind(season)
            .bind(md.matchday)
            .bind(md.is_finished)
            .execute(&mut **tx)
            .await?;
        for r in &md.table {
            query(
                "INSERT INTO matchday_tables (league, season, matchday, team_id, position, position_change,
                     played, won, drawn, lost, goals_for, goals_against, points, form)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
            )
            .bind(league)
            .bind(season)
            .bind(md.matchday)
            .bind(r.team_id)
            .bind(r.position)
            .bind(r.position_change)
            .bind(r.played)
            .bind(r.won)
            .bind(r.drawn)
            .bind(r.lost)
            .bind(r.goals_for)
            .bind(r.goals_against)
            .bind(r.points)
            .bind(&r.form)
            .execute(&mut **tx)
            .await?;
        }
    }

    query(
        "INSERT INTO seasons (league, season, is_started, is_complete, data_incomplete, missing_results,
                              matchday_count, content_hash, calc_version, last_update, synced_at, checked_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, COALESCE($8, ''), $9, $10, $11, $11)
         ON CONFLICT(league, season) DO UPDATE SET
             is_started      = excluded.is_started,
             is_complete     = excluded.is_complete,
             data_incomplete = excluded.data_incomplete,
             missing_results = excluded.missing_results,
             matchday_count  = excluded.matchday_count,
             content_hash    = COALESCE($8, seasons.content_hash),
             calc_version    = excluded.calc_version,
             last_update     = COALESCE(excluded.last_update, seasons.last_update),
             synced_at       = excluded.synced_at,
             checked_at      = excluded.checked_at",
    )
    .bind(league)
    .bind(season)
    .bind(out.is_started)
    .bind(out.is_complete)
    .bind(out.data_incomplete)
    .bind(out.missing_results)
    .bind(out.matchday_count)
    .bind(hash)
    .bind(CALC_VERSION)
    .bind(last_update)
    .bind(ts(now))
    .execute(&mut **tx)
    .await?;

    Ok(out)
}

/// Re-evaluate data_incomplete for every season of the league: it depends on
/// whether a NEWER season exists, which changes without the older season's
/// hash changing (REBUILD-PLAN §4). Cheap, so it runs after every league pass.
async fn flag_pass(pool: &SqlitePool, league: &str) -> Result<(), sqlx::Error> {
    let rows: Vec<(i64, bool, bool)> =
        query_as("SELECT season, is_complete, missing_results FROM seasons WHERE league = $1 ORDER BY season")
            .bind(league)
            .fetch_all(pool)
            .await?;
    let Some(max) = rows.iter().map(|r| r.0).max() else { return Ok(()) };
    let mut tx = pool.begin().await?;
    for (season, is_complete, missing) in rows {
        query("UPDATE seasons SET data_incomplete = $1 WHERE league = $2 AND season = $3")
            .bind(calc::data_incomplete(is_complete, missing, season < max))
            .bind(league)
            .bind(season)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// getcurrentgroup -> league_state; the season is resolved through the
/// stored matches' group_id (in July it may already be the next season).
/// A transport error keeps the previous state; 404 / empty / unknown groupID
/// store NULLs (bug fix #4).
async fn update_league_state(
    pool: &SqlitePool,
    source: &impl Source,
    league: &League,
    now: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    let group = match source.current_group(&league.db_url, &league.shortcut).await {
        Ok(g) => g,
        Err(e) => {
            tracing::warn!("{}: getcurrentgroup failed, keeping previous state: {e}", league.shortcut);
            return Ok(());
        }
    };
    let (season, matchday) = match group {
        Some(g) => {
            let season: Option<(i64,)> =
                query_as("SELECT season FROM matches WHERE league = $1 AND group_id = $2 LIMIT 1")
                    .bind(&league.shortcut)
                    .bind(g.group_id)
                    .fetch_optional(pool)
                    .await?;
            match season {
                Some((s,)) => (Some(s), Some(g.group_order_id)),
                None => (None, None),
            }
        }
        None => (None, None),
    };
    query(
        "INSERT INTO league_state (league, current_season, current_matchday, fetched_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT(league) DO UPDATE SET current_season = excluded.current_season,
             current_matchday = excluded.current_matchday, fetched_at = excluded.fetched_at",
    )
    .bind(&league.shortcut)
    .bind(season)
    .bind(matchday)
    .bind(ts(now))
    .execute(pool)
    .await?;
    Ok(())
}

/// Moves stored data of duplicate team ids (`openligadb::MERGED_CLUBS`) to
/// the club's id. New data is merged while parsing, but seasons stored
/// before a club was added to the list are never rewritten (their hash is
/// unchanged). Affected seasons are marked outdated so `recompute_outdated`
/// redoes their tables (the name is the last tiebreak). Idempotent; returns
/// the number of moved season entries.
pub async fn merge_duplicate_teams(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let mut moved = 0;
    for club in openligadb::MERGED_CLUBS {
        let (dup, id) = (club.duplicate_id, club.team_id);
        // The club's own row must exist before anything points at it.
        query(
            "INSERT OR IGNORE INTO teams (team_id, name, short_name, icon_url)
             SELECT $1, $2, short_name, icon_url FROM teams WHERE team_id = $3",
        )
        .bind(id)
        .bind(club.name)
        .bind(dup)
        .execute(&mut *tx)
        .await?;
        query(
            "UPDATE seasons SET calc_version = 0
              WHERE (league, season) IN (SELECT league, season FROM season_teams WHERE team_id = $1)",
        )
        .bind(dup)
        .execute(&mut *tx)
        .await?;
        moved += query("UPDATE season_teams SET team_id = $1, name = $2 WHERE team_id = $3")
            .bind(id)
            .bind(club.name)
            .bind(dup)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        for sql in [
            "UPDATE matches SET team1_id = $1 WHERE team1_id = $2",
            "UPDATE matches SET team2_id = $1 WHERE team2_id = $2",
            "UPDATE matchday_tables SET team_id = $1 WHERE team_id = $2",
        ] {
            query(sql).bind(id).bind(dup).execute(&mut *tx).await?;
        }
        query("DELETE FROM teams WHERE team_id = $1").bind(dup).execute(&mut *tx).await?;
        // Same refresh as replace_season: values from the newest season.
        query(
            "UPDATE teams SET (name, short_name, icon_url) =
               (SELECT name, short_name, icon_url FROM season_teams st
                 WHERE st.team_id = teams.team_id ORDER BY st.season DESC LIMIT 1)
             WHERE team_id = $1 AND EXISTS (SELECT 1 FROM season_teams WHERE team_id = $1)",
        )
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if moved > 0 {
        tracing::info!("merged {moved} season entries of duplicate team ids");
    }
    Ok(moved)
}

/// Seasons whose tables were produced by an older calc version are
/// recomputed from stored raw data, without refetching (REBUILD-PLAN §4).
pub async fn recompute_outdated(pool: &SqlitePool) -> Result<usize, sqlx::Error> {
    let outdated: Vec<(String, i64)> =
        query_as("SELECT league, season FROM seasons WHERE calc_version <> $1 ORDER BY league, season")
            .bind(CALC_VERSION)
            .fetch_all(pool)
            .await?;
    for (league, season) in &outdated {
        let season = *season as i32;
        let matches = load_calc_matches(pool, league, season).await?;
        let names: HashMap<i64, String> =
            query_as("SELECT team_id, name FROM season_teams WHERE league = $1 AND season = $2")
                .bind(league)
                .bind(season)
                .fetch_all(pool)
                .await?
                .into_iter()
                .collect();
        let mut tx = pool.begin().await?;
        let (checked_at,): (String,) = query_as("SELECT checked_at FROM seasons WHERE league = $1 AND season = $2")
            .bind(league)
            .bind(season)
            .fetch_one(&mut *tx)
            .await?;
        write_derived(&mut tx, league, season, &matches, &names, None, None, Utc::now()).await?;
        // A recompute is not a fetch: keep the poll schedule.
        query("UPDATE seasons SET checked_at = $1 WHERE league = $2 AND season = $3")
            .bind(checked_at)
            .bind(league)
            .bind(season)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        tracing::info!("{league} {season}: recomputed (calc version {CALC_VERSION})");
    }
    for league in outdated.iter().map(|(l, _)| l).collect::<HashSet<_>>() {
        flag_pass(pool, league).await?;
    }
    Ok(outdated.len())
}

async fn load_calc_matches(pool: &SqlitePool, league: &str, season: i32) -> Result<Vec<CalcMatch>, sqlx::Error> {
    let matches: Vec<(i64, i64, String, i64, i64, bool)> = query_as(
        "SELECT match_id, matchday, group_name, team1_id, team2_id, finished
           FROM matches WHERE league = $1 AND season = $2 ORDER BY match_id",
    )
    .bind(league)
    .bind(season)
    .fetch_all(pool)
    .await?;
    let results: Vec<(i64, String, i64, i64)> = query_as(
        "SELECT r.match_id, r.result_name, r.points_team1, r.points_team2
           FROM match_results r JOIN matches m ON m.match_id = r.match_id
          WHERE m.league = $1 AND m.season = $2 ORDER BY r.result_id",
    )
    .bind(league)
    .bind(season)
    .fetch_all(pool)
    .await?;
    let mut by_match: HashMap<i64, Vec<CalcResult>> = HashMap::new();
    for (match_id, name, p1, p2) in results {
        by_match.entry(match_id).or_default().push(CalcResult { name, points_team1: p1, points_team2: p2 });
    }
    Ok(matches
        .into_iter()
        .map(|(id, matchday, group_name, team1_id, team2_id, finished)| CalcMatch {
            matchday,
            group_name,
            team1_id,
            team2_id,
            finished,
            results: by_match.remove(&id).unwrap_or_default(),
        })
        .collect())
}

#[cfg(test)]
mod tests;
