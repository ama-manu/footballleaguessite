# Rebuild Plan — Rust + Axum Backend, Docker Compose Deployment

Status: IN PROGRESS — M1-M5 implemented on `remake-01` (2026-12-17), M6
local compose check done; deploy + cutover pending (see §13, third review).
Date: 2026-12-10 (review updates 2026-12-16 — M1 implementation review,
M2-M6 plan review and plausibility review, see §13)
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
depend on them. No code or styles are copied from them either: the frontend
(incl. the league table) is written from scratch (§7). Do NOT delete them before cutover: they are the fallback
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

## 2. Repo layout (implemented in M1)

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

    leagues        country_code, country_name, shortcut, name, top_league,
                   db_url, size, start_year, ucl, uel, uecl, up, relup,
                   reldown, down, logo_url, wordmark_url
                   -- seeded (upsert) from API-CONNECTION doc §1
    teams          team_id PK, name, short_name, icon_url
                   -- latest known values only; display uses season_teams
    season_teams   (league, season, team_id) PK, name, short_name, icon_url
                   -- per-season snapshot from that season's match data, so
                      past seasons show the names of their time; the calc
                      name tie-break uses these names too (§13, 2nd review)
    matches        match_id PK, league, season, matchday, group_id,
                   group_name, match_date_utc, team1_id, team2_id, finished,
                   location, viewers, last_update
                   -- ALL matches incl. relegation playoffs; the "Spieltag"
                      filter is applied by calc, not by sync (§13)
                   -- group_id (raw `group.groupID`) is needed to resolve
                      which season getcurrentgroup refers to (§4)
                   -- match_date_utc from `matchDateTimeUTC` (the plain
                      `matchDateTime` has no timezone)
    match_results  result_id PK, match_id, result_order_id, result_type_id,
                   result_name, points_team1, points_team2
                   -- result_name is REQUIRED: it is the only stable key for
                      the final score ("Endergebnis"), see §5
    goals          goal_id PK, match_id, goal_getter_id, score_team1,
                   score_team2, match_minute
                   -- raw storage only; calc does NOT use goals (§5).
                      goal_getter_id is a player id and may be 0. The raw
                      running score is stored as delivered; OpenLigaDB has
                      no scoring-team field, so none is derived here
    matchday_tables  (league, season, matchday) + position, position_change,
                   team_id, played, won, drawn, lost, goals_for,
                   goals_against, points, form
                   -- position_change: INTEGER, prev - current, NULL on
                      matchday 1 / team absent from previous table (§13)
                   -- materialized snapshot; this is exactly what the API
                      returns, no computation at request time
    matchdays      (league, season, matchday) PK, is_finished
                   -- per-matchday meta for the API ("table + meta")
    seasons        (league, season) PK, is_started, is_complete,
                   data_incomplete, missing_results, matchday_count,
                   content_hash,
                   calc_version, last_update, synced_at, checked_at
                   -- replaces sync_state (dropped by migration 0003).
                      is_started, is_complete and data_incomplete: see §5.
                      missing_results: a finished match has no final
                      score; kept so the league-wide flag pass can
                      re-derive data_incomplete without a recompute.
                      content_hash: change detection (§4). calc_version:
                      version of the calc code that produced the stored
                      tables, forces a recompute after calc changes (§4).
                      checked_at: last fetch attempt, drives the poll
                      schedule (§4)
    league_state   league PK, current_season, current_matchday, fetched_at
                   -- from getcurrentgroup; the matchday is stored together
                      with the season it belongs to, resolved via
                      matches.group_id (§4)

All derived values (tables, position change, is_finished, is_started,
is_complete, data_incomplete) are written by sync — in the season-recompute
transaction, plus the league-wide flag pass of §4 — and the API only reads
them.

Stored at `DATABASE_PATH` (compose: `/data/leagues.db` on the shared volume).

- sync: opens read-write with create-if-missing, runs migrations, sets
  `PRAGMA journal_mode = WAL` (persistent in the database file) and a
  `busy_timeout` (e.g. 5s).
- api: opens WITHOUT create-if-missing, never sets journal_mode (that is
  the writer's job and would itself be a write), sets `busy_timeout` and
  `PRAGMA query_only = ON`. A missing database file must not crash the
  process: connect lazily / retry and answer 503 until it exists (§6).

Note: BOTH containers mount the volume read-write — SQLite readers still
need write access to the `-shm`/`-wal` files, so a read-only bind mount
would break WAL readers. WAL across two containers works because both run
on the same host and share the shm file via mmap; the volume must stay on a
local filesystem (never NFS/SMB or other network storage).

## 4. Sync worker

- Runs as its own container (`sync` service). tokio background task, fixed
  interval for now (e.g. 15 min), configurable via `SYNC_INTERVAL` env var.
- Per league:
  - GET getcurrentgroup/{shortcut} -> `{groupName, groupOrderID, groupID}`
    only — there is NO finished flag and NO season. Store groupOrderID as
    league_state.current_matchday together with the season it belongs to
    (in July it may already point at the NEW season's matchday 1). The
    season is resolved by looking up `groupID` in matches.group_id of the
    league (so getcurrentgroup is evaluated AFTER the league's seasons were
    synced in this run). 404, empty, or a groupID not found in any stored
    season -> current_season/current_matchday NULL (bug fix #4).
  - Enumerate seasons: config.start_year .. max season. The August rule
    (month >= 8 -> current year, else previous) gives the guaranteed range;
    in addition, from June on the sync probes the current year's season and
    includes it if getmatchdata returns a non-empty list — bl2/bl3 sometimes
    kick off in late July (bl2 2023/24: 28 July), which the plain August rule
    would hide. An empty `[]` response means "no such season" (fixture
    `matchdata_unknown_2025.json`), not an error — but ONLY for a season
    that has no stored rows yet. For a season that already has data, `[]`
    is treated as a failed fetch (logged, existing data kept); otherwise a
    transient empty answer from OpenLigaDB would wipe the season.
  - Poll schedule (be polite to OpenLigaDB; ~64 seasons x ~0.5 MB):
    - seasons that are still running (is_complete = false AND
      data_incomplete = false): every SYNC_INTERVAL
    - seasons with is_complete = true OR data_incomplete = true: at most
      once per day (checked_at), only to pick up late corrections. Without
      this, permanently incomplete early seasons (bl1 2003) would be
      downloaded every interval forever.
    - getlastchangedate/{shortcut}/{season}/{matchday} (verified to exist)
      is NOT used to skip a download: it only covers one matchday and
      misses postponed matches and corrections on other matchdays. Not
      needed for M3; the hash check below is the authority.
  - GET getmatchdata/{shortcut}/{season}; change detection = hash of the
    response body compared to seasons.content_hash. Not lastUpdateDateTime:
    it has no timezone, a variable number of fraction digits (".18" vs
    ".673") and never reflects a REMOVED match.
  - Season is dirty if: first run, changed hash, OR seasons.calc_version
    differs from the binary's `CALC_VERSION` constant. Bump CALC_VERSION
    with every calc change that alters output, so bug fixes reach already
    stored (complete, hash-unchanged) seasons. On sync start, seasons with
    an outdated calc_version are recomputed from the stored raw data
    without refetching.
  - HTTP client: request timeout (e.g. 30s), generic User-Agent, sequential
    requests at least 1s apart (OpenLigaDB answers 429 after ~60
    back-to-back requests); a failed fetch logs and skips that season for
    this run (never deletes existing data).
  - Parsing tolerates nulls in every non-key field (old seasons have null
    goal scores, team names, ...). Unusable records are dropped with a
    warning: matches with team id 0 or the same team on both sides (bl3
    2022 has a "0 vs 0" match), results without points.
  - After all seasons of a league were processed: league-wide flag pass
    (one transaction). data_incomplete depends on whether a NEWER season
    exists (§5), which changes when a new season appears even though the
    older season's hash does not — so the flag is re-evaluated for every
    season of the league whenever the league's season set changed, not
    only for dirty seasons. Then getcurrentgroup -> league_state.
- On dirty season, ONE transaction:
  1. upsert teams (latest values) and replace season_teams for the season
  2. REPLACE the season's raw data: delete all goals, match_results and
     matches of (league, season), then insert the fresh rows. Upsert alone would keep corrected-away results and
     removed matches. Foreign keys are on (sqlx default), so order is:
     teams -> matches -> results/goals on insert, the reverse on delete.
  3. recompute the WHOLE season (calc) and replace matchday_tables,
     matchdays and the seasons row (incl. content_hash and calc_version).
  ~306 matches, 34 chained table snapshots — sub-millisecond. Simpler than
  incremental recompute and always correct; a crash mid-recompute rolls
  back instead of corrupting tables.
- First run seeds everything.
- Being the sole writer, it never contends with other writers; readers never
  block it (WAL).

## 5. Calculation engine (port of processData)

Pure functions, heavily unit tested. Pipeline kept identical:

    filter groups whose name contains "Spieltag"   (drops relegation playoffs)
    map raw match JSON to typed struct
    group by matchday 1..N
    chain: table[N] = table[N-1] + matchday-N deltas

Final-score result ("Endergebnis") — identified by `resultName ==
"Endergebnis"` ONLY. Neither resultTypeID nor resultOrderID is stable across
seasons (verified against live OpenLigaDB, 2026-12-16):

    seasons                  Halbzeit            Endergebnis
    fixtures 2025/26         typeID 1, order 1   typeID 2, order 2
    bl1 2008, bl1 2012       typeID 1, order 2   typeID 2, order 1
    bl1 2003, bl3 2008       typeID 0, order 2   typeID 0, order 1

(The halftime result is also named "Halbzeitergebnis" in some seasons.)
Consequence: "highest resultOrderId" — the legacy goal source — picks the
HALFTIME score in older seasons, and "resultTypeId 1" would pick it in every
season. A live, unfinished match can already carry a "Halbzeit" result
(bl3 2026 fixture: 161 Halbzeit vs 160 Endergebnis).

Table rules:
- played/won/drawn/lost, goals for/against, points: all from the ONE
  final-score result of each finished match (matchResults, NOT `goals[]` —
  goalGetterID is a player id, sometimes 0)
- points: win 3, draw 1
- sort: points desc, goal difference desc, goals for desc, name asc
  (name with leading "1. "-style prefix stripped; name = the season's
  snapshot name from season_teams)
- name comparison must match JS `localeCompare` for these names:
  case-insensitive and accent-folding (ä->a, ö->o, ü->u, ß->ss), e.g.
  "SpVgg Greuther Fürth" < "SV Darmstadt 98" (plain byte order gives the
  reverse because 'V' < 'p'). Ties on name are common in the first
  matchdays, so this affects real tables. Unit test that pair + an umlaut
  pair; goldens confirm.
- final tie-break: team_id asc. The fold can make two names compare equal
  (differing only in case/accents, or a renamed duplicate); team_id keeps
  the order deterministic across runs.
- form (decided 2026-12-17): the last 5 results as a "WDL" string, oldest
  first, in matchday order (a postponed match counts on its own matchday).
  Legacy kept the whole season unbounded; goldens are compared on the last
  5 entries of their array.
- position change: previous position - current position (integer, positive =
  moved up); null in table 1. Stored in matchday_tables. The legacy
  "up"/"down" labels are INVERTED relative to their names (legacy "up" =
  the team dropped; verified on all goldens, §13 third review) — golden
  tests compare the sign with that inversion. The old table never displayed
  the column, so nothing visible changes.
- isComplete (season) = the season has at least one "Spieltag" match AND
  every "Spieltag" match is finished. isFinished (matchday) = every match of
  that matchday is finished (a matchday without matches: false).
  isStarted (season) = at least one "Spieltag" match is finished. No wall
  clock. See bug fix #5.
- data_incomplete (season, quality flag): a newer season of the same league
  is stored (input `has_newer_season: bool`, supplied by sync — calc itself
  never looks at the date) but the season is NOT isComplete — e.g. bl1 2003 in OpenLigaDB has
  306 matches but only 21 finished and 20 with results. Seasons are still
  synced and shown; API and UI mark them as "incomplete data" (§6, §7).
  Also set if any finished match has no final-score result.

Bugs fixed during the port (decisions, documented here so they are not
silently re-introduced):
1. Winner and goals currently come from two different result lookups
   ("Endergebnis" vs highest resultOrderId). Single source: the result named
   "Endergebnis". NO fallback to the highest resultOrderId (that is the
   halftime score in older seasons, see table above). Neither present ->
   warn and treat as bug fix #2.
2. Do not increment played for a finished match that has no resolvable
   result (and set the season's data_incomplete flag).
3. A team missing from the previous table is currently dropped by the merge.
   Keep it with zeroed stats instead.
4. getCurrentMatchday currently lets errors crash the request handler.
   Return None on 404/empty; API reports matchday null.
5. Legacy isComplete/isFinished are wall-clock based ("season start year <
   current year -> complete"), which marks the running season complete from
   January to July. Replaced by the data-based rule above, so calc needs no
   "today" parameter. On the fixtures both rules give identical results
   (2025: all matches finished; 2026: legacy falls through to the same
   all-finished check at the 2026-12-10 capture date; no empty matchdays),
   so the goldens stay valid unchanged. Likewise the goldens contain no
   finished match without "Endergebnis" and no inverted resultOrderIDs, so
   fixes #1-#3 do not change them either.

## 6. API (read-only JSON)

    GET /health                                       liveness probe
    GET /api/countries
    GET /api/leagues/{country}
    GET /api/seasons/{country}/{league}
    GET /api/tables/{country}/{league}/{season}                 latest table
    GET /api/tables/{country}/{league}/{season}/{matchday}      table + meta
    GET /api/status/{country}/{league}                          current season + matchday, isComplete

Table responses include season meta: current matchday, isStarted,
isComplete, dataIncomplete, matchdayCount, lastFinishedMatchday, lastUpdate,
and the matchday's isFinished. Season lists include isStarted, isComplete,
dataIncomplete, matchdayCount and lastFinishedMatchday per season
(lastFinishedMatchday = MAX(matchdays.matchday WHERE is_finished), needed for
the frontend default matchday, §7). The "latest table" endpoint returns the
table after matchday_count — tables are cumulative, so that is the current
standings incl. every result played so far. The status endpoint returns
the current matchday TOGETHER with its season (league_state), because in
July getcurrentgroup can already refer to the next season. Every value comes
straight from the tables sync wrote (§3) — no computation at request time.

Routing: the backend serves the data endpoints under `/api/...` itself (an
axum router nested at `/api`, unknown paths -> JSON 404); `/health` stays at
the root for the compose healthcheck. nginx forwards `/api/...` unchanged
(`proxy_pass http://api:8080;` — no URI part), and the Vite dev server proxies
`/api` the same way, so the paths are identical everywhere.

The 503 "not synced yet" check must also cover "schema not there yet" and
"database file not there yet": the api never runs migrations and never
creates the file (§3), so if it starts before sync's first startup the file
may be missing (open error) or the tables may not exist (query error "no
such table"), not just be empty. `/health` stays 200 in all these cases
(it is a liveness probe; otherwise web would never start before the first
sync).

Runs as its own container (`api` service) listening on `LISTEN_ADDR`
(compose: `0.0.0.0:8080`). Not published to the host — only web reaches it
over the compose network.

Startup order: the api container may come up before the first sync has seeded
the DB. Until data exists, list endpoints return 503 with a clear JSON error
("not synced yet") instead of 404s; compose gates `web` on api being healthy.

Caching: ETag on every response (304 on If-None-Match). Cache-Control
`public, max-age=86400` for seasons with is_complete = true, `max-age=60` for
the rest. NOT `immutable`: finished seasons can still change (OpenLigaDB
corrections, calc bug fixes after deploy), and immutable responses would
never be revalidated by browsers. "Finished" means the data-based
is_complete flag (§5), never the wall clock. Endpoints not scoped to one
season (`/countries`, `/leagues`, `/seasons`, `/status`) always get
`max-age=60`; 503/404 errors get `no-store`. No auth (public data).
Errors: thiserror-based, consistent JSON error body, proper 404s for unknown
league/season/matchday.

## 7. Frontend

- Vite + React + TypeScript.
- M5 shipped unstyled; styling added afterwards (2026-12-17, §13 fourth
  review): SCSS modules (`*.module.scss`) plus shared tokens in
  `web/src/styles/_tokens.scss` (SCSS variables pointing at CSS custom
  properties defined in `global.scss`), so colours are reused everywhere and
  dark mode follows `prefers-color-scheme` (no toggle). Look modelled on
  bundesliga.com: dark header with red accent, white cards, small uppercase
  column headers. No SCSS or styles from the old app.
- UI language: German (Sp, S, U, N, Tore, +/-, Pkt, Saison, Spieltag).
- League table: a NEW component written from scratch. The old table code
  (`nextjsdev:src/components/table.tsx`, TanStack-based) is NOT copied or
  ported. It must display the same data as the old table, in this column
  order:

      Position | Team Name | Matches Played | Wins | Draws | Losses |
      Goals | Difference | Points

  - Goals: `goals_for:goals_against` (e.g. `45:23`)
  - Difference: `+N` if positive, `0`, `-N` if negative
  - Everything else is the plain number/name from matchday_tables +
    season_teams.
  The old table did NOT display team icon (column commented out), form or
  position change. Added on top (owner decision 2026-12-17): team logo
  (empty placeholder if missing or the URL is dead), position-change arrow
  (▲/▼/●, none on matchday 1) and zone markers — a coloured bar per row plus
  a legend, sizes from the league config (ucl/uel/uecl/up/relup from the
  top, down/reldown from the bottom, `web/src/zones.ts`). Zones use today's
  config for every season. Form is NOT shown.
- Default selection when opening a league page (same intent as the old
  `league.tsx`): newest season; if it has not started yet (isStarted =
  false, §5) and the previous season is complete, the previous season
  instead. Matchday = the last
  matchday with is_finished, else 1. The old code compared against a
  hard-coded matchday 34 (wrong for bl3, which has 38) — use the season's
  matchday_count instead.
- Data fetching with SWR (same dependency the current app already has).
- Client-side routing with react-router; nginx's SPA fallback serves
  index.html for every non-asset path. Routes: "/" league list,
  "/:country/:league" with season + matchday dropdowns (season/matchday as
  query parameters so links are shareable).
- Seasons flagged dataIncomplete (§5) are still selectable but show a
  visible "incomplete data" notice.
- Team names/icons shown per season (season_teams, §3).
- API calls use relative `/api/...` paths — nginx proxies them to the api
  container, so everything is same-origin and no CORS config is needed.
- Containerized: multi-stage Dockerfile (node build stage -> nginx:alpine);
  nginx serves `dist/` with SPA fallback and proxies `/api/` to `api:8080`.

## 8. Dependencies (indicative)

Rust:

    axum 0.8.9, tokio, tower-http, sqlx 0.9.1 (sqlite), reqwest (json),
    serde/serde_json, thiserror, tracing + tracing-subscriber, chrono,
    clap (subcommands), a fast hash for content_hash (e.g. sha2 or blake3)

    Name collation (§5): a small hand-written fold (lowercase + umlaut/ß
    mapping) is enough for the configured leagues; switch to an ICU collator
    crate only if goldens disagree.

Web: react, react-dom, react-router, swr; sass-embedded (dev, SCSS
modules). No table library: the league table is a hand-written
component (§7).

Container images: `rust:slim` builder + `debian:trixie-slim` runtime
(plain `debian:slim` is not a published tag) (sync & api —
kept slim-but-usable rather than distroless so the healthcheck can use curl),
`node:slim` builder + `nginx:alpine` (web). Containerization itself adds no
new Rust dependencies. The slim runtime image contains neither curl nor CA
certificates: install `curl` (healthcheck) and `ca-certificates` (HTTPS to
OpenLigaDB) via apt — or use reqwest with `rustls-tls` + bundled webpki
roots, in which case only curl is needed.

## 9. Testing

- Golden-file tests: capture real OpenLigaDB responses into tests/fixtures/.
- Port the TS processData; freeze expected tables (generated from the current
  TS implementation or hand-checked) as golden files and diff against the
  Rust output.
- Unit tests: sort tie-breaks (incl. "SpVgg" vs "SV" and an umlaut pair),
  team_id final tie-break, position change, "Spieltag" group exclusion,
  isStarted/isComplete/isFinished and data_incomplete rules (incl.
  has_newer_season), season boundary incl. the June probe (§4),
  final-score selection by resultName with inverted resultOrderIDs and
  resultTypeID 0 (small hand-made fixtures modelled on bl1 2008/2003).
- Sync tests: a season replace that removes a match / changes a result
  leaves no stale rows; unchanged content_hash -> no recompute; failed fetch
  keeps existing data; `[]` for a season with stored data keeps it;
  outdated calc_version -> recompute without refetch; a new season
  appearing flips data_incomplete of an unfinished older season;
  getcurrentgroup groupID resolves to the right season (July case).
- api: starts and answers 503 (with /health 200) when the database file
  does not exist yet.
- Add an older-season fixture (e.g. bl1 2008: inverted order IDs + relegation
  groups) to tests/fixtures/.
- Integration test: server against a seeded test DB, hit all endpoints.
- Compose smoke test: `docker compose up` against a fixture DB, then hit all
  endpoints through web's published port.

## 10. Open decisions (defaults proposed — change any and the plan adjusts)

1. Database: RESOLVED (implemented in M1) — SQLite on the shared volume.
   Postgres as a fourth container only at multi-writer or multi-host scale.
2. Code location: RESOLVED (implemented in M1) — backend/ + web/ folders in
   this repo.
3. Frontend: RESOLVED (scaffolded in M1) — Vite SPA in the nginx container.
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
    the current live site, deploy + cutover. Expected, intentional
    differences vs. the live site (not regressions): goal columns of older
    seasons (legacy used the halftime score there, §5 fix #1), isComplete of
    the running season between January and July (§5 fix #5), name tie-break
    order only if the collation differs, historical team names (season_teams),
    "incomplete data" notices on early seasons.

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
          start_period: 10s          # first checks right after start, so
          start_interval: 2s         # web doesn't wait a full 30s interval
        restart: unless-stopped

      web:
        build: ./web
        ports:
          - "${WEB_PORT:-8080}:80"   # public entry point; api stays internal
        depends_on:
          api:
            condition: service_healthy
        restart: unless-stopped

    volumes:
      league-data:

Notes: sync and api share one image (`./backend`), differing only in command
and env. If distroless is preferred later, the healthcheck can call a hidden
`healthcheck` subcommand on the binary instead of curl.

`start_interval` needs Docker Engine 25+ (older engines ignore or reject
it).

nginx resolves `api` once at startup and caches the IP. After an api-only
redeploy/restart (a stated goal of the split, §1) the container can get a
new IP and nginx would answer 502. web/nginx.conf therefore uses Docker's
embedded DNS with re-resolution:

    resolver 127.0.0.11 valid=10s ipv6=off;
    location /api/ {
        set $api_upstream http://api:8080;
        proxy_pass $api_upstream;   # variable, no URI part -> path forwarded unchanged
    }

## 13. Decisions log

2026-12-16 — implementation review of the M1 skeleton (project owner chose
the recommended option each time):

1. **API prefix:** backend owns `/api` (§6). nginx no longer strips it.
2. **Position change:** stored `matchday_tables.position_change INTEGER NULL`
   (prev - current) (§3, §5).
3. **"Spieltag" filter:** sync stores every match with its raw
   `matches.group_name`; calc filters (§3, §5). Keeps playoff data available.
4. **Wall clock in goldens:** calc gets "today" injected; golden tests pin it
   to 2026-12-10 (fixture capture date) (§5). *Superseded by the second
   review below (data-based completion, no wall clock).*

Fixes applied in the same review: order-independent env config lookup; bl2
wordmark URL corrected and seeding changed to an upsert (`DO UPDATE`) so
existing databases are repaired on the next sync start; `leagues.name` and
`top_league` added (migration 0002, together with items 2 and 3); graceful
SIGTERM/Ctrl-C shutdown for both subcommands (PID 1 in the container);
dependency-cached backend Dockerfile; Vite dev proxy for `/api`; 404 and
empty error fixtures captured.

2026-12-16 — second review, of the not-yet-implemented plan (M2-M6),
checked against the fixtures and live OpenLigaDB data (bl1 2003/2008/2012,
bl3 2008, getlastchangedate). Plan-only changes, no code:

1. **Final score = `resultName == "Endergebnis"`** (§5). The plan said
   resultTypeId 1, which is the HALFTIME result; type and order IDs vary by
   season (0/1/2, order inverted before ~2013). No highest-order fallback.
2. **Stats from matchResults, not `goals[]`** (§5) — goalGetterID is a player
   id.
3. **Data-based isComplete/isFinished** (§5 fix #5) instead of the wall-clock
   rule, which marks the running season complete Jan-Jul. Replaces decision
   4 above; goldens unaffected.
4. **Schema additions** (§3): `seasons` (replaces sync_state: is_complete,
   data_incomplete, matchday_count, content_hash, checked_at), `matchdays`
   (is_finished), `league_state` (current season + matchday),
   `match_results.result_name`, `goals.scoring_team_id`,
   `matches.match_date_utc`, `season_teams`. Needs migration 0003 in M2/M3
   (0001/0002 stay untouched).
5. **getcurrentgroup has no finished flag**; current matchday is stored with
   its season (§4).
6. **Change detection by response hash**; finished seasons polled at most
   daily; optional getlastchangedate pre-check (§4).
7. **Season data is replaced, not upserted**, in the recompute transaction
   (§4), so removed matches/results disappear.
8. **June probe for the new season** (§4) — bl2/bl3 can start in late July.
9. **localeCompare-compatible name tie-break** (§5).
10. **Cache-Control without `immutable`** (§6).
11. **Frontend written from scratch, unstyled** (§7, branch policy) — owner
    decisions: the league table is a new component showing the same columns
    as the old one (§7); no SCSS or other styling is reused from the old app,
    and M5 ships without styling.
12. **Compose healthcheck start_period/start_interval** (§12; the actual
    docker-compose.yml gets the same change when M5 wires the stack).

Owner decisions in the same review:

13. **Early seasons with missing data** (e.g. bl1 2003: 21/306 finished):
    keep start years, compute a `data_incomplete` flag per season, show it in
    API and UI (§5, §6, §7).
14. **Router:** react-router (§7, §8).
15. **Historical team names:** per-season snapshot table `season_teams`;
    display and name tie-break use the season's names (§3, §5).

2026-12-16 — plausibility review of this document (plan-only changes, no
code):

1. **data_incomplete re-evaluated league-wide** when the season set changes;
   calc input is `has_newer_season`, not "max season"/date (§4, §5).
2. **`seasons.calc_version`** + `CALC_VERSION` constant force recomputes
   after calc changes; outdated seasons are recomputed from stored raw data
   on sync start (§3, §4).
3. **`[]` for a season with stored data = failed fetch**, never a replace
   (§4).
4. **`matches.group_id`** stored; getcurrentgroup's season resolved through
   it (§3, §4).
5. **`form` rule marked as to-be-specified** before M2 (§5).
6. **goals store the raw running score** (`score_team1/2`) instead of a
   derived `scoring_team_id` (§3).
7. **Daily polling also for data_incomplete seasons**; getlastchangedate no
   longer a skip criterion (§4).
8. **team_id as final sort tie-break** (§5).
9. **nginx re-resolves `api`** via Docker DNS (§12).
10. **api never creates the DB file or sets journal_mode**; 503 also when
    the file is missing; local-filesystem requirement for the volume (§3,
    §6).
11. **Runtime image installs curl + ca-certificates** (or rustls) (§8).
12. **`seasons.is_started`** exposed in the API for the frontend default
    selection; Cache-Control spelled out for non-season endpoints (§5, §6,
    §7).
13. §2/§10 updated: layout, database and frontend decisions marked resolved
    (implemented in M1).

2026-12-17 — third review, during the M2-M5 implementation (owner chose
the recommended option for 1 and 2):

1. **form = last 5, matchday order, oldest first** (§5).
2. **Scope of this step:** M2-M5 + a local M6 check through compose; deploy
   and cutover remain open.
3. **Legacy position-change labels are inverted** (§5): the goldens match
   exactly once "up" is read as "moved down". The rebuild keeps
   prev - current (positive = moved up).
4. **`seasons.missing_results`** column (§3), so the league-wide flag pass
   can re-derive data_incomplete. Migration 0003 drops and recreates the
   raw/derived tables (M1 never wrote any), keeps leagues and teams.
5. **`lastFinishedMatchday` in season meta** (§6): §7's default matchday
   was not derivable from the §6 endpoints.
6. **OpenLigaDB rate limit** (429 after ~60 quick requests) -> 1s request
   gap (§4). A 429'd season is simply retried next interval.
7. **Null-tolerant parsing + dropping invalid records** (§4): bl1 2010 has
   goals with null scores (goals.score_team1/2 now nullable), bl3 2022 a
   "0 vs 0" match with null team names.
8. **Live data observations** (first full sync, all 64 seasons):
   data_incomplete = bl1 2003 (21/306 finished), bl3 2021 (Türkgücü
   München withdrew; 6 of its matches finished without a result), bl3 2022
   (~70 matches never marked finished), bl3 2024 (1 unfinished match).
   OpenLigaDB now also delivers `goals[].scoringTeamId`; not stored (calc
   does not use goals).
9. **Golden diff:** all 6 goldens match exactly (positions, stats, names,
   isFinished, isComplete, form last 5, position-change sign) with the
   hand-written name fold; no ICU collator needed.

2026-12-17 — fourth review, frontend styling (owner decisions):

1. **Styling:** SCSS modules with global tokens, look modelled on
   bundesliga.com (§7, §8).
2. **Table extras:** zone markers + legend, team logos, position-change
   arrows. Form column not shown (§7).
3. **German UI**, **dark mode follows the system setting** (§7).
