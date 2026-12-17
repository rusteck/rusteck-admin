# Benchmark notes

Rough guidance for measuring **rusteck** yourself. Numbers vary by CPU, build flags, and database; always publish your machine and commit.

## What to measure

| Probe | Why |
|-------|-----|
| `GET /api/healthz` | Pure HTTP + app stack (no DB) |
| `GET /api/readyz` | Includes a DB ping |
| `GET /api/metrics` | Prometheus text scrape cost |
| Login + authenticated list | Real admin path (needs a test user) |

## Quick script

With the server running (Docker or `cargo run --release`):

```bash
chmod +x scripts/bench.sh
./scripts/bench.sh http://127.0.0.1:8080
```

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
