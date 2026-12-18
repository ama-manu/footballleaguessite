use chrono::TimeZone;

use super::*;
use crate::db::test_support::temp_db;
use crate::openligadb::fake::Fake;
use crate::openligadb::CurrentGroup;

use crate::openligadb::fake::fixture;

fn at(y: i32, mo: u32, d: u32, h: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap()
}

fn league(start_year: i32) -> League {
    League { shortcut: "bl1".into(), db_url: "http://fake/".into(), start_year }
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    let (n,): (i64,) = query_as(sqlx::AssertSqlSafe(sql.to_string())).fetch_one(pool).await.unwrap();
    n
}

async fn season_flags(pool: &SqlitePool, season: i32) -> (bool, bool, bool, i64) {
    query_as("SELECT is_started, is_complete, data_incomplete, matchday_count FROM seasons WHERE league='bl1' AND season=$1")
        .bind(season)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn league_state(pool: &SqlitePool) -> (Option<i64>, Option<i64>) {
    query_as("SELECT current_season, current_matchday FROM league_state WHERE league='bl1'")
        .fetch_one(pool)
        .await
        .unwrap()
}

fn bl1_group(group_order_id: i64, group_id: i64) -> Option<CurrentGroup> {
    Some(CurrentGroup { group_name: format!("{group_order_id}. Spieltag"), group_order_id, group_id })
}

use crate::openligadb::fake::standard_fake;

// --- tests -------------------------------------------------------------------

#[tokio::test]
async fn first_run_seeds_everything() {
    let db = temp_db("sync-first").await;
    let fake = standard_fake();
    let out = sync_league(&db.pool, &fake, &league(2025), at(2026, 12, 10, 12)).await.unwrap();
    assert_eq!(out, vec![(2025, SeasonOutcome::Replaced), (2026, SeasonOutcome::Replaced)]);

    let p = &db.pool;
    assert_eq!(count(p, "SELECT COUNT(*) FROM matches WHERE season=2025").await, 306);
    assert_eq!(count(p, "SELECT COUNT(*) FROM matchday_tables WHERE season=2025").await, 34 * 18);
    assert_eq!(count(p, "SELECT COUNT(*) FROM matchdays WHERE season=2026").await, 34);
    assert_eq!(count(p, "SELECT COUNT(*) FROM season_teams WHERE season=2026").await, 18);
    assert_eq!(season_flags(p, 2025).await, (true, true, false, 34));
    assert_eq!(season_flags(p, 2026).await, (true, false, false, 34));
    // captured currentgroup_bl1: groupID 50645 = 2026 matchday 13
    assert_eq!(league_state(p).await, (Some(2026), Some(13)));
}

#[tokio::test]
async fn unchanged_hash_skips_recompute_and_settled_season_is_polled_daily() {
    let db = temp_db("sync-unchanged").await;
    let fake = standard_fake();
    let l = league(2025);
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 12)).await.unwrap();
    fake.take_fetched();

    let out = sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 13)).await.unwrap();
    // 2025 is complete -> not refetched within 24h; 2026 running -> refetched.
    assert_eq!(out, vec![(2025, SeasonOutcome::NotDue), (2026, SeasonOutcome::Unchanged)]);
    assert_eq!(fake.take_fetched(), vec![("bl1".to_string(), 2026)]);

    let out = sync_league(&db.pool, &fake, &l, at(2026, 12, 11, 13)).await.unwrap();
    assert_eq!(out, vec![(2025, SeasonOutcome::Unchanged), (2026, SeasonOutcome::Unchanged)]);
}

#[tokio::test]
async fn replace_removes_stale_matches_and_results() {
    let db = temp_db("sync-replace").await;
    let fake = standard_fake();
    let l = league(2025);
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 12)).await.unwrap();

    // Drop one match, change the final score of another.
    let mut v: serde_json::Value = serde_json::from_slice(&fixture("matchdata_bl1_2026.json")).unwrap();
    let arr = v.as_array_mut().unwrap();
    let removed = arr.remove(0)["matchID"].as_i64().unwrap();
    let changed = arr[0]["matchID"].as_i64().unwrap();
    for r in arr[0]["matchResults"].as_array_mut().unwrap() {
        if r["resultName"] == "Endergebnis" {
            r["pointsTeam1"] = 9.into();
        }
    }
    fake.set("bl1", 2026, Some(serde_json::to_vec(&v).unwrap()));

    let out = sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 13)).await.unwrap();
    assert_eq!(out[1], (2026, SeasonOutcome::Replaced));
    let p = &db.pool;
    assert_eq!(count(p, "SELECT COUNT(*) FROM matches WHERE season=2026").await, 305);
    assert_eq!(count(p, &format!("SELECT COUNT(*) FROM matches WHERE match_id={removed}")).await, 0);
    assert_eq!(count(p, &format!("SELECT COUNT(*) FROM match_results WHERE match_id={removed}")).await, 0);
    assert_eq!(count(p, &format!("SELECT COUNT(*) FROM goals WHERE match_id={removed}")).await, 0);
    assert_eq!(
        count(p, &format!("SELECT points_team1 FROM match_results WHERE match_id={changed} AND result_name='Endergebnis'")).await,
        9
    );
    // No orphans anywhere.
    assert_eq!(
        count(p, "SELECT COUNT(*) FROM match_results WHERE match_id NOT IN (SELECT match_id FROM matches)").await,
        0
    );
}

#[tokio::test]
async fn failed_fetch_and_empty_response_keep_stored_data() {
    let db = temp_db("sync-failed").await;
    let fake = standard_fake();
    let l = league(2025);
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 12)).await.unwrap();

    fake.set("bl1", 2026, None); // HTTP 500
    let out = sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 13)).await.unwrap();
    assert_eq!(out[1], (2026, SeasonOutcome::Failed));
    assert_eq!(count(&db.pool, "SELECT COUNT(*) FROM matches WHERE season=2026").await, 306);

    fake.set("bl1", 2026, Some(b"[]".to_vec()));
    let out = sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 14)).await.unwrap();
    assert_eq!(out[1], (2026, SeasonOutcome::Failed));
    assert_eq!(count(&db.pool, "SELECT COUNT(*) FROM matches WHERE season=2026").await, 306);
    assert_eq!(count(&db.pool, "SELECT COUNT(*) FROM matchday_tables WHERE season=2026").await, 34 * 18);
}

#[tokio::test]
async fn outdated_calc_version_recomputes_without_refetch() {
    let db = temp_db("sync-calcver").await;
    let fake = standard_fake();
    sync_league(&db.pool, &fake, &league(2025), at(2026, 12, 10, 12)).await.unwrap();
    let p = &db.pool;
    let before: Vec<(i64, i64, i64, String)> = query_as(
        "SELECT matchday, team_id, position, form FROM matchday_tables ORDER BY season, matchday, team_id",
    )
    .fetch_all(p)
    .await
    .unwrap();
    let checked: (String,) = query_as("SELECT checked_at FROM seasons WHERE season=2025").fetch_one(p).await.unwrap();

    query("UPDATE seasons SET calc_version = 0").execute(p).await.unwrap();
    query("DELETE FROM matchday_tables").execute(p).await.unwrap();
    fake.take_fetched();

    assert_eq!(recompute_outdated(p).await.unwrap(), 2);
    assert!(fake.take_fetched().is_empty());
    let after: Vec<(i64, i64, i64, String)> = query_as(
        "SELECT matchday, team_id, position, form FROM matchday_tables ORDER BY season, matchday, team_id",
    )
    .fetch_all(p)
    .await
    .unwrap();
    assert_eq!(before, after);
    assert_eq!(count(p, &format!("SELECT COUNT(*) FROM seasons WHERE calc_version = {CALC_VERSION}")).await, 2);
    let checked_after: (String,) =
        query_as("SELECT checked_at FROM seasons WHERE season=2025").fetch_one(p).await.unwrap();
    assert_eq!(checked, checked_after);
}

#[tokio::test]
async fn new_season_flips_data_incomplete_of_unfinished_older_season() {
    let db = temp_db("sync-newer").await;
    let fake = Fake::default();
    // The unfinished 2026 fixture plays the role of an old season.
    fake.set("bl1", 2026, Some(fixture("matchdata_bl1_2026.json")));
    let l = league(2026);
    let out = sync_league(&db.pool, &fake, &l, at(2027, 8, 2, 12)).await.unwrap();
    assert_eq!(out, vec![(2026, SeasonOutcome::Replaced), (2027, SeasonOutcome::NoSuchSeason)]);
    assert!(!season_flags(&db.pool, 2026).await.2);

    // A newer season appears (other match IDs: use the 2025 fixture body).
    fake.set("bl1", 2027, Some(fixture("matchdata_bl1_2025.json")));
    let out = sync_league(&db.pool, &fake, &l, at(2027, 8, 2, 13)).await.unwrap();
    assert_eq!(out[1], (2027, SeasonOutcome::Replaced));
    assert!(season_flags(&db.pool, 2026).await.2, "older unfinished season is now data_incomplete");
    assert!(!season_flags(&db.pool, 2027).await.2);
}

#[tokio::test]
async fn june_probe_and_july_current_group_resolution() {
    let db = temp_db("sync-july").await;
    let fake = standard_fake();
    // In July, getcurrentgroup already points at the NEW season's matchday 1
    // (groupID 50633 = bl1 2026 "1. Spieltag" in the fixture).
    fake.set_group("bl1", bl1_group(1, 50633));
    let l = league(2025);
    let out = sync_league(&db.pool, &fake, &l, at(2026, 7, 20, 12)).await.unwrap();
    // August rule only gives 2025; the probe adds 2026 because it has data.
    assert_eq!(out, vec![(2025, SeasonOutcome::Replaced), (2026, SeasonOutcome::Replaced)]);
    assert_eq!(league_state(&db.pool).await, (Some(2026), Some(1)));

    // Probe season without data: nothing stored.
    let fake = Fake::default();
    fake.set("bl1", 2025, Some(fixture("matchdata_bl1_2025.json")));
    let db2 = temp_db("sync-june").await;
    let out = sync_league(&db2.pool, &fake, &l, at(2026, 6, 1, 12)).await.unwrap();
    assert_eq!(out, vec![(2025, SeasonOutcome::Replaced), (2026, SeasonOutcome::NoSuchSeason)]);
    assert_eq!(count(&db2.pool, "SELECT COUNT(*) FROM seasons").await, 1);
}

#[tokio::test]
async fn unknown_group_or_404_stores_null_state() {
    let db = temp_db("sync-group").await;
    let fake = standard_fake();
    let l = league(2025);
    fake.set_group("bl1", bl1_group(5, 999_999_999));
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 12)).await.unwrap();
    assert_eq!(league_state(&db.pool).await, (None, None));

    fake.set_group("bl1", openligadb::parse_current_group(&fixture("currentgroup_unknown_404.json")));
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 13)).await.unwrap();
    assert_eq!(league_state(&db.pool).await, (None, None));
}

#[tokio::test]
async fn old_season_recheck_does_not_overwrite_current_team_names() {
    let db = temp_db("sync-names").await;
    let fake = standard_fake();
    // Rename team 40 in the older season only.
    let mut v: serde_json::Value = serde_json::from_slice(&fixture("matchdata_bl1_2025.json")).unwrap();
    for m in v.as_array_mut().unwrap() {
        for t in ["team1", "team2"] {
            if m[t]["teamId"] == 40 {
                m[t]["teamName"] = "Old Name".into();
            }
        }
    }
    fake.set("bl1", 2025, Some(serde_json::to_vec(&v).unwrap()));
    let l = league(2025);
    sync_league(&db.pool, &fake, &l, at(2026, 12, 10, 12)).await.unwrap();
    // Force a refetch + replace of 2025 after 2026 was stored.
    query("UPDATE seasons SET content_hash = 'x' WHERE season = 2025").execute(&db.pool).await.unwrap();
    sync_league(&db.pool, &fake, &l, at(2026, 12, 12, 12)).await.unwrap();

    let (name,): (String,) = query_as("SELECT name FROM teams WHERE team_id = 40").fetch_one(&db.pool).await.unwrap();
    assert_eq!(name, "FC Bayern München");
    let (old,): (String,) = query_as("SELECT name FROM season_teams WHERE team_id = 40 AND season = 2025")
        .fetch_one(&db.pool)
        .await
        .unwrap();
    assert_eq!(old, "Old Name");
}

#[tokio::test]
async fn duplicate_team_ids_are_merged_on_parse_and_for_stored_rows() {
    let db = temp_db("sync-merge").await;
    let pool = &db.pool;
    let fake = standard_fake();
    // Team 40 appears as duplicate id 1730 ("SC Fortuna Köln") in 2025.
    let mut v: serde_json::Value = serde_json::from_slice(&fixture("matchdata_bl1_2025.json")).unwrap();
    for m in v.as_array_mut().unwrap() {
        for t in ["team1", "team2"] {
            if m[t]["teamId"] == 40 {
                m[t]["teamId"] = 1730.into();
                m[t]["teamName"] = "SC Fortuna Köln".into();
            }
        }
    }
    fake.set("bl1", 2025, Some(serde_json::to_vec(&v).unwrap()));
    sync_league(pool, &fake, &league(2025), at(2026, 12, 10, 12)).await.unwrap();

    let uses = |id: i64| {
        format!(
            "SELECT (SELECT COUNT(*) FROM teams WHERE team_id = {id})
                  + (SELECT COUNT(*) FROM season_teams WHERE team_id = {id})
                  + (SELECT COUNT(*) FROM matches WHERE team1_id = {id} OR team2_id = {id})
                  + (SELECT COUNT(*) FROM matchday_tables WHERE team_id = {id})"
        )
    };
    let check_merged = || async {
        assert_eq!(count(pool, &uses(1730)).await, 0);
        let (name,): (String,) = query_as("SELECT name FROM season_teams WHERE team_id = 1718 AND season = 2025")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(name, "Fortuna Köln");
    };
    // Merged while parsing.
    check_merged().await;
    let used = count(pool, &uses(1718)).await;
    assert!(used > 0);

    // Data stored before the club was in MERGED_CLUBS: move it back to 1730.
    for sql in [
        "INSERT INTO teams (team_id, name) VALUES (1730, 'SC Fortuna Köln')",
        "UPDATE season_teams SET team_id = 1730, name = 'SC Fortuna Köln' WHERE team_id = 1718",
        "UPDATE matches SET team1_id = 1730 WHERE team1_id = 1718",
        "UPDATE matches SET team2_id = 1730 WHERE team2_id = 1718",
        "UPDATE matchday_tables SET team_id = 1730 WHERE team_id = 1718",
        "DELETE FROM teams WHERE team_id = 1718",
    ] {
        query(sqlx::AssertSqlSafe(sql)).execute(pool).await.unwrap();
    }
    assert_eq!(count(pool, &uses(1718)).await, 0);

    assert_eq!(merge_duplicate_teams(pool).await.unwrap(), 1);
    check_merged().await;
    assert_eq!(count(pool, &uses(1718)).await, used);
    assert_eq!(recompute_outdated(pool).await.unwrap(), 1);
    assert_eq!(merge_duplicate_teams(pool).await.unwrap(), 0);
}
