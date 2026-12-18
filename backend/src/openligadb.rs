//! OpenLigaDB wire format + HTTP client (REBUILD-PLAN §4).
//!
//! Only the fields the rebuild stores are modelled; serde ignores the rest.
//! Nullable fields are `Option` / `#[serde(default)]` because older seasons
//! leave many of them null (verified on bl1 2003/2008 fixtures).

use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawMatch {
    #[serde(rename = "matchID")]
    pub match_id: i64,
    #[serde(rename = "matchDateTimeUTC")]
    pub match_date_time_utc: Option<String>,
    pub group: RawGroup,
    pub team1: RawTeam,
    pub team2: RawTeam,
    pub last_update_date_time: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub match_is_finished: bool,
    #[serde(default, deserialize_with = "null_as_default")]
    pub match_results: Vec<RawResult>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub goals: Vec<RawGoal>,
    pub location: Option<RawLocation>,
    pub number_of_viewers: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawGroup {
    #[serde(rename = "groupName", default, deserialize_with = "null_as_default")]
    pub group_name: String,
    #[serde(rename = "groupOrderID")]
    pub group_order_id: i64,
    #[serde(rename = "groupID")]
    pub group_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawTeam {
    pub team_id: i64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub team_name: String,
    pub short_name: Option<String>,
    pub team_icon_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawResult {
    #[serde(rename = "resultID")]
    pub result_id: i64,
    #[serde(rename = "resultName", default, deserialize_with = "null_as_default")]
    pub result_name: String,
    /// None only in broken records; such results are dropped by `clean`.
    #[serde(rename = "pointsTeam1")]
    pub points_team1: Option<i64>,
    #[serde(rename = "pointsTeam2")]
    pub points_team2: Option<i64>,
    #[serde(rename = "resultOrderID", default, deserialize_with = "null_as_default")]
    pub result_order_id: i64,
    #[serde(rename = "resultTypeID", default, deserialize_with = "null_as_default")]
    pub result_type_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawGoal {
    #[serde(rename = "goalID")]
    pub goal_id: i64,
    /// Running score as delivered; null in some old records (bl1 2010).
    #[serde(rename = "scoreTeam1", default)]
    pub score_team1: Option<i64>,
    #[serde(rename = "scoreTeam2", default)]
    pub score_team2: Option<i64>,
    #[serde(rename = "matchMinute", default)]
    pub match_minute: Option<i64>,
    #[serde(rename = "goalGetterID", default, deserialize_with = "null_as_default")]
    pub goal_getter_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawLocation {
    pub location_city: Option<String>,
    pub location_stadium: Option<String>,
}

impl RawLocation {
    /// "Stadium, City" (either part may be missing).
    pub fn display(&self) -> Option<String> {
        let parts: Vec<&str> = [&self.location_stadium, &self.location_city]
            .into_iter()
            .filter_map(|p| p.as_deref())
            .filter(|p| !p.is_empty())
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// getcurrentgroup response.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct CurrentGroup {
    #[serde(rename = "groupName", default)]
    pub group_name: String,
    #[serde(rename = "groupOrderID")]
    pub group_order_id: i64,
    #[serde(rename = "groupID")]
    pub group_id: i64,
}

impl RawMatch {
    pub fn to_calc(&self) -> crate::calc::CalcMatch {
        crate::calc::CalcMatch {
            matchday: self.group.group_order_id,
            group_name: self.group.group_name.clone(),
            team1_id: self.team1.team_id,
            team2_id: self.team2.team_id,
            finished: self.match_is_finished,
            results: self
                .match_results
                .iter()
                .filter_map(|r| {
                    Some(crate::calc::CalcResult {
                        name: r.result_name.clone(),
                        points_team1: r.points_team1?,
                        points_team2: r.points_team2?,
                    })
                })
                .collect(),
        }
    }
}

/// Per-season team snapshot: for each team, the values from its LAST
/// appearance in the response (latest data wins if OpenLigaDB renamed a team
/// mid-season). Sorted by team_id for deterministic inserts.
pub fn season_teams(matches: &[RawMatch]) -> Vec<RawTeam> {
    let mut map = std::collections::BTreeMap::new();
    for m in matches {
        for t in [&m.team1, &m.team2] {
            map.insert(t.team_id, t.clone());
        }
    }
    map.into_values().collect()
}

fn null_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Parse a getmatchdata body and drop records that are unusable:
/// - matches with a team id 0 or the same team on both sides (bl3 2022 has
///   a "0 vs 0" match with null names; kept, it would add a nameless team
///   to every table),
/// - results without points.
pub fn parse_matches(body: &[u8]) -> Result<Vec<RawMatch>, serde_json::Error> {
    let mut matches: Vec<RawMatch> = serde_json::from_slice(body)?;
    for m in &mut matches {
        for t in [&mut m.team1, &mut m.team2] {
            if let Some(club) = merged_club(t.team_id) {
                t.team_id = club.team_id;
                t.team_name = club.name.to_string();
            }
        }
    }
    matches.retain(|m| {
        let valid = m.team1.team_id != 0 && m.team2.team_id != 0 && m.team1.team_id != m.team2.team_id;
        if !valid {
            tracing::warn!(
                "dropping invalid match {} ({} vs {})",
                m.match_id,
                m.team1.team_id,
                m.team2.team_id
            );
        }
        valid
    });
    for m in &mut matches {
        m.match_results.retain(|r| r.points_team1.is_some() && r.points_team2.is_some());
    }
    Ok(matches)
}

/// A club that OpenLigaDB lists under a second team id in some seasons
/// (sometimes with a different name). Both ids are stored as `team_id`,
/// under `name`.
pub struct MergedClub {
    pub name: &'static str,
    pub team_id: i64,
    pub duplicate_id: i64,
}

pub const MERGED_CLUBS: &[MergedClub] = &[
    MergedClub { name: "Borussia Dortmund II", team_id: 187, duplicate_id: 1714 },
    MergedClub { name: "Erzgebirge Aue", team_id: 66, duplicate_id: 1067 }, // "FC Erzgebirge Aue"
    MergedClub { name: "FC Rot-Weiß Erfurt", team_id: 176, duplicate_id: 2111 }, // "Rot-Weiß Erfurt"
    MergedClub { name: "Fortuna Köln", team_id: 1718, duplicate_id: 1730 }, // "SC Fortuna Köln"
    MergedClub { name: "TSG Hoffenheim", team_id: 175, duplicate_id: 123 }, // "TSG 1899 Hoffenheim"
    MergedClub { name: "Würzburger Kickers", team_id: 398, duplicate_id: 4437 },
];

/// The club whose duplicate id this is, if any.
pub fn merged_club(team_id: i64) -> Option<&'static MergedClub> {
    MERGED_CLUBS.iter().find(|c| c.duplicate_id == team_id)
}

/// Lenient: anything that is not a well-formed group (404 problem JSON,
/// empty body, `null`) -> None (bug fix #4).
pub fn parse_current_group(body: &[u8]) -> Option<CurrentGroup> {
    serde_json::from_slice::<Option<CurrentGroup>>(body).ok().flatten()
}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("http: {0}")]
    Http(#[from] reqwest::Error),
    #[error("unexpected status {0}")]
    Status(reqwest::StatusCode),
}

/// Fetch seam so sync can be tested against fixtures without network.
pub trait Source: Send + Sync {
    /// Raw getmatchdata body (hashed for change detection before parsing).
    fn match_data(
        &self,
        db_url: &str,
        shortcut: &str,
        season: i32,
    ) -> impl std::future::Future<Output = Result<Vec<u8>, FetchError>> + Send;

    /// getcurrentgroup; Ok(None) on 404 / empty / unparsable.
    fn current_group(
        &self,
        db_url: &str,
        shortcut: &str,
    ) -> impl std::future::Future<Output = Result<Option<CurrentGroup>, FetchError>> + Send;
}

/// Minimum gap between two requests. OpenLigaDB answers 429 after ~60
/// back-to-back requests (observed 2026-12-17 on a first full sync).
const REQUEST_GAP: Duration = Duration::from_secs(1);

pub struct HttpSource {
    client: reqwest::Client,
    last_request: tokio::sync::Mutex<Option<tokio::time::Instant>>,
}

impl HttpSource {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("footballleaguessite-sync/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { client, last_request: tokio::sync::Mutex::new(None) })
    }

    async fn get(&self, url: String) -> Result<reqwest::Response, reqwest::Error> {
        let mut last = self.last_request.lock().await;
        if let Some(t) = *last {
            tokio::time::sleep_until(t + REQUEST_GAP).await;
        }
        *last = Some(tokio::time::Instant::now());
        drop(last);
        self.client.get(url).send().await
    }
}

fn url(db_url: &str, path: &str) -> String {
    format!("{}/{}", db_url.trim_end_matches('/'), path)
}

impl Source for HttpSource {
    async fn match_data(&self, db_url: &str, shortcut: &str, season: i32) -> Result<Vec<u8>, FetchError> {
        let resp = self.get(url(db_url, &format!("getmatchdata/{shortcut}/{season}"))).await?;
        if !resp.status().is_success() {
            return Err(FetchError::Status(resp.status()));
        }
        Ok(resp.bytes().await?.to_vec())
    }

    async fn current_group(&self, db_url: &str, shortcut: &str) -> Result<Option<CurrentGroup>, FetchError> {
        let resp = self.get(url(db_url, &format!("getcurrentgroup/{shortcut}"))).await?;
        if resp.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(FetchError::Status(resp.status()));
        }
        Ok(parse_current_group(&resp.bytes().await?))
    }
}

/// In-memory OpenLigaDB for sync/api tests.
#[cfg(test)]
pub mod fake {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;


    #[derive(Default)]
    pub struct Fake {
        /// (shortcut, season) -> body, or None = HTTP 500. Missing key -> `[]`.
        data: Mutex<HashMap<(String, i32), Option<Vec<u8>>>>,
        groups: Mutex<HashMap<String, Option<CurrentGroup>>>,
        fetched: Mutex<Vec<(String, i32)>>,
    }

    impl Fake {
        pub fn set(&self, sc: &str, season: i32, body: Option<Vec<u8>>) {
            self.data.lock().unwrap().insert((sc.into(), season), body);
        }
        pub fn set_group(&self, sc: &str, g: Option<CurrentGroup>) {
            self.groups.lock().unwrap().insert(sc.into(), g);
        }
        pub fn take_fetched(&self) -> Vec<(String, i32)> {
            std::mem::take(&mut self.fetched.lock().unwrap())
        }
    }

    impl Source for Fake {
        async fn match_data(&self, _db: &str, sc: &str, season: i32) -> Result<Vec<u8>, FetchError> {
            self.fetched.lock().unwrap().push((sc.into(), season));
            match self.data.lock().unwrap().get(&(sc.to_string(), season)) {
                Some(Some(b)) => Ok(b.clone()),
                Some(None) => Err(FetchError::Status(reqwest::StatusCode::INTERNAL_SERVER_ERROR)),
                None => Ok(b"[]".to_vec()),
            }
        }
        async fn current_group(&self, _db: &str, sc: &str) -> Result<Option<CurrentGroup>, FetchError> {
            Ok(self.groups.lock().unwrap().get(sc).cloned().flatten())
        }
    }

    pub fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    /// Fake with bl1 2025 + 2026 fixtures and the captured getcurrentgroup.
    pub fn standard_fake() -> Fake {
        let f = Fake::default();
        f.set("bl1", 2025, Some(fixture("matchdata_bl1_2025.json")));
        f.set("bl1", 2026, Some(fixture("matchdata_bl1_2026.json")));
        f.set_group("bl1", parse_current_group(&fixture("currentgroup_bl1.json")));
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn parses_all_matchdata_fixtures() {
        for (name, n) in [
            ("matchdata_bl1_2025.json", 306),
            ("matchdata_bl1_2026.json", 306),
            ("matchdata_bl2_2025.json", 306),
            ("matchdata_bl2_2026.json", 306),
            ("matchdata_bl3_2025.json", 380),
            ("matchdata_bl3_2026.json", 380),
            ("matchdata_bl1_2008.json", 308),
            ("matchdata_bl1_2003.json", 306),
            ("matchdata_bl1_1999.json", 0),
            ("matchdata_unknown_2025.json", 0),
        ] {
            let m = parse_matches(&fixture(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(m.len(), n, "{name}");
        }
    }

    #[test]
    fn parses_raw_fields() {
        let m = parse_matches(&fixture("matchdata_bl1_2026.json")).unwrap();
        let first = &m[0];
        assert_eq!(first.match_id, 83156);
        assert_eq!(first.group.group_order_id, 1);
        assert_eq!(first.group.group_name, "1. Spieltag");
        assert_eq!(first.match_date_time_utc.as_deref(), Some("2026-08-28T18:30:00Z"));
        assert_eq!(first.team1.team_name, "FC Bayern München");
        let end = first.match_results.iter().find(|r| r.result_name == "Endergebnis").unwrap();
        assert_eq!((end.points_team1, end.points_team2), (Some(5), Some(1)));
    }

    #[test]
    fn tolerates_nulls_and_drops_invalid_records() {
        let body = br#"[
          {"matchID": 1, "group": {"groupName": null, "groupOrderID": 4, "groupID": 9},
           "team1": {"teamId": 0, "teamName": null}, "team2": {"teamId": 0, "teamName": null},
           "matchIsFinished": false, "matchResults": [], "goals": []},
          {"matchID": 2, "group": {"groupName": "4. Spieltag", "groupOrderID": 4, "groupID": 9},
           "team1": {"teamId": 7, "teamName": null, "shortName": null, "teamIconUrl": null},
           "team2": {"teamId": 8, "teamName": "B"},
           "matchIsFinished": true, "lastUpdateDateTime": null, "location": null, "numberOfViewers": null,
           "matchResults": [
             {"resultID": 1, "resultName": "Endergebnis", "pointsTeam1": 2, "pointsTeam2": 1,
              "resultOrderID": null, "resultTypeID": null},
             {"resultID": 2, "resultName": null, "pointsTeam1": null, "pointsTeam2": null}],
           "goals": [{"goalID": 5, "scoreTeam1": null, "scoreTeam2": null, "matchMinute": null,
                      "goalGetterID": 0, "scoringTeamId": null}]}
        ]"#;
        let m = parse_matches(body).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].match_id, 2);
        assert_eq!(m[0].team1.team_name, "");
        assert_eq!(m[0].match_results.len(), 1);
        assert_eq!(m[0].goals[0].score_team1, None);
    }

    #[test]
    fn current_group_parsing() {
        assert_eq!(
            parse_current_group(&fixture("currentgroup_bl1.json")),
            Some(CurrentGroup { group_name: "13. Spieltag".into(), group_order_id: 13, group_id: 50645 })
        );
        assert_eq!(parse_current_group(&fixture("currentgroup_unknown_404.json")), None);
        assert_eq!(parse_current_group(b""), None);
        assert_eq!(parse_current_group(b"null"), None);
    }

    #[test]
    fn location_display() {
        let l = RawLocation { location_city: Some("Würzburg".into()), location_stadium: Some("AKON Arena".into()) };
        assert_eq!(l.display().as_deref(), Some("AKON Arena, Würzburg"));
        let l = RawLocation { location_city: None, location_stadium: None };
        assert_eq!(l.display(), None);
    }
}
