//! Read-only JSON API (REBUILD-PLAN §6).
//!
//! Routing: `/health` at the root (compose healthcheck); every data endpoint
//! is nested under `/api`. nginx and the Vite dev server forward `/api/...`
//! unchanged, so backend and browser see the same paths.
//!
//! Every value comes straight from the tables sync wrote — no computation at
//! request time beyond joining and shaping.

use std::future::Future;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{query_as, SqlitePool};
use tower_http::trace::TraceLayer;

use crate::config::Config;
use crate::db;

pub async fn serve(
    config: &Config,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Lazy, read-only, never creates the file (REBUILD-PLAN §3): the api may
    // start before sync's first run and answers 503 until data exists.
    let pool = db::connect_reader(&config.database_path)?;
    let app = router(pool);

    let listener = tokio::net::TcpListener::bind(&config.listen_addr).await?;
    tracing::info!("api listening on {}", config.listen_addr);
    axum::serve(listener, app).with_graceful_shutdown(shutdown).await?;
    tracing::info!("api: stopped");
    Ok(())
}

pub fn router(pool: SqlitePool) -> Router {
    let api = Router::new()
        .route("/countries", get(countries))
        .route("/leagues/{country}", get(leagues))
        .route("/seasons/{country}/{league}", get(seasons))
        .route("/teams/{country}", get(teams))
        .route("/teams/{country}/{team_id}", get(team_detail))
        .route("/tables/{country}/{league}/{season}", get(latest_table))
        .route("/tables/{country}/{league}/{season}/{matchday}", get(matchday_table))
        .route("/status/{country}/{league}", get(status))
        .fallback(api_not_found);

    Router::new()
        .route("/health", get(health))
        .nest("/api", api)
        .layer(TraceLayer::new_for_http())
        .with_state(pool)
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("not synced yet")]
    NotSynced,
    #[error("{0}")]
    NotFound(String),
    #[error("internal error")]
    Internal(#[source] sqlx::Error),
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        // Database file missing (open error) or schema not migrated yet
        // ("no such table") both mean: sync has not run yet (REBUILD-PLAN §6).
        let msg = e.to_string();
        let not_ready = match &e {
            sqlx::Error::Database(d) => {
                d.message().contains("no such table") || d.message().contains("unable to open database")
            }
            sqlx::Error::PoolTimedOut => false,
            _ => msg.contains("unable to open database") || msg.contains("no such table"),
        };
        if not_ready {
            ApiError::NotSynced
        } else {
            ApiError::Internal(e)
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            ApiError::NotSynced => StatusCode::SERVICE_UNAVAILABLE,
            ApiError::NotFound(_) => StatusCode::NOT_FOUND,
            ApiError::Internal(e) => {
                tracing::error!("api: {e}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        let mut resp = (status, Json(json!({ "error": self.to_string() }))).into_response();
        resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        resp
    }
}

type ApiResult = Result<Response, ApiError>;

/// Unknown `/api/...` paths get a JSON error body instead of axum's empty 404.
async fn api_not_found() -> Response {
    ApiError::NotFound("not found".into()).into_response()
}

async fn health() -> impl IntoResponse {
    Json(json!({ "status": "ok" }))
}

// ---------------------------------------------------------------------------
// Caching (ETag + Cache-Control)
// ---------------------------------------------------------------------------

const SHORT: u32 = 60;
const LONG: u32 = 86_400;

/// JSON response with a strong ETag over the body; 304 on If-None-Match.
fn cached(req_headers: &HeaderMap, body: &impl Serialize, max_age: u32) -> Response {
    let bytes = serde_json::to_vec(body).expect("serializable");
    let etag = format!("\"{:x}\"", Sha256::digest(&bytes));
    let cache_control = format!("public, max-age={max_age}");

    let matches = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag || t.trim() == "*"));

    let mut resp = if matches {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/json")], bytes).into_response()
    };
    let h = resp.headers_mut();
    h.insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    h.insert(header::CACHE_CONTROL, HeaderValue::from_str(&cache_control).unwrap());
    resp
}

// ---------------------------------------------------------------------------
// Lookups
// ---------------------------------------------------------------------------

/// 503 until sync has stored at least one season.
async fn ensure_synced(pool: &SqlitePool) -> Result<(), ApiError> {
    let (any,): (bool,) = query_as("SELECT EXISTS(SELECT 1 FROM seasons)").fetch_one(pool).await?;
    if any {
        Ok(())
    } else {
        Err(ApiError::NotSynced)
    }
}

async fn ensure_league(pool: &SqlitePool, country: &str, league: &str) -> Result<(), ApiError> {
    let found: Option<(i64,)> = query_as("SELECT 1 FROM leagues WHERE country_code = $1 AND shortcut = $2")
        .bind(country)
        .bind(league)
        .fetch_optional(pool)
        .await?;
    found.map(|_| ()).ok_or_else(|| ApiError::NotFound(format!("unknown league {country}/{league}")))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct SeasonMeta {
    season: i64,
    is_started: bool,
    is_complete: bool,
    data_incomplete: bool,
    matchday_count: i64,
    /// Last matchday with is_finished (frontend default selection, §7).
    last_finished_matchday: Option<i64>,
    last_update: Option<String>,
    synced_at: String,
}

const SEASON_META_COLUMNS: &str = "s.season, s.is_started, s.is_complete, s.data_incomplete, s.matchday_count,
    (SELECT MAX(d.matchday) FROM matchdays d
      WHERE d.league = s.league AND d.season = s.season AND d.is_finished) AS last_finished_matchday,
    s.last_update, s.synced_at";

async fn season_meta(pool: &SqlitePool, league: &str, season: &str) -> Result<SeasonMeta, ApiError> {
    let not_found = || ApiError::NotFound(format!("unknown season {season}"));
    let season: i64 = season.parse().map_err(|_| not_found())?;
    query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SEASON_META_COLUMNS} FROM seasons s WHERE s.league = $1 AND s.season = $2"
    )))
    .bind(league)
    .bind(season)
    .fetch_optional(pool)
    .await?
    .ok_or_else(not_found)
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct LeagueState {
    current_season: Option<i64>,
    current_matchday: Option<i64>,
    fetched_at: Option<String>,
}

async fn league_state(pool: &SqlitePool, league: &str) -> Result<LeagueState, ApiError> {
    Ok(query_as("SELECT current_season, current_matchday, fetched_at FROM league_state WHERE league = $1")
        .bind(league)
        .fetch_optional(pool)
        .await?
        .unwrap_or(LeagueState { current_season: None, current_matchday: None, fetched_at: None }))
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Serialize, sqlx::FromRow)]
struct Country {
    code: String,
    name: String,
}

async fn countries(State(pool): State<SqlitePool>, headers: HeaderMap) -> ApiResult {
    ensure_synced(&pool).await?;
    let rows: Vec<Country> = query_as(
        "SELECT country_code AS code, MIN(country_name) AS name FROM leagues GROUP BY country_code ORDER BY country_code",
    )
    .fetch_all(&pool)
    .await?;
    Ok(cached(&headers, &rows, SHORT))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct LeagueInfo {
    shortcut: String,
    name: String,
    top_league: bool,
    size: i64,
    start_year: i64,
    ucl: i64,
    uel: i64,
    uecl: i64,
    up: i64,
    relup: i64,
    reldown: i64,
    down: i64,
    logo_url: String,
    wordmark_url: String,
}

async fn leagues(State(pool): State<SqlitePool>, Path(country): Path<String>, headers: HeaderMap) -> ApiResult {
    ensure_synced(&pool).await?;
    let rows: Vec<LeagueInfo> = query_as(
        "SELECT shortcut, name, top_league, size, start_year, ucl, uel, uecl, up, relup, reldown, down,
                logo_url, wordmark_url
           FROM leagues WHERE country_code = $1 ORDER BY top_league DESC, shortcut",
    )
    .bind(&country)
    .fetch_all(&pool)
    .await?;
    if rows.is_empty() {
        return Err(ApiError::NotFound(format!("unknown country {country}")));
    }
    Ok(cached(&headers, &rows, SHORT))
}

async fn seasons(
    State(pool): State<SqlitePool>,
    Path((country, league)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    ensure_synced(&pool).await?;
    ensure_league(&pool, &country, &league).await?;
    let rows: Vec<SeasonMeta> = query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {SEASON_META_COLUMNS} FROM seasons s WHERE s.league = $1 ORDER BY s.season"
    )))
    .bind(&league)
    .fetch_all(&pool)
    .await?;
    Ok(cached(&headers, &rows, SHORT))
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct TeamInfo {
    /// Id of the team in its most recent appearance (detail endpoint key).
    team_id: i64,
    name: String,
    short_name: Option<String>,
    icon_url: Option<String>,
    /// League + season of the team's most recent appearance (higher league
    /// first if it played in several that season).
    league: String,
    league_name: String,
    season: i64,
}

/// Every team that appears in a table of the country, one entry per team
/// name (team pages are addressed by a slug of the name). Feeds the team
/// search on the home page.
async fn teams(State(pool): State<SqlitePool>, Path(country): Path<String>, headers: HeaderMap) -> ApiResult {
    ensure_synced(&pool).await?;
    let found: Option<(i64,)> = query_as("SELECT 1 FROM leagues WHERE country_code = $1 LIMIT 1")
        .bind(&country)
        .fetch_optional(&pool)
        .await?;
    if found.is_none() {
        return Err(ApiError::NotFound(format!("unknown country {country}")));
    }
    let rows: Vec<TeamInfo> = query_as(
        "SELECT team_id, name, short_name, icon_url, league, league_name, season FROM (
             SELECT st.team_id, st.name, st.short_name, st.icon_url, st.league, l.name AS league_name, st.season,
                    ROW_NUMBER() OVER (PARTITION BY st.name
                                       ORDER BY st.season DESC, l.top_league DESC, l.shortcut) AS rn
               FROM season_teams st
               JOIN leagues l ON l.shortcut = st.league
               JOIN seasons s ON s.league = st.league AND s.season = st.season
              WHERE l.country_code = $1 AND s.matchday_count > 0
         ) WHERE rn = 1
         ORDER BY name",
    )
    .bind(&country)
    .fetch_all(&pool)
    .await?;
    Ok(cached(&headers, &rows, SHORT))
}

/// One season of a team: its row in the season's latest table.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct TeamSeason {
    league: String,
    league_name: String,
    season: i64,
    matchday_count: i64,
    is_complete: bool,
    data_incomplete: bool,
    /// Number of teams in that table (zones are counted from the bottom).
    team_count: i64,
    name: String,
    short_name: Option<String>,
    icon_url: Option<String>,
    position: i64,
    played: i64,
    won: i64,
    drawn: i64,
    lost: i64,
    goals_for: i64,
    goals_against: i64,
    goal_difference: i64,
    points: i64,
    form: String,
}

/// The team's position after every matchday of every season.
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct TeamMatchday {
    league: String,
    season: i64,
    matchday: i64,
    position: i64,
    played: i64,
    points: i64,
}

#[derive(sqlx::FromRow)]
struct MatchRow {
    match_id: i64,
    league: String,
    season: i64,
    matchday: i64,
    group_name: String,
    match_date_utc: Option<String>,
    team1_id: i64,
    finished: bool,
    location: Option<String>,
    viewers: Option<i64>,
    points_team1: Option<i64>,
    points_team2: Option<i64>,
    opponent_id: i64,
    opponent_name: String,
    opponent_short_name: Option<String>,
    opponent_icon_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TeamGoal {
    minute: Option<i64>,
    /// true = scored by the team, false = conceded.
    scored: bool,
}

/// A match from the team's point of view. Includes relegation playoffs
/// (`groupName` without "Spieltag"); those do not count for the tables.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TeamMatch {
    match_id: i64,
    league: String,
    season: i64,
    matchday: i64,
    group_name: String,
    date_utc: Option<String>,
    home: bool,
    opponent_id: i64,
    opponent_name: String,
    opponent_short_name: Option<String>,
    opponent_icon_url: Option<String>,
    finished: bool,
    /// Final score ("Endergebnis"); null if not played or missing.
    goals_for: Option<i64>,
    goals_against: Option<i64>,
    location: Option<String>,
    viewers: Option<i64>,
    goals: Vec<TeamGoal>,
}

/// Everything stored about one team in a country's leagues: every season's
/// table row, the position after each matchday and every match incl. goals.
async fn team_detail(
    State(pool): State<SqlitePool>,
    Path((country, team_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    ensure_synced(&pool).await?;
    let not_found = || ApiError::NotFound(format!("unknown team {team_id}"));
    let id: i64 = team_id.parse().map_err(|_| not_found())?;

    let seasons: Vec<TeamSeason> = query_as(
        "SELECT t.league, l.name AS league_name, t.season, s.matchday_count, s.is_complete, s.data_incomplete,
                (SELECT COUNT(*) FROM matchday_tables c
                  WHERE c.league = t.league AND c.season = t.season AND c.matchday = t.matchday) AS team_count,
                st.name, st.short_name, st.icon_url,
                t.position, t.played, t.won, t.drawn, t.lost, t.goals_for, t.goals_against,
                t.goals_for - t.goals_against AS goal_difference, t.points, t.form
           FROM matchday_tables t
           JOIN leagues l ON l.shortcut = t.league
           JOIN seasons s ON s.league = t.league AND s.season = t.season
           JOIN season_teams st ON st.league = t.league AND st.season = t.season AND st.team_id = t.team_id
          WHERE l.country_code = $1 AND t.team_id = $2 AND t.matchday = s.matchday_count
          ORDER BY t.season DESC, l.top_league DESC, l.shortcut",
    )
    .bind(&country)
    .bind(id)
    .fetch_all(&pool)
    .await?;
    let Some(newest) = seasons.first() else {
        return Err(not_found());
    };
    let team = json!({
        "teamId": id,
        "name": newest.name,
        "shortName": newest.short_name,
        "iconUrl": newest.icon_url,
    });

    let matchdays: Vec<TeamMatchday> = query_as(
        "SELECT t.league, t.season, t.matchday, t.position, t.played, t.points
           FROM matchday_tables t JOIN leagues l ON l.shortcut = t.league
          WHERE l.country_code = $1 AND t.team_id = $2
          ORDER BY t.season, t.league, t.matchday",
    )
    .bind(&country)
    .bind(id)
    .fetch_all(&pool)
    .await?;

    // Final result = first "Endergebnis" by result_id (as calc does).
    let match_rows: Vec<MatchRow> = query_as(
        "SELECT m.match_id, m.league, m.season, m.matchday, m.group_name, m.match_date_utc, m.team1_id,
                m.finished, m.location, m.viewers,
                r.points_team1, r.points_team2,
                o.team_id AS opponent_id,
                COALESCE(ost.name, o.name) AS opponent_name,
                COALESCE(ost.short_name, o.short_name) AS opponent_short_name,
                COALESCE(ost.icon_url, o.icon_url) AS opponent_icon_url
           FROM matches m
           JOIN leagues l ON l.shortcut = m.league
           JOIN teams o ON o.team_id = CASE WHEN m.team1_id = $2 THEN m.team2_id ELSE m.team1_id END
           LEFT JOIN season_teams ost ON ost.league = m.league AND ost.season = m.season AND ost.team_id = o.team_id
           LEFT JOIN match_results r ON r.result_id = (
                SELECT r2.result_id FROM match_results r2
                 WHERE r2.match_id = m.match_id AND r2.result_name = 'Endergebnis'
                 ORDER BY r2.result_id LIMIT 1)
          WHERE l.country_code = $1 AND (m.team1_id = $2 OR m.team2_id = $2)
          ORDER BY m.season, m.match_date_utc, m.matchday, m.match_id",
    )
    .bind(&country)
    .bind(id)
    .fetch_all(&pool)
    .await?;

    // Goals in score order; the side whose score went up scored. Goals
    // without a score (some old records) can't be attributed and are skipped.
    let goal_rows: Vec<(i64, Option<i64>, Option<i64>, Option<i64>)> = query_as(
        "SELECT g.match_id, g.match_minute, g.score_team1, g.score_team2
           FROM goals g
           JOIN matches m ON m.match_id = g.match_id
           JOIN leagues l ON l.shortcut = m.league
          WHERE l.country_code = $1 AND (m.team1_id = $2 OR m.team2_id = $2)
            AND g.score_team1 IS NOT NULL AND g.score_team2 IS NOT NULL
          ORDER BY g.match_id, g.score_team1 + g.score_team2, g.goal_id",
    )
    .bind(&country)
    .bind(id)
    .fetch_all(&pool)
    .await?;
    let mut team1_goals: std::collections::HashMap<i64, Vec<(Option<i64>, bool)>> = Default::default();
    let mut prev = (0, 0, 0); // (match_id, score1, score2)
    for (match_id, minute, s1, s2) in goal_rows {
        let (s1, s2) = (s1.unwrap_or(0), s2.unwrap_or(0));
        if prev.0 != match_id {
            prev = (match_id, 0, 0);
        }
        let by_team1 = if s1 > prev.1 {
            true
        } else if s2 > prev.2 {
            false
        } else {
            continue; // duplicate / inconsistent record
        };
        prev = (match_id, s1, s2);
        team1_goals.entry(match_id).or_default().push((minute, by_team1));
    }

    let matches: Vec<TeamMatch> = match_rows
        .into_iter()
        .map(|m| {
            let home = m.team1_id == id;
            let (gf, ga) = match (m.points_team1, m.points_team2) {
                (Some(a), Some(b)) if m.finished => if home { (Some(a), Some(b)) } else { (Some(b), Some(a)) },
                _ => (None, None),
            };
            let goals = team1_goals
                .remove(&m.match_id)
                .unwrap_or_default()
                .into_iter()
                .map(|(minute, by_team1)| TeamGoal { minute, scored: by_team1 == home })
                .collect();
            TeamMatch {
                match_id: m.match_id,
                league: m.league,
                season: m.season,
                matchday: m.matchday,
                group_name: m.group_name,
                date_utc: m.match_date_utc,
                home,
                opponent_id: m.opponent_id,
                opponent_name: m.opponent_name,
                opponent_short_name: m.opponent_short_name,
                opponent_icon_url: m.opponent_icon_url,
                finished: m.finished,
                goals_for: gf,
                goals_against: ga,
                location: m.location,
                viewers: m.viewers,
                goals,
            }
        })
        .collect();

    let body = json!({
        "team": team,
        "seasons": seasons,
        "matchdays": matchdays,
        "matches": matches,
    });
    Ok(cached(&headers, &body, SHORT))
}

async fn status(
    State(pool): State<SqlitePool>,
    Path((country, league)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    ensure_synced(&pool).await?;
    ensure_league(&pool, &country, &league).await?;
    let state = league_state(&pool, &league).await?;
    let is_complete: Option<bool> = match state.current_season {
        Some(s) => query_as("SELECT is_complete FROM seasons WHERE league = $1 AND season = $2")
            .bind(&league)
            .bind(s)
            .fetch_optional(&pool)
            .await?
            .map(|(c,): (bool,)| c),
        None => None,
    };
    let body = json!({
        "league": league,
        "currentSeason": state.current_season,
        "currentMatchday": state.current_matchday,
        "isComplete": is_complete,
        "fetchedAt": state.fetched_at,
    });
    Ok(cached(&headers, &body, SHORT))
}

/// "Latest table" = the table after the season's last matchday. Tables are
/// cumulative and later matchdays only add finished matches, so this is the
/// current standings including every result played so far.
async fn latest_table(
    State(pool): State<SqlitePool>,
    Path((country, league, season)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    table_response(&pool, &headers, &country, &league, &season, None).await
}

async fn matchday_table(
    State(pool): State<SqlitePool>,
    Path((country, league, season, matchday)): Path<(String, String, String, String)>,
    headers: HeaderMap,
) -> ApiResult {
    table_response(&pool, &headers, &country, &league, &season, Some(&matchday)).await
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
struct Row {
    position: i64,
    position_change: Option<i64>,
    team_id: i64,
    team_name: String,
    short_name: Option<String>,
    icon_url: Option<String>,
    played: i64,
    won: i64,
    drawn: i64,
    lost: i64,
    goals_for: i64,
    goals_against: i64,
    goal_difference: i64,
    points: i64,
    form: String,
}

async fn table_response(
    pool: &SqlitePool,
    headers: &HeaderMap,
    country: &str,
    league: &str,
    season: &str,
    matchday: Option<&str>,
) -> ApiResult {
    ensure_synced(pool).await?;
    ensure_league(pool, country, league).await?;
    let meta = season_meta(pool, league, season).await?;

    let matchday: i64 = match matchday {
        None => meta.matchday_count,
        Some(md) => md
            .parse()
            .ok()
            .filter(|md| (1..=meta.matchday_count).contains(md))
            .ok_or_else(|| ApiError::NotFound(format!("unknown matchday {md}")))?,
    };

    let is_finished: Option<(bool,)> =
        query_as("SELECT is_finished FROM matchdays WHERE league = $1 AND season = $2 AND matchday = $3")
            .bind(league)
            .bind(meta.season)
            .bind(matchday)
            .fetch_optional(pool)
            .await?;
    let rows: Vec<Row> = query_as(
        "SELECT t.position, t.position_change, t.team_id, st.name AS team_name, st.short_name, st.icon_url,
                t.played, t.won, t.drawn, t.lost, t.goals_for, t.goals_against,
                t.goals_for - t.goals_against AS goal_difference, t.points, t.form
           FROM matchday_tables t
           JOIN season_teams st ON st.league = t.league AND st.season = t.season AND st.team_id = t.team_id
          WHERE t.league = $1 AND t.season = $2 AND t.matchday = $3
          ORDER BY t.position",
    )
    .bind(league)
    .bind(meta.season)
    .bind(matchday)
    .fetch_all(pool)
    .await?;

    let state = league_state(pool, league).await?;
    let current_matchday = if state.current_season == Some(meta.season) { state.current_matchday } else { None };
    let max_age = if meta.is_complete { LONG } else { SHORT };

    let body: Value = json!({
        "league": league,
        "season": meta,
        "matchday": matchday,
        "matchdayIsFinished": is_finished.map(|(f,)| f),
        "currentMatchday": current_matchday,
        "table": rows,
    });
    Ok(cached(headers, &body, max_age))
}

#[cfg(test)]
mod tests;
