-- Schema additions decided in the 2026-12-16 implementation review
-- (REBUILD-PLAN §3, "Decisions log"). 0001 is left untouched: sqlx checksums
-- applied migrations, so editing it would break existing databases.

-- League display data needed by /api/leagues/{country}
-- (API-CONNECTION-AND-LEAGUE-DATA §1: name, topLeague). Existing rows get the
-- defaults here and real values from seed_leagues() (an upsert) on sync start.
ALTER TABLE leagues ADD COLUMN name       TEXT    NOT NULL DEFAULT '';
ALTER TABLE leagues ADD COLUMN top_league INTEGER NOT NULL DEFAULT 0;

-- Raw OpenLigaDB group name (e.g. "1. Spieltag", "Relegation"). sync stores
-- ALL matches incl. relegation playoffs; the calc engine applies the
-- "Spieltag" filter (PROCESSDATA-LOGIC excludeRelegationMatches).
ALTER TABLE matches ADD COLUMN group_name TEXT NOT NULL DEFAULT '';

-- Previous position minus current position (positive = moved up), NULL on
-- matchday 1 or when the team was absent from the previous table. Legacy
-- "up"/"down"/null corresponds to the sign.
ALTER TABLE matchday_tables ADD COLUMN position_change INTEGER;
