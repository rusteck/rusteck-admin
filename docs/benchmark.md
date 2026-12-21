# Benchmark notes

Rough guidance for measuring **rusteck** yourself. Numbers vary by CPU, build flags, and database; always publish your machine and commit.

## What to measure

| Probe | Why |
|-------|-----|
| `GET /api/healthz` | Pure HTTP + app stack (no DB) |
| `GET /api/readyz` | Includes a DB ping |
| `GET /api/metrics` | Prometheus text scrape cost (needs auth since v0.1.1) |
| Login + authenticated list | Real admin path (needs a test user) |

## Quick script

With the server running (Docker or `cargo run --release`):

```bash
chmod +x scripts/bench.sh
./scripts/bench.sh http://127.0.0.1:8080
```

Without credentials only the public probes (`/api/healthz`, `/api/readyz`) run; endpoints that need
auth are skipped with a notice. `/api/metrics` is permission-checked, so an anonymous run would only
time the 401 path. Give the script a token to include it:

```bash
# Preferred: an API token (`rtk_…`, created on the API tokens page) or a JWT you already have.
# Read it from a file or a secret store; don't type it on the command line or commit it.
BENCH_TOKEN="$(cat ~/.rusteck-bench-token)" ./scripts/bench.sh http://127.0.0.1:8080

# Or sign in once with a test account (needs `jq`). Setup must be finished first.
BENCH_USER=bench BENCH_PASSWORD="$(cat ~/.rusteck-bench-password)" ./scripts/bench.sh
```

- The script signs in **once** and never retries: every failed attempt counts towards
  `MAX_LOGIN_FAILURES`, `MAX_IP_LOGIN_FAILURES` and the captcha threshold. It stops with a clear
  error on 400 (bad credentials), 403 (setup pending / account disabled), 428 (captcha required —
  use `BENCH_TOKEN` instead) and 429 (locked out).
- Before any load, every endpoint is probed once and must answer `200`; a 401/403 with the token
  (expired token, user without the `metrics` permission, scoped API token) aborts the run, so you
  never benchmark an error page.
- The token is never printed. curl reads it from a private temp file; `hey` / `wrk` take it as a
  `-H` argument, so it is visible in the local process list while they run.
- Endpoints are configurable (space-separated): `BENCH_PUBLIC_PATHS` (default
  `/api/healthz /api/readyz`) and `BENCH_AUTH_PATHS` (default `/api/metrics`; set it empty to skip),
  e.g. `BENCH_AUTH_PATHS="/api/metrics /api/users?page=1&page_size=20"`.
- An API token with `rate_limit` set throttles the load (429s); use one without a limit.

Optional load tools:

```bash
go install github.com/rakyll/hey@latest
BENCH_N=2000 BENCH_C=50 ./scripts/bench.sh
```

Release binary:

```bash
cd server && cargo build --release
# STATIC_DIR=../web/dist JWT_SECRET=… DATABASE_URL=… ./target/release/rusteck-server
```

## Memory

After warm-up:

```bash
ps -o pid,rss,command -p "$(pgrep -n rusteck-server)"
```

`rss` is in kilobytes on Linux/macOS `ps`.

## Publishing results

When opening an issue or updating the README, include:

- commit SHA or tag (`v0.1.0`)
- OS / CPU / RAM
- `DATABASE_URL` kind (SQLite / Postgres)
- release vs debug build
- tool output (`hey` / `wrk` / script)

Do **not** treat debug `cargo run` numbers as production performance.
