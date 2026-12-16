-- Schema per REBUILD-PLAN §3 after the 2026-12-16 plan reviews (§13).
--
-- All raw match data and every derived table are fully reproducible from
-- OpenLigaDB, and M1 never wrote any of them (the fetch loop starts in M3),
-- so the raw/derived tables are dropped and recreated instead of altered
-- column by column. `leagues` and `teams` are kept.

DROP TABLE IF EXISTS sync_state;
DROP TABLE IF EXISTS matchday_tables;
DROP TABLE IF EXISTS goals;
DROP TABLE IF EXISTS match_results;
DROP TABLE IF EXISTS matches;

-- Per-season team snapshot (names of that season; display + calc name
-- tie-break use these).
CREATE TABLE season_teams (
    league     TEXT    NOT NULL,
    season     INTEGER NOT NULL,
    team_id    INTEGER NOT NULL REFERENCES teams(team_id),
    name       TEXT    NOT NULL,
    short_name TEXT,
    icon_url   TEXT,
    PRIMARY KEY (league, season, team_id)
);

-- ALL matches incl. relegation playoffs; calc applies the "Spieltag" filter.
CREATE TABLE matches (
    match_id       INTEGER PRIMARY KEY,
    league         TEXT    NOT NULL,
    season         INTEGER NOT NULL,
    matchday       INTEGER NOT NULL,          -- group.groupOrderID
    group_id       INTEGER NOT NULL,          -- group.groupID (getcurrentgroup lookup)
    group_name     TEXT    NOT NULL,
    match_date_utc TEXT,                      -- matchDateTimeUTC
    team1_id       INTEGER NOT NULL REFERENCES teams(team_id),
    team2_id       INTEGER NOT NULL REFERENCES teams(team_id),
    finished       INTEGER NOT NULL,
    location       TEXT,
    viewers        INTEGER,
    last_update    TEXT
);

CREATE TABLE match_results (
    result_id       INTEGER PRIMARY KEY,
    match_id        INTEGER NOT NULL REFERENCES matches(match_id),
    result_order_id INTEGER NOT NULL,
    result_type_id  INTEGER NOT NULL,
    result_name     TEXT    NOT NULL,         -- "Endergebnis" = final score
    points_team1    INTEGER NOT NULL,
    points_team2    INTEGER NOT NULL
);

-- Raw storage only; calc does not use goals.
CREATE TABLE goals (
    goal_id        INTEGER PRIMARY KEY,
    match_id       INTEGER NOT NULL REFERENCES matches(match_id),
    goal_getter_id INTEGER NOT NULL,
    score_team1    INTEGER,                   -- null in some old records
    score_team2    INTEGER,
    match_minute   INTEGER
);

CREATE TABLE matchday_tables (
    league          TEXT    NOT NULL,
    season          INTEGER NOT NULL,
    matchday        INTEGER NOT NULL,
    team_id         INTEGER NOT NULL REFERENCES teams(team_id),
    position        INTEGER NOT NULL,
    position_change INTEGER,                  -- prev - current; NULL on md 1 / absent before
    played          INTEGER NOT NULL,
    won             INTEGER NOT NULL,
    drawn           INTEGER NOT NULL,
    lost            INTEGER NOT NULL,
    goals_for       INTEGER NOT NULL,
    goals_against   INTEGER NOT NULL,
    points          INTEGER NOT NULL,
    form            TEXT    NOT NULL,         -- last 5, oldest first, e.g. "WWDLW"
    PRIMARY KEY (league, season, matchday, team_id)
);

CREATE TABLE matchdays (
    league      TEXT    NOT NULL,
    season      INTEGER NOT NULL,
    matchday    INTEGER NOT NULL,
    is_finished INTEGER NOT NULL,
    PRIMARY KEY (league, season, matchday)
);

CREATE TABLE seasons (
    league          TEXT    NOT NULL,
    season          INTEGER NOT NULL,
    is_started      INTEGER NOT NULL,
    is_complete     INTEGER NOT NULL,
    data_incomplete INTEGER NOT NULL,
    missing_results INTEGER NOT NULL,         -- a finished match has no "Endergebnis"
    matchday_count  INTEGER NOT NULL,
    content_hash    TEXT    NOT NULL,
    calc_version    INTEGER NOT NULL,
    last_update     TEXT,                     -- max lastUpdateDateTime (display only)
    synced_at       TEXT    NOT NULL,         -- last successful replace
    checked_at      TEXT    NOT NULL,         -- last fetch attempt (poll schedule)
    PRIMARY KEY (league, season)
);

CREATE TABLE league_state (
    league           TEXT PRIMARY KEY,
    current_season   INTEGER,
    current_matchday INTEGER,
    fetched_at       TEXT NOT NULL
);

CREATE INDEX idx_matches_league_season    ON matches(league, season);
CREATE INDEX idx_matches_group            ON matches(league, group_id);
CREATE INDEX idx_match_results_match      ON match_results(match_id);
CREATE INDEX idx_goals_match              ON goals(match_id);
CREATE INDEX idx_matchday_tables_lookup   ON matchday_tables(league, season, matchday);
