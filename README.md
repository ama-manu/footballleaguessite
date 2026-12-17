Website to display football(soccer) leagues. Currently running on https://fls.tintolounge.de/.
Complete remake with AI assisted coding.

Old version is still running on https://football-leagues-site.netlify.app/ and the code is in the legacy branch.

## Running with Docker Compose

The stack runs as three containers defined in `docker-compose.yml`, sharing a
SQLite database via the named volume `league-data`:

| Service | Role | Published port |
|---------|------|----------------|
| `sync`  | Pulls league data from OpenLigaDB, computes the league tables and writes them to SQLite (running seasons every 15 min, finished ones daily) | — |
| `api`   | Rust/Axum read API (`serve`); internal to the compose network only | — (internal `:8080`) |
| `web`   | React frontend served by nginx; reverse-proxies `/api/` to `api` | `8080` (configurable) |

### Prerequisites

- Docker with the Compose plugin (`docker compose version` works)

### Start the stack

```bash
# optional: override the web port etc. — defaults are sensible without this
cp .env.example .env

docker compose up --build -d
```

Then open http://localhost:8080 (or `http://localhost:${WEB_PORT}`).

The `web` container waits until the `api` passes its `/health` healthcheck
before starting. The first sync of all seasons takes about a minute; until
then the API answers 503 and the site shows a "not synchronised yet" notice.

### Configuration

Environment variables (see `.env.example`, `.env` is gitignored):

| Variable | Default | Used by |
|----------|---------|---------|
| `WEB_PORT` | `8080` | host port published for the web container |
| `DATABASE_PATH` | `/data/leagues.db` | `api`, `sync` |
| `SYNC_INTERVAL` | `900` (seconds) | `sync` |
| `LISTEN_ADDR` | `0.0.0.0:8080` | `api` |

Note: `docker-compose.yml` currently reads only `WEB_PORT` from `.env`.
`DATABASE_PATH`, `SYNC_INTERVAL` and `LISTEN_ADDR` are hard-coded in the
compose file's `environment:` blocks, so changing them in `.env` has no effect
on the stack. Edit `docker-compose.yml` instead. They do apply when you run the
backend binary directly (`cargo run -- sync` / `serve`).
