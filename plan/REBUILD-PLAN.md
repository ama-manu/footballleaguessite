# Rebuild Plan — Rust + Axum Backend, Docker Compose Deployment

Status: PLAN ONLY — nothing is being built yet.
Date: 2026-12-10
Rev 2: deployment changed to Docker Compose — one container per part (sync,
api, web) sharing a SQLite database via a named volume. Supersedes Rev 1's
single all-in-one binary / systemd target. Existing Next.js app stays running
until cutover (it lives on `nextjsdev`; `remake-01` has no `src/`).

## Branch policy (Rev 2)

`remake-01` is the ONLY active branch. Everything else is legacy from the
old Next.js app and is IGNORED for the rebuild: do not merge from it, build
from it, or deploy from it.

Legacy branches (local and/or remote):

    main, nextjsdev, dev, frontend-only, create-header-bar,
    28-header-bar-styling, 28-header-bar-styling-secondtry,
    32-styling-setup, reduce-data-size,
    stay-on-last-season-until-new-one-starts

They are kept only as historical reference. Everything needed from them
(league config, API connection logic, processData calculation rules) has
already been extracted into the plan/ documents — the rebuild does not
depend on them. Do NOT delete them before cutover: they are the fallback
if the remake stalls, and they hold the old app's history.

Note: git has no mechanism to "ignore" branches (no .gitignore equivalent) —
this policy is documentary. Actually removing the legacy branches (delete
local + remote, or archive on GitHub) is a separate, explicit decision to
be made at or after cutover.

## 1. Architecture

Docker Compose stack; one service per part, sharing a SQLite database on a
named volume:

1. **sync** container — runs the Rust binary's `sync` subcommand: periodically
   pulls OpenLigaDB, stores raw data in SQLite, recomputes league tables when
   data changed. The ONLY writer to the database.
2. **api** container — runs the same binary's `serve` subcommand: REST/JSON
   endpoints over the computed tables. Read-only DB access.
3. **web** container — nginx serving the built Vite/React SPA (SPA fallback to
   index.html) and reverse-proxying `/api` to the api container over the
   compose network, so the browser talks same-origin and no CORS is involved.

One Rust binary, two subcommands (`sync`, `serve`) — built once into one
image, run as two services with different commands.

Database: SQLite via sqlx 0.9.x on a shared named Docker volume (`league-data`,
mounted at `/data`), mounted read-write into both sync and api. Data is tiny
(~20k matches total across all configured seasons; a full-season recompute is
milliseconds), so no server DB is needed. SQLite in WAL mode with a
`busy_timeout` correctly handles one writer + many readers; the `-wal`/`-shm`
files live in the same volume. Postgres remains a drop-in swap later if that
changes — it would then become a fourth container.

Why separate containers instead of the original single all-in-one binary:
independent restarts and redeploys (e.g. ship an API change without touching
sync), clear failure domains, and each part can be scaled and watched on its
own.

Frontend: decoupled, consumes the API only. Default: Vite + React SPA served
by nginx. Alternative if SEO matters: keep Next.js as a separate app that only
consumes the API — it would then also become its own container.

## 2. Suggested repo layout (pending decision)

    backend/                 Rust workspace
      Cargo.toml
      src/main.rs            CLI entry: subcommands `sync` and `serve`
      src/api/               handlers
      src/sync/              fetch + scheduling + change detection
      src/calc/              port of processData (pure functions)
      src/db/                sqlx schema + migrations
      src/config.rs          env-based config (DATABASE_PATH, SYNC_INTERVAL,
                             LISTEN_ADDR)
      Dockerfile             multi-stage build of the binary
      tests/fixtures/        captured OpenLigaDB JSON
    web/                     frontend app
      Dockerfile             node build stage -> nginx:alpine runtime
      nginx.conf             SPA fallback + /api reverse proxy
    docker-compose.yml       repo root: the three services + shared volume
    src/                     old Next.js app — lives on `nextjsdev`, not on
                             remake-01; untouched until cutover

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

Stored at `DATABASE_PATH` (compose: `/data/leagues.db` on the shared volume).
On connect: `PRAGMA journal_mode = WAL` and a `busy_timeout` (e.g. 5s).
sync opens read-write; api enforces read-only at the application level
(e.g. `PRAGMA query_only = ON`). Note: BOTH containers mount the volume
read-write — SQLite readers still need write access to the `-shm`/`-wal`
files, so a read-only bind mount would break WAL readers.

## 4. Sync worker

- Runs as its own container (`sync` service). tokio background task, fixed
  interval for now (e.g. 15 min), configurable via `SYNC_INTERVAL` env var.
- Per league:
  - GET getcurrentgroup/{shortcut} -> current matchday number + finished flag
  - Enumerate seasons: config.start_year .. current season, with the August
    rule (month >= 8 -> current season else previous)
  - GET getmatchdata/{shortcut}/{season}; compare lastUpdateDateTime against
    sync_state; on change or first run: upsert matches/results/goals, mark
    season dirty
- On dirty season: recompute the WHOLE season in one transaction. ~306
  matches, 34 chained table snapshots — sub-millisecond. Simpler than
  incremental recompute and always correct; a crash mid-recompute rolls back
  instead of corrupting tables.
- First run seeds everything.
- Being the sole writer, it never contends with other writers; readers never
  block it (WAL).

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

    GET /health                                       liveness probe
    GET /api/countries
    GET /api/leagues/{country}
    GET /api/seasons/{country}/{league}
    GET /api/tables/{country}/{league}/{season}                 latest table
    GET /api/tables/{country}/{league}/{season}/{matchday}      table + meta
    GET /api/status/{country}/{league}                          current matchday, isComplete

Table responses include season meta: current matchday, isComplete, lastUpdate.

Runs as its own container (`api` service) listening on `LISTEN_ADDR`
(compose: `0.0.0.0:8080`). Not published to the host — only web reaches it
over the compose network.

Startup order: the api container may come up before the first sync has seeded
the DB. Until data exists, list endpoints return 503 with a clear JSON error
("not synced yet") instead of 404s; compose gates `web` on api being healthy.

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
- API calls use relative `/api/...` paths — nginx proxies them to the api
  container, so everything is same-origin and no CORS config is needed.
- Containerized: multi-stage Dockerfile (node build stage -> nginx:alpine);
  nginx serves `dist/` with SPA fallback and proxies `/api/` to `api:8080`.

## 8. Dependencies (indicative)

Rust (unchanged):

    axum 0.8.9, tokio, tower-http, sqlx 0.9.1 (sqlite), reqwest (json),
    serde/serde_json, thiserror, tracing + tracing-subscriber, chrono

Container images: `rust:slim` builder + `debian-slim` runtime (sync & api —
kept slim-but-usable rather than distroless so the healthcheck can use curl),
`node:slim` builder + `nginx:alpine` (web). Containerization itself adds no
new Rust dependencies.

## 9. Testing

- Golden-file tests: capture real OpenLigaDB responses into tests/fixtures/.
- Port the TS processData; freeze expected tables (generated from the current
  TS implementation or hand-checked) as golden files and diff against the
  Rust output.
- Unit tests: sort tie-breaks, position change, "Spieltag" group exclusion,
  isComplete rule, season boundary.
- Integration test: server against a seeded test DB, hit all endpoints.
- Compose smoke test: `docker compose up` against a fixture DB, then hit all
  endpoints through web's published port.

## 10. Open decisions (defaults proposed — change any and the plan adjusts)

1. Database: SQLite on the shared volume (default, unchanged by Docker) vs
   Postgres as a fourth container. WAL-mode SQLite handles the writer/reader
   split correctly; Postgres only becomes interesting at multi-writer or
   multi-host scale.
2. Code location: new backend/ + web/ folders in this repo (default), vs a
   brand-new repo, vs in-place replacement of src/.
3. Frontend: Vite SPA in the nginx container (default) vs keeping Next.js as
   a separate API-consuming container.
4. Deployment: RESOLVED — Docker Compose, one container per part (this
   revision). Remaining sub-decisions: compose file location (repo root
   proposed), .env file for config values, image strategy (build locally via
   `docker compose build` vs push prebuilt images).
5. Sync interval default: 15 min (now a `SYNC_INTERVAL` env var, not code).

## 11. Milestones

M1  Crate skeleton with `sync`/`serve` subcommands, env-based config, SQLite
    schema + migrations, league seeding; Dockerfile for the binary
M2  Fetcher + parser + calculation port with golden tests (no server yet)
M3  Sync worker: scheduling, change detection, recompute
M4  API endpoints + caching + error handling + /health
M5  Frontend SPA, web container (nginx), docker-compose.yml wiring
    sync/api/web + shared volume
M6  First full sync of all 3 leagues through the compose stack, verify against
    the current live site, deploy + cutover

M2 is the risky part (business logic) and comes early. Each milestone is
independently testable.

## 12. Compose sketch

    # docker-compose.yml (sketch, repo root)
    services:
      sync:
        build: ./backend
        command: ["sync"]
        environment:
          DATABASE_PATH: /data/leagues.db
          SYNC_INTERVAL: "900"
        volumes:
          - league-data:/data
        restart: unless-stopped

      api:
        build: ./backend
        command: ["serve"]
        environment:
          DATABASE_PATH: /data/leagues.db
          LISTEN_ADDR: "0.0.0.0:8080"
        volumes:
          - league-data:/data        # rw: WAL readers need shm/wal write access
        healthcheck:
          test: ["CMD", "curl", "-f", "http://localhost:8080/health"]
          interval: 30s
          timeout: 3s
          retries: 3
        restart: unless-stopped

      web:
        build: ./web
        ports:
          - "8080:80"                # public entry point; api stays internal
        depends_on:
          api:
            condition: service_healthy
        restart: unless-stopped

    volumes:
      league-data:

Notes: sync and api share one image (`./backend`), differing only in command
and env. If distroless is preferred later, the healthcheck can call a hidden
`healthcheck` subcommand on the binary instead of curl.