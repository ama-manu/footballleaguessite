use axum::body::{to_bytes, Body};
use axum::http::Request;
use chrono::{TimeZone, Utc};
use tower::ServiceExt;

use super::*;
use crate::db::test_support::{temp_db, temp_path};
use crate::openligadb::fake::standard_fake;
use crate::sync::{sync_league, League};

async fn get(app: &Router, uri: &str, if_none_match: Option<&str>) -> (StatusCode, HeaderMap, Value) {
    let mut req = Request::get(uri);
    if let Some(etag) = if_none_match {
        req = req.header(header::IF_NONE_MATCH, etag);
    }
    let resp = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let body = if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).unwrap() };
    (status, headers, body)
}

/// Synced DB (bl1 2025 + 2026 fixtures) + router over a READER pool.
async fn synced() -> (crate::db::test_support::TempDb, Router) {
    let db = temp_db("api").await;
    let league = League { shortcut: "bl1".into(), db_url: "http://fake/".into(), start_year: 2025 };
    sync_league(&db.pool, &standard_fake(), &league, Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap())
        .await
        .unwrap();
    let reader = db::connect_reader(db.path_str()).unwrap();
    (db, router(reader))
}

#[tokio::test]
async fn missing_database_file_gives_503_and_health_200() {
    let path = temp_path("api-missing");
    let app = router(db::connect_reader(path.to_str().unwrap()).unwrap());
    let (s, _, _) = get(&app, "/health", None).await;
    assert_eq!(s, StatusCode::OK);
    let (s, h, body) = get(&app, "/api/countries", None).await;
    assert_eq!(s, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"], "not synced yet");
    assert_eq!(h[header::CACHE_CONTROL], "no-store");
    assert!(!path.exists(), "api must never create the database file");
}

#[tokio::test]
async fn empty_schema_and_empty_data_give_503() {
    // File exists, no tables.
    let path = temp_path("api-noschema");
    std::fs::write(&path, b"").unwrap();
    let app = router(db::connect_reader(path.to_str().unwrap()).unwrap());
    assert_eq!(get(&app, "/api/countries", None).await.0, StatusCode::SERVICE_UNAVAILABLE);
    let _ = std::fs::remove_file(&path);

    // Migrated + seeded, but nothing synced.
    let db = temp_db("api-nodata").await;
    let app = router(db::connect_reader(db.path_str()).unwrap());
    assert_eq!(get(&app, "/api/countries", None).await.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(get(&app, "/api/tables/de/bl1/2025", None).await.0, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn reader_cannot_write() {
    let (db, _app) = synced().await;
    let reader = db::connect_reader(db.path_str()).unwrap();
    let err = sqlx::query("DELETE FROM seasons").execute(&reader).await.unwrap_err();
    assert!(err.to_string().contains("readonly") || err.to_string().contains("read-only"), "{err}");
}

#[tokio::test]
async fn list_endpoints() {
    let (_db, app) = synced().await;

    let (s, h, body) = get(&app, "/api/countries", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, json!([{ "code": "de", "name": "Deutschland" }]));
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=60");

    let (_, _, body) = get(&app, "/api/leagues/de", None).await;
    let names: Vec<&str> = body.as_array().unwrap().iter().map(|l| l["shortcut"].as_str().unwrap()).collect();
    assert_eq!(names, ["bl1", "bl2", "bl3"]);
    assert_eq!(body[0]["name"], "1. Bundesliga");
    assert_eq!(body[0]["topLeague"], true);

    let (_, h, body) = get(&app, "/api/seasons/de/bl1", None).await;
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=60");
    let seasons = body.as_array().unwrap();
    assert_eq!(seasons.len(), 2);
    assert_eq!(seasons[0]["season"], 2025);
    assert_eq!(seasons[0]["isComplete"], true);
    assert_eq!(seasons[1]["isStarted"], true);
    assert_eq!(seasons[1]["isComplete"], false);
    assert_eq!(seasons[1]["dataIncomplete"], false);
    assert_eq!(seasons[1]["matchdayCount"], 34);
    assert_eq!(seasons[0]["lastFinishedMatchday"], 34);
    assert!(seasons[1]["lastFinishedMatchday"].as_i64().unwrap() >= 12);

    let (_, _, body) = get(&app, "/api/status/de/bl1", None).await;
    assert_eq!(body["currentSeason"], 2026);
    assert_eq!(body["currentMatchday"], 13);
    assert_eq!(body["isComplete"], false);

    // A league without data yet still answers (empty list, unknown state).
    let (s, _, body) = get(&app, "/api/seasons/de/bl2", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, json!([]));
}

#[tokio::test]
async fn teams_endpoint() {
    let (_db, app) = synced().await;
    let (s, h, body) = get(&app, "/api/teams/de", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=60");
    let teams = body.as_array().unwrap();
    let names: Vec<&str> = teams.iter().map(|t| t["name"].as_str().unwrap()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(names, sorted, "sorted by name, one entry per name");
    // Union of the 2025 and 2026 bl1 teams, more than one season's 18.
    assert!(teams.len() > 18, "{}", teams.len());

    let bayern = teams.iter().find(|t| t["name"] == "FC Bayern München").unwrap();
    assert_eq!(bayern["shortName"], "Bayern");
    assert_eq!(bayern["league"], "bl1");
    assert_eq!(bayern["leagueName"], "1. Bundesliga");
    assert_eq!(bayern["season"], 2026, "most recent season");
    assert!(bayern["teamId"].is_i64());
}

#[tokio::test]
async fn team_detail_endpoint() {
    let (_db, app) = synced().await;
    let (_, _, list) = get(&app, "/api/teams/de", None).await;
    let bayern = list.as_array().unwrap().iter().find(|t| t["name"] == "FC Bayern München").unwrap();
    let id = bayern["teamId"].as_i64().unwrap();

    let (s, h, body) = get(&app, &format!("/api/teams/de/{id}"), None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=60");
    assert_eq!(body["team"]["teamId"], id);
    assert_eq!(body["team"]["name"], "FC Bayern München");

    // Seasons newest first, each the latest table row.
    let seasons = body["seasons"].as_array().unwrap();
    assert_eq!(seasons.iter().map(|s| s["season"].as_i64().unwrap()).collect::<Vec<_>>(), [2026, 2025]);
    let s2025 = &seasons[1];
    assert_eq!(s2025["league"], "bl1");
    assert_eq!(s2025["leagueName"], "1. Bundesliga");
    assert_eq!(s2025["teamCount"], 18);
    assert_eq!(s2025["played"], 34);
    assert_eq!(
        s2025["won"].as_i64().unwrap() + s2025["drawn"].as_i64().unwrap() + s2025["lost"].as_i64().unwrap(),
        34
    );

    // One position per matchday of both seasons.
    assert_eq!(body["matchdays"].as_array().unwrap().len(), 34 * 2);

    // Matches agree with the final table row of 2025.
    let matches: Vec<&Value> =
        body["matches"].as_array().unwrap().iter().filter(|m| m["season"] == 2025).collect();
    assert_eq!(matches.len(), 34);
    assert_eq!(matches.iter().filter(|m| m["home"] == true).count(), 17);
    let gf: i64 = matches.iter().map(|m| m["goalsFor"].as_i64().unwrap()).sum();
    let ga: i64 = matches.iter().map(|m| m["goalsAgainst"].as_i64().unwrap()).sum();
    assert_eq!(gf, s2025["goalsFor"].as_i64().unwrap());
    assert_eq!(ga, s2025["goalsAgainst"].as_i64().unwrap());
    assert!(matches.iter().all(|m| m["opponentId"] != id && m["opponentName"].is_string()));

    for uri in ["/api/teams/de/999999", "/api/teams/de/abc", &format!("/api/teams/xx/{id}")] {
        assert_eq!(get(&app, uri, None).await.0, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn table_endpoints() {
    let (_db, app) = synced().await;

    let (s, h, body) = get(&app, "/api/tables/de/bl1/2025", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=86400", "complete season");
    assert_eq!(body["matchday"], 34);
    assert_eq!(body["matchdayIsFinished"], true);
    assert_eq!(body["season"]["isComplete"], true);
    assert_eq!(body["currentMatchday"], Value::Null, "league_state points at 2026");
    let table = body["table"].as_array().unwrap();
    assert_eq!(table.len(), 18);
    assert_eq!(table[0]["position"], 1);
    assert_eq!(table[0]["played"], 34);
    let gd = table[0]["goalsFor"].as_i64().unwrap() - table[0]["goalsAgainst"].as_i64().unwrap();
    assert_eq!(table[0]["goalDifference"], gd);
    assert!(table[0]["teamName"].is_string());

    let (s, h, body) = get(&app, "/api/tables/de/bl1/2026/1", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h[header::CACHE_CONTROL], "public, max-age=60", "running season");
    assert_eq!(body["matchday"], 1);
    assert_eq!(body["currentMatchday"], 13);
    assert_eq!(body["table"][0]["positionChange"], Value::Null);
    assert_eq!(body["table"][0]["form"].as_str().unwrap().len(), 1);
}

#[tokio::test]
async fn not_found_cases() {
    let (_db, app) = synced().await;
    for uri in [
        "/api/leagues/xx",
        "/api/seasons/de/bl9",
        "/api/seasons/xx/bl1",
        "/api/teams/xx",
        "/api/status/de/bl9",
        "/api/tables/de/bl1/1999",
        "/api/tables/de/bl1/abc",
        "/api/tables/de/bl1/2025/0",
        "/api/tables/de/bl1/2025/35",
        "/api/tables/de/bl1/2025/x",
        "/api/nope",
    ] {
        let (s, h, body) = get(&app, uri, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{uri}");
        assert!(body["error"].is_string(), "{uri}");
        assert_eq!(h[header::CACHE_CONTROL], "no-store", "{uri}");
    }
}

#[tokio::test]
async fn etag_revalidation() {
    let (_db, app) = synced().await;
    let (_, h, _) = get(&app, "/api/tables/de/bl1/2025/10", None).await;
    let etag = h[header::ETAG].to_str().unwrap().to_string();
    let (s, h2, body) = get(&app, "/api/tables/de/bl1/2025/10", Some(&etag)).await;
    assert_eq!(s, StatusCode::NOT_MODIFIED);
    assert_eq!(body, Value::Null);
    assert_eq!(h2[header::ETAG], etag.as_str());
    let (s, _, _) = get(&app, "/api/tables/de/bl1/2025/10", Some("\"other\"")).await;
    assert_eq!(s, StatusCode::OK);
}
