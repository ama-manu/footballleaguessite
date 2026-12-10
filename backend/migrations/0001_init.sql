-- Initial schema, per REBUILD-PLAN.md §3.
-- sync (the sole writer) creates/upserts everything; api reads matchday_tables
-- snapshots only (no computation at request time).

CREATE TABLE IF NOT EXISTS leagues (
    country_code  TEXT    NOT NULL,
    country_name  TEXT    NOT NULL,
    shortcut      TEXT    NOT NULL,
    db_url        TEXT    NOT NULL,
    size          INTEGER NOT NULL,
    start_year    INTEGER NOT NULL,
    ucl           INTEGER NOT NULL,
    uel           INTEGER NOT NULL,
    uecl          INTEGER NOT NULL,
    up            INTEGER NOT NULL,
    relup         INTEGER NOT NULL,
    reldown       INTEGER NOT NULL,
    down          INTEGER NOT NULL,
    logo_url      TEXT    NOT NULL,
    wordmark_url  TEXT    NOT NULL,
    PRIMARY KEY (country_code, shortcut)
);

CREATE TABLE IF NOT EXISTS teams (
    team_id    INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    short_name TEXT,
    icon_url   TEXT
);

CREATE TABLE IF NOT EXISTS matches (
    match_id    INTEGER PRIMARY KEY,
    league      TEXT    NOT NULL,
    season      INTEGER NOT NULL,
    matchday    INTEGER NOT NULL,
    match_date  TEXT    NOT NULL,
    team1_id    INTEGER NOT NULL REFERENCES teams(team_id),
    team2_id    INTEGER NOT NULL REFERENCES teams(team_id),
    finished    INTEGER NOT NULL DEFAULT 0,
    location    TEXT,
    viewers     INTEGER,
    last_update TEXT
);

CREATE TABLE IF NOT EXISTS match_results (
    result_id       INTEGER PRIMARY KEY,
    match_id        INTEGER NOT NULL REFERENCES matches(match_id),
    result_order_id INTEGER NOT NULL,
    result_type_id  INTEGER NOT NULL,
    points_team1    INTEGER NOT NULL,
    points_team2    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS goals (
    goal_id        INTEGER PRIMARY KEY,
    match_id       INTEGER NOT NULL REFERENCES matches(match_id),
    goal_getter_id INTEGER NOT NULL
);

-- Materialized snapshot of the standings after each matchday. This is exactly
-- what the API returns; the sync worker recomputes a whole dirty season in one
-- transaction (REBUILD-PLAN §4).
CREATE TABLE IF NOT EXISTS matchday_tables (
    league        TEXT    NOT NULL,
    season        INTEGER NOT NULL,
    matchday      INTEGER NOT NULL,
    team_id       INTEGER NOT NULL REFERENCES teams(team_id),
    position      INTEGER NOT NULL,
    played        INTEGER NOT NULL,
    won           INTEGER NOT NULL,
    drawn         INTEGER NOT NULL,
    lost          INTEGER NOT NULL,
    goals_for     INTEGER NOT NULL,
    goals_against INTEGER NOT NULL,
    points        INTEGER NOT NULL,
    form          TEXT    NOT NULL,
    PRIMARY KEY (league, season, matchday, team_id)
);

CREATE TABLE IF NOT EXISTS sync_state (
    league      TEXT    NOT NULL,
    season      INTEGER NOT NULL,
    last_update TEXT,
    synced_at   TEXT    NOT NULL,
    PRIMARY KEY (league, season)
);

CREATE INDEX IF NOT EXISTS idx_matches_league_season ON matches(league, season);
CREATE INDEX IF NOT EXISTS idx_match_results_match   ON match_results(match_id);
CREATE INDEX IF NOT EXISTS idx_goals_match           ON goals(match_id);
CREATE INDEX IF NOT EXISTS idx_matchday_tables_lookup ON matchday_tables(league, season, matchday);