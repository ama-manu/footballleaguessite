# Rebuild Plan — Rust + Axum Backend

Status: PLAN ONLY — nothing is being built yet.
Date: 2026-12-10
Supersedes: nothing; existing Next.js app stays running until cutover.

## 1. Architecture

One Rust binary (axum 0.8.x) doing three jobs:

1. Sync worker — periodically pulls OpenLigaDB, stores raw data in SQLite,
   recomputes league tables when data changed.
2. Read API — REST/JSON endpoints over the computed tables.
3. Static file server — serves the built frontend (SPA fallback to index.html).

Database: SQLite via sqlx 0.9.x. Data is tiny (~20k matches total across all
configured seasons; a full-season recompute is milliseconds), so no server DB
needed. Postgres is a drop-in later if that changes.

Frontend: decoupled, consumes the API only. Default: Vite + React SPA whose
build output is served by the same binary. Alternative if SEO matters: keep
Next.js as a separate app that only consumes the API.

## 2. Suggested repo layout (pending decision)

    backend/                 Rust workspace
      Cargo.toml
      src/main.rs            axum server + static serving
      src/api/               handlers
      src/sync/              fetch + scheduling + change detection
      src/calc/              port of processData (pure functions)
      src/db/                sqlx schema + migrations
      src/config.rs          leagues config, sync interval, db path
      tests/fixtures/        captured OpenLigaDB JSON
    web/                     frontend app
    src/                     old Next.js app — untouched until cutover

## 3. Data model (SQLite)

    leagues        country_code, country_name, shortcut, db_url, size,
                   start_year, ucl, uel, uecl, up, relup, reldown, down,
                   logo_url, wordmark_url
                   -- seeded from current src/lib/leagues.tsx
    teams          team_id PK, name, short_name, icon_url
    matches        match_id PK, league, season, matchday, match_date,
                   team1_id, team2_id, finished, location, viewers,
                   last_update
    match_results  result_id PK, match_id, result_order_id, result_type_id,
                   points_team1, points_team2
    goals          goal_id PK, match_id, goal_getter_id
    matchday_tables  (league, season, matchday) + position, team_id, played,
                   won, drawn, lost, goals_for, goals_against, points, form
                   -- materialized snapshot; this is exactly what the API
                      returns, no computation at request time
    sync_state     league, season, last_update, synced_at

## 4. Sync worker

- tokio background task, fixed interval for now (e.g. 15 min), configurable.
- Per league:
  - GET getcurrentgroup/{shortcut} -> current matchday number + finished flag
  - Enumerate seasons: config.start_year .. current season, with the August
    rule (month >= 8 -> current season else previous)
  - GET getmatchdata/{shortcut}/{season}; compare lastUpdateDateTime against
    sync_state; on change or first run: upsert matches/results/goals, mark
    season dirty
- On dirty season: recompute the WHOLE season in one transaction. ~306
  matches, 34 chained table snapshots — sub-millisecond. Simpler than
  incremental recompute and always correct.
- First run seeds everything.

## 5. Calculation engine (port of processData)

Pure functions, heavily unit tested. Pipeline kept identical:

    filter groups whose name contains "Spieltag"   (drops relegation playoffs)
    map raw match JSON to typed struct
    group by matchday 1..N
    chain: table[N] = table[N-1] + matchday-N deltas

Table rules (unchanged from current behavior):
- played/won/drawn/lost from goals where goalGetterId is the team's id
- points: win 3, draw 1
- winner from the result with resultTypeId 1 ("Endergebnis")
- sort: points desc, goal difference desc, goals for desc, name asc
  (name with leading "1. "-style prefix stripped)
- position change: previous position - current position; null in table 1

Bugs fixed during the port (decisions, documented here so they are not
silently re-introduced):
1. Winner and goals currently come from two different result lookups
   ("Endergebnis" vs highest resultOrderId). Single source: prefer
   resultTypeId 1, fall back to highest resultOrderId, warn if neither.
2. Do not increment played for a finished match that has no resolvable
   result.
3. A team missing from the previous table is currently dropped by the merge.
   Keep it with zeroed stats instead.
4. getCurrentMatchday currently lets errors crash the request handler.
   Return None on 404/empty; API reports matchday null and isComplete false.

## 6. API (read-only JSON)

    GET /api/countries
    GET /api/leagues/{country}
    GET /api/seasons/{country}/{league}
    GET /api/tables/{country}/{league}/{season}                 latest table
    GET /api/tables/{country}/{league}/{season}/{matchday}      table + meta
    GET /api/status/{country}/{league}                          current matchday, isComplete

Table responses include season meta: current matchday, isComplete, lastUpdate.

Caching: ETag on every response. Cache-Control immutable/max-age long for
past seasons, ~60s for the current season. No auth (public data).
Errors: thiserror-based, consistent JSON error body, proper 404s for unknown
league/season/matchday.

## 7. Frontend

- Vite + React + TypeScript.
- Reuse existing SCSS variables/mixins and the TanStack table component.
- Data fetching with SWR (same dependency the current app already has).
- Routes: "/" league list, "/[country]/[league]" with season + matchday
  dropdowns.
- Build output served by the Rust binary (tower-http ServeDir + SPA fallback).

## 8. Dependencies (indicative)

    axum 0.8.9, tokio, tower-http, sqlx 0.9.1 (sqlite), reqwest (json),
    serde/serde_json, thiserror, tracing + tracing-subscriber, chrono

## 9. Testing

- Golden-file tests: capture real OpenLigaDB responses into tests/fixtures/.
- Port the TS processData; freeze expected tables (generated from the current
  TS implementation or hand-checked) as golden files and diff against the
  Rust output.
- Unit tests: sort tie-breaks, position change, "Spieltag" group exclusion,
  isComplete rule, season boundary.
- Integration test: server against a seeded test DB, hit all endpoints.

## 10. Open decisions (defaults proposed — change any and the plan adjusts)

1. Database: SQLite (default) vs Postgres
2. Code location: new backend/ + web/ folders in this repo (default),
   vs a brand-new repo, vs in-place replacement of src/
3. Frontend: Vite SPA served by the same binary (default) vs keeping Next.js
   as a separate API consumer
4. Deployment target: single binary under systemd vs Docker
5. Sync interval default

## 11. Milestones

M1  Crate skeleton, config, SQLite schema + migrations, league seeding
M2  Fetcher + parser + calculation port with golden tests (no server yet)
M3  Sync worker: scheduling, change detection, recompute
M4  API endpoints + caching + error handling
M5  Frontend SPA + static serving from the binary
M6  First full sync of all 3 leagues, verify against the current live site,
    deploy + cutover

M2 is the risky part (business logic) and comes early. Each milestone is
independently testable.
