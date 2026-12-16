# Setup & Prerequisites — Basic Project Implementation

Status: **IMPLEMENTED (2026-12-10)** — this documents what must exist/be decided
before the first line of feature code (milestone M1 prep). All checklist items
below are verified; the skeleton is committed on `remake-01`. The project owner
handed this document to the AI coding agent with "go through the prerequisites
and implement it".
Date: 2026-12-10
Companions: REBUILD-PLAN.md (architecture, Rev 2), API-CONNECTION-AND-LEAGUE-DATA.MD,
PROCESSDATA-LOGIC.MD. Where this doc and REBUILD-PLAN disagree about a machine
detail, this doc wins (it reflects the actual machine state, verified below).

---

## 0. Verified machine state (2026-12-10, read-only checks; re-verified same evening)

| Item | State | Consequence |
|------|-------|-------------|
| Git repo | On `remake-01`, clean, tracks `origin/remake-01`; legacy branches present locally+remotely | Good to start; branch policy of REBUILD-PLAN applies |
| Docker daemon | Running (v29.10.1), Compose v5.8.1 | Available |
| Docker socket access | **RESOLVED (evening re-check)** — rootless Docker installed under `~/bin`, running as systemd user service, `rootless` context is the default; `docker run hello-world` verified | M5/M6 compose unblocked without sudo. See §2.1 |
| Rust toolchain | **Installed (evening re-check)** — rustc/cargo/rustup 1.100.1 stable (pacman, `/usr/bin`; rustup home `~/.rustup`); placeholder `cargo test` passes | M1–M4 dev unblocked; pin stable in `backend/rust-toolchain.toml` when scaffolding |
| Node.js | v26.14.0 + npm 12.2.3 on host | Fine for frontend dev; web image uses its own `node:slim` stage anyway |
| Host ports | **All relevant ports free** (re-checked 2026-12-10 later: 8080, 8081, 3000–3002 were occupied earlier today by services that are now stopped; only DNS, 5355, 8888 and loopback ephemerals remain) | 8080 is available again for the compose web entry point; `WEB_PORT` stays as an escape hatch in case those services return |
| OpenLigaDB API | Reachable, no key needed — `GET https://api.openligadb.de/getcurrentgroup/bl1` returned HTTP 200 | Fetcher can be developed and fixture-captured against the live API |

---

## 1. Decisions to lock before coding

Open decisions from REBUILD-PLAN §10, restated with the default to adopt.
Change any of these before M1 starts and the setup adjusts with it.

1. **Database:** SQLite on the shared `league-data` volume (default). WAL mode,
   `busy_timeout` ~5s, sync = sole writer, api = `PRAGMA query_only = ON`.
2. **Code location:** `backend/` + `web/` folders in THIS repo on `remake-01`
   (default). Old Next.js `src/` stays on `nextjsdev`, untouched.
3. **Frontend:** Vite + React + TypeScript SPA served by nginx (default).
   Next.js-as-API-consumer only if SEO forces it later.
4. **Compose specifics (all defaults):** compose file at repo root; config via
   a root `.env` file (with committed `.env.example`); images built locally via
   `docker compose build` (no registry push for now).
5. **Sync interval:** 15 min (`SYNC_INTERVAL=900` env var).
6. **Public web port: 8080** (free as of the latest port check; earlier today it
   was occupied — see §2.3). Kept configurable via `WEB_PORT` in `.env`.

---

## 2. Environment prerequisites

### 2.1 Docker socket access (blocker for M5/M6 only — does NOT block M1–M4)

**RESOLVED 2026-12-10 (evening): route 2 (rootless Docker) is implemented and
working.** Rootless Docker is installed under `~/bin` (rootlesskit,
`dockerd-rootless.sh`, containerd, docker CLI — placed manually, not via
pacman), runs as a systemd user service (`docker.service`, active), and the
default docker context is `rootless`
(`unix:///run/user/1000/docker.sock`). Verified: image pull + `docker run
hello-world` succeed; Compose 5.8.1 works against it. Caveat: `Linger=no` —
the daemon starts at user login, not at boot (`loginctl enable-linger amanu`
if boot-start is ever wanted). Podman (route 3) is no longer needed. The
original analysis below is kept for history only.

User `amanu` cannot reach the root Docker daemon: socket is `srw-rw----
root:docker` and `amanu` is not in the `docker` group. Joining the group or
changing socket perms requires root — there is no userland way into the
existing daemon. Options, in order of effort:

1. **One-time admin/user command (simplest):** `sudo usermod -aG docker $USER`
   then log out/in. `amanu` is in `wheel`, so this is available with their own
   password. Note: docker-group membership is root-equivalent — skip if that's
   a concern.
2. **Rootless Docker (no sudo, own daemon):** machine is kernel-ready (verified
   2026-12-10: unprivileged user namespaces on, cgroup v2, newuidmap/newgidmap
   present). Missing piece: `docker-rootless-extras`/`rootlesskit` are not
   installed, and installing via pacman needs root. No-root path = download the
   package and extract `rootlesskit` + `dockerd-rootless-setuptool.sh` manually
   (fragile, unsupported). Caveats: separate daemon (can't see the root
   daemon's containers), starts on user login (`Linger=no`), port >1024 only
   (8080 is fine). Good fit for this project once set up.
3. **Podman + Docker-compatible socket (best end state):** daemonless — the
   API is served by a per-user systemd unit, so containers run entirely under
   `amanu`, no daemon to babysit. `docker compose` works against it via the
   socket podman exposes:
   `systemctl --user enable --now podman.socket`, then
   `DOCKER_HOST=unix:///run/user/1000/podman/podman.sock docker compose up`
   (`podman-compose` is the alternative — needs a pip user install; no pip on
   PATH, but `uv` is available).
   Verified on this machine 2026-12-10: kernel/user-space prerequisites are
   **MET** (unprivileged_userns_clone=1, overlayfs available, newuidmap/
   newgidmap present, systemd user manager running, cgroup v2). Missing: the
   podman package itself plus its rootless deps (crun, conmon, slirp4netns/
   pasta, fuse-overlayfs) — that install is a ONE-TIME root step
   (`sudo pacman -S podman`), after which there is zero further sudo.
   Caveats to verify at M5: compose `depends_on: condition: service_healthy`
   against podman's Docker-compatible API, and buildah as the compose build
   backend (our Dockerfiles are plain multi-stage — should be fine).

**Why it doesn't block:** M1–M4 (crate, calc engine + `cargo test`, sync
worker, API) run locally against a plain SQLite file — no Docker involved.
Compose is only needed from M5 (web container, full-stack smoke test, deploy).
Decision on the route can happen in parallel with coding.

### 2.2 Rust toolchain — needed for dev, NOT for deployment

**Installed 2026-12-10 (evening):** rustc/cargo 1.100.1 stable via pacman;
`cargo test` verified with a placeholder test. Pin the stable channel in
`backend/rust-toolchain.toml` when scaffolding (per below). The install
commands are kept for reference only.

Deployment never needs host Rust: the backend `Dockerfile` is multi-stage
(`rust:slim` builder → `debian-slim` runtime), so `docker compose build`
compiles everything inside the image.

But M2 (calculation-engine port + golden tests) is TDD-heavy and runs on
`cargo test` constantly; iterating that through containers is slow. Install:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
# then, in a new shell:
cargo --version && rustc --version
```

Pin the toolchain for reproducibility with `backend/rust-toolchain.toml`
(stable channel). Fallback if host Rust is unwanted: a `dev` compose profile
with a `rust:slim` container mounting `backend/` and running `cargo test`
there — workable, but slower and fiddlier (volume ownership, cache).

Node: already on the host; nothing to install. (The `web` image builds with
its own `node:slim` stage regardless.)

### 2.3 Host port for the web entry point

Earlier today 8080/8081/3000–3002 were held by existing services; on re-check
they are **all free** (whatever was holding them has stopped). So the sketch's
`web: "8080:80"` works again — but keep it configurable, since those services
could come back:

```yaml
web:
  ports:
    - "${WEB_PORT:-8080}:80"
```

with `WEB_PORT=8080` in `.env` (switch to 8090+ if the port is taken again at
deploy time: `ss -tln | grep :8080`).
The `api` container stays unpublished (internal only, reached by `web` over
the compose network) — no host port, no conflict.

### 2.4 Network / API access — verified, done

- OpenLigaDB: public, no API key, no rate-limit headers observed; reachable
  (HTTP 200 on `getcurrentgroup/bl1`).
- Endpoints the sync worker will use (from API-CONNECTION doc §2.2):
  `getcurrentgroup/{shortcut}` and `getmatchdata/{shortcut}/{season}`.

---

## 3. Repo scaffolding (first concrete steps, M1 prep)

Everything below is created on `remake-01`. None of it touches legacy branches.

### 3.1 Backend crate skeleton

```
backend/
  Cargo.toml            # workspace root or single crate; see note
  rust-toolchain.toml   # pinned stable
  Dockerfile            # multi-stage: rust:slim build -> debian-slim runtime
  migrations/           # sqlx migrations, e.g. 0001_init.sql
  src/main.rs           # clap CLI: subcommands `sync` and `serve`
  src/config.rs         # env: DATABASE_PATH, SYNC_INTERVAL, LISTEN_ADDR
  src/api/              # axum handlers (M4)
  src/sync/             # fetch + schedule + change detection (M3)
  src/calc/             # port of processData, pure functions (M2)
  src/db/               # connection setup (WAL, busy_timeout), queries
  tests/
    fixtures/           # captured OpenLigaDB JSON (see §4.1)
    goldens/            # expected league tables (see §4.2)
```

Dependency versions per REBUILD-PLAN §8: axum 0.8.9, tokio, tower-http,
sqlx 0.9.1 (sqlite feature), reqwest (json), serde/serde_json, thiserror,
tracing + tracing-subscriber, chrono. Add clap for the CLI.

sqlx note: use the runtime query API (`sqlx::query(...)`) initially, or set
up a throwaway DB for compile-time-checked macros — don't let compile-time
query verification block the first build.

`.gitignore` (repo root): `target/`, `.env`, `*.db`, `*.db-wal`, `*.db-shm`,
`web/dist/`, `web/node_modules/`.

### 3.2 Config & env files

- Root `.env.example` (committed):
  ```
  DATABASE_PATH=/data/leagues.db
  SYNC_INTERVAL=900
  LISTEN_ADDR=0.0.0.0:8080
  WEB_PORT=8080
  ```
- Root `.env` (gitignored): copy of the above with real values.
- `src/config.rs` reads env with those exact names and defaults matching
  `.env.example`.

### 3.3 Database schema, migrations, seeding

- `backend/migrations/0001_init.sql` creating the seven tables exactly per
  REBUILD-PLAN §3: `leagues, teams, matches, match_results, goals,
  matchday_tables, sync_state`.
- Connection setup (shared helper for both subcommands): open at
  `DATABASE_PATH`, then `PRAGMA journal_mode = WAL` and `PRAGMA busy_timeout =
  5000`; `serve` additionally sets `PRAGMA query_only = ON`.
- Migrations run at startup in both subcommands (idempotent).
- **League seeding:** a `seed_leagues()` function inserting the three German
  leagues with the EXACT field values from API-CONNECTION-AND-LEAGUE-DATA.MD
  §1 (bl1/bl2/bl3: names, shortcuts, urls, sizes, ucl/uel/uecl/up/relup/
  reldown/down, startYears 2003/2006/2008). Idempotent
  (`INSERT ... ON CONFLICT DO NOTHING`), called on sync startup.

### 3.4 Backend Dockerfile

Multi-stage: `FROM rust:slim AS builder` (copy `Cargo.toml`, `Cargo.lock`,
`src/`, build `--release`; cache-friendly layering), then
`FROM debian:slim` runtime copying the binary, `curl` installed (needed for
the compose healthcheck), entrypoint passes the subcommand through
(`command: ["sync"]` / `["serve"]` in compose).

### 3.5 docker-compose.yml (repo root)

Per REBUILD-PLAN §12 sketch with these adjustments:
- `web.ports: ["${WEB_PORT:-8080}:80"]` (§2.3).
- Both `sync` and `api` mount `league-data:/data` read-write (WAL readers need
  `-shm`/`-wal` write access — do NOT make the api mount read-only).
- `api` healthcheck: `curl -f http://localhost:8080/health` (internal 8080 is
  fine — it's the container's own port, not a host port).
- `web` depends on `api` healthy.

### 3.6 Frontend scaffold

```bash
npm create vite@latest web -- --template react-ts
```

Then (before M5 coding): copy the existing SCSS variables/mixins and the
TanStack table component from `nextjsdev` as READ-ONLY reference — e.g.
`git show nextjsdev:src/styles/...` or a scratch checkout. Never merge the
legacy branches (branch policy). SWR is the data-fetching library (already a
dependency of the old app); all API calls use relative `/api/...` paths so
nginx reverse-proxying keeps everything same-origin (no CORS anywhere).

---

## 4. Data preparation BEFORE writing the calculation code

M2 is the risky milestone (business logic), and it needs real input and
trusted expected output. Both are prepared before, not during.

### 4.1 Capture live fixtures

Capture real OpenLigaDB responses into `backend/tests/fixtures/` (exact
commands; names per league/season):

```bash
for s in bl1 bl2 bl3; do
  curl -s "https://api.openligadb.de/getcurrentgroup/$s" -o "backend/tests/fixtures/currentgroup_$s.json"
done
# current season per the August rule (month >= 8 -> this year else previous):
for s in bl1 bl2 bl3; do
  curl -s "https://api.openligadb.de/getmatchdata/$s/2025" -o "backend/tests/fixtures/matchdata_${s}_2025.json"
done
```

Also capture one error/empty response case (e.g. a non-existent season) for
the "skip silently" / None-on-404 paths (REBUILD-PLAN §5 bug fix 4).

### 4.2 Generate golden tables from the existing TS implementation

The trusted expected output comes from the code that is currently live. The
TS implementation lives on `nextjsdev` — read it without checking it out:

```bash
git show nextjsdev:src/lib/processData.tsx
```

Plan: run that TS code against the captured fixtures (in a scratch dir with
tsx/node — no repo changes) to produce per-matchday tables for a full season,
freeze the results as golden JSON in `backend/tests/goldens/`, and diff Rust
output against them. The four documented bug fixes (REBUILD-PLAN §5) are the
ONLY intentional deviations from the TS behavior; the goldens encode the OLD
behavior so the diff makes each fix visible and reviewable.

### 4.3 Season-boundary rule (needs a test, not just code)

The August rule (`month >= 8 -> current year else previous`) and the
`startYear .. maxYear` enumeration (API-CONNECTION doc §2.3) must be pure,
time-injectable functions in Rust with unit tests for July 31 / Aug 1
boundaries — the TS version reads the wall clock directly, the port must not.

---

## 5. "Ready to code" checklist

All boxes checked = start M1 proper:

- [x] Docker access route chosen and working for `docker compose` — rootless Docker (route 2), verified 2026-12-10 evening (§2.1)
- [x] `cargo --version` works — rustc/cargo 1.100.1 stable; placeholder `cargo test` passes (§2.2)
- [x] `WEB_PORT` default free on the host at deploy time; `.env`/`.env.example` in place (§2.3, §3.2) — verified 2026-12-10 evening: ports 8080/8081/3000–3002 free; both files present with the exact §3.2 variable names
- [x] §1 decisions confirmed (or overridden) by the project owner — defaults adopted; owner directive "go through prerequisites and implement it" (2026-12-10)
- [x] `backend/` + `web/` skeleton committed on `remake-01` — commit `remake-01` skeleton (backend src + migrations + tests/fixtures + tests/goldens, web scaffold, compose, env example, gitignore, this doc)
- [x] `cargo test` runs — 7/7 pass (10/10 after the 2026-12-16 review: + env-order regression test + two seeding tests): season-boundary tests (Jul 31 / Aug 1 / Dec / Jan, §4.3) + config defaults/overrides
- [x] `docker compose config` validates; `docker compose build` succeeds for backend — all three images (api/sync/web) build; stack brought up: api healthy (compose healthcheck), web serves SPA + proxies `/api/` → api, sync seeded all three leagues into the named volume. **Correction
  (2026-12-16 review):** the seed was NOT exact — the bl2 wordmark URL was
  wrong and league `name`/`topLeague` were missing. Fixed (migration 0002 +
  upsert seeding); now guarded by the `db::tests::seed_matches_plan_exactly`
  test, which compares every field against API-CONNECTION §1
- [x] Fixtures captured (§4.1) and goldens generated (§4.2); error cases added 2026-12-16: `currentgroup_unknown_404.json` (HTTP 404, RFC 9110 problem JSON) and `matchdata_unknown_2025.json` (unknown league -> HTTP 200 `[]`). Note: goldens' isComplete/isFinished depend on the capture date — see REBUILD-PLAN §5/§13 — 6 goldens (bl1/bl2/bl3 × 2025/2026) frozen from the ORIGINAL legacy `processData` (win=3/draw=1, incl. legacy quirks); verified by full independent Python recomputation from raw fixtures — exact match on every matchday table

---

## 6. Risks & standing notes

- **M2 is the risky part** — goldens must exist before the port starts; a port
  that "looks right" without golden diffs is exactly how the four known bugs
  survive.
- **503 before first sync:** api list endpoints return 503 "not synced yet"
  until data exists (REBUILD-PLAN §6); the frontend must handle that state.
- **Never merge from legacy branches**; they are reference/fallback only and
  are not deleted before cutover.
- **One writer rule:** only `sync` writes; api is `query_only`. Any new
  code path that writes must live in the sync binary.
- **No secrets exist** in this project (public API, no auth) — `.env` carries
  config only; nothing sensitive to protect.