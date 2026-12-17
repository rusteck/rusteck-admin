# rusteck

<p align="center">
  <strong>Open-source admin scaffold in Rust + React</strong><br/>
  Separated frontend/backend · Solid RBAC · Plugins · One binary to deploy
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Axum%20%2B%20SeaORM-dea584?logo=rust" />
  <img alt="React" src="https://img.shields.io/badge/React-19%20%2B%20shadcn%2Fui-61dafb?logo=react" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue" />
</p>

<p align="center">
  English | <a href="README.zh-CN.md">简体中文</a>
</p>

---

The Rust ecosystem has long lacked a **well-integrated** admin scaffold — permissions, menus, codegen, plugins, tenancy and queues wired together — so teams rebuild the same plumbing.  
**rusteck** exists to fill that gap: clone it, extend it, ship business features faster, and share the base as open source.

| Docs | Link |
|------|------|
| 5‑minute plugin | [docs/plugin-5min.md](docs/plugin-5min.md) |
| Full module tutorial | [docs/business-module.md](docs/business-module.md) |
| Contributing | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Changelog | [CHANGELOG.md](CHANGELOG.md) |
| Security | [SECURITY.md](SECURITY.md) |

## Try it in one minute

```bash
docker compose --profile demo up --build
```

Open [http://localhost:8080](http://localhost:8080) and finish the setup wizard (token in `docker compose logs admin`, the `/setup?token=` line).

```bash
# Or a plain image
docker build -t rusteck-admin .
docker run --rm -p 8080:8080 -e JWT_SECRET=change-me -v rusteck-data:/data rusteck-admin
```

| Probe | URL |
|------|------|
| Liveness | `GET /api/healthz` |
| Readiness | `GET /api/readyz` |
| Metrics | `GET /api/metrics` |
| API docs | [http://localhost:8080/swagger-ui](http://localhost:8080/swagger-ui) |

> Use a real `JWT_SECRET` on any shared host; prefer PostgreSQL / MySQL in production.

## 1. Introduction

**rusteck** is a full-stack admin scaffold on **Rust (Axum + SeaORM)** and **React + shadcn/ui**, with:

- JWT auth and Argon2 password hashing  
- Dynamic menus/routes, per-route RBAC, button permissions, data scopes  
- Code generator and compile-time plugins  
- Multi-tenancy, departments / positions  
- Task queue, scheduled jobs, in-app notifications  
- Media library, Excel, form designer, live system settings  

Goal: **start building business modules immediately**, not re-assemble auth and admin plumbing.

### Why rusteck

| | |
|---|---|
| **Performance** | Tokio / Axum, low RSS, multi-tenant friendly |
| **Simple deploy** | One release binary serves API + UI + Swagger |
| **Extensible** | Plugins, codegen (`dto` / `service` / `api`), `modules/` slices |
| **Admin-complete** | Auth, tenancy, queue, media, import/export, observability |

## 2. Screenshots

| | |
|---|---|
| ![Dashboard](docs/screenshots/dashboard.png) | ![Users](docs/screenshots/users.png) |
| ![Menus](docs/screenshots/menus.png) | ![Role permissions](docs/screenshots/role-permissions.png) |
| ![Code generator](docs/screenshots/codegen.png) | ![Jobs](docs/screenshots/jobs.png) |
| ![Plugins](docs/screenshots/plugins.png) | ![Files](docs/screenshots/files.png) |
| ![Dictionaries](docs/screenshots/dicts.png) | ![Operation logs](docs/screenshots/logs.png) |
| ![Server monitor](docs/screenshots/server.png) | ![Dark theme](docs/screenshots/dashboard-dark.png) |
| ![Settings](docs/screenshots/settings.png) | ![Login](docs/screenshots/login.png) |

## 3. Getting started

### 3.1 Requirements

- Rust (stable)
- Node.js 24 + pnpm
- Docker (PostgreSQL for local dev; Redis optional)

### 3.2 Local development

```bash
docker compose up -d          # add --profile redis if needed

cd server && cp .env.example .env && cargo run

cd web && pnpm install && pnpm dev
```

Open [http://localhost:5173](http://localhost:5173).

| Account | Password | Access |
|---------|----------|--------|
| `admin` | `123456` | Full |
| `demo` | `123456` | Dashboard + profile |

First boot creates tables and those accounts, then the **setup wizard** (needs `SETUP_TOKEN` from the server log). Change the default password promptly.

### 3.3 Production

```bash
cd web && pnpm build
cd ../server && cargo build --release
```

Run `server/target/release/rusteck-server` with `STATIC_DIR=../web/dist`, a real `JWT_SECRET`, and `DATABASE_URL`.

## 4. Tech stack

| Layer | Choice |
|------|--------|
| Server | Axum 0.8, SeaORM 2, utoipa, jsonwebtoken, Argon2 |
| Database | PostgreSQL (recommended); MySQL / SQLite supported |
| Cache | Optional Redis for multi-instance |
| Web | Vite, React 19, TypeScript, Tailwind v4, shadcn/ui, TanStack Query, React Router, Zustand |
| Docs | Swagger UI at `/swagger-ui` |

## 5. Layout

```text
rusteck/
├── server/
│   ├── src/
│   │   ├── api/            # router assembly + shims
│   │   ├── modules/        # core vertical slices
│   │   ├── plugins/        # business plugins
│   │   ├── scope/          # tenant + data scope
│   │   ├── queue.rs / jobs / codegen / …
│   └── tests/
├── web/src/{pages,plugins,components,…}
├── docs/
├── scripts/bench.sh
└── docker-compose.yml
```

### Permission pipeline

```text
request → require_auth → operation log (writes) → require_permission → handler
```

Tiers: **public** → **session** (signed in) → **protected** (granted API). Only protected routes appear in the grant list.

## 6. Features

**Auth & org** — users, roles, menus, APIs, button codes; data scopes (`all` / `roles` / `self` / `dept` / `dept_and_below`); departments & positions; multi-tenancy; role switching.

**Productivity** — code generator; plugins; form designer; AI assist; MCP endpoint.

**Ops & security** — operation / login / error logs; captcha & lockout; API tokens; queue (retry, priority); cron jobs; SSE notifications; media (local/S3, chunked); Excel & export templates; `healthz` / `readyz` / `metrics`; request IDs.

**UI** — dynamic sidebar, tabs, ⌘K, themes, i18n, dashboard, server monitor, live system settings.

## 7. Extending

| Goal | Path |
|------|------|
| First business module | [Tutorial](docs/business-module.md) / [5‑minute plugin](docs/plugin-5min.md) |
| Codegen | `CODEGEN_ROOT=.. cargo run` → generate → restart |
| Hand-written plugin | `Plugin` trait; see `server/src/plugins/notice/` |
| Core feature | `server/src/modules/<name>/` + `crate::scope::*` |

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
cd web && pnpm lint && pnpm test && pnpm build
```

Latency smoke: `./scripts/bench.sh` — see [docs/benchmark.md](docs/benchmark.md).

## 8. Configuration

Environment variables (or `server/.env`):

| Variable | Default | |
|---|---|---|
| `DATABASE_URL` | unset | `postgres://…`, `mysql://…` or `sqlite://…`. Unset (and nothing in `DATABASE_FILE`): browser `/setup` can pick a database |
| `DATABASE_FILE` | `data/database.url` | saved URL from browser setup; `DATABASE_URL` wins when both set |
| `DATABASE_URL_<ALIAS>` | unset | extra DBs (e.g. `DATABASE_URL_REPORTS`) for plugins |
| `SERVER_ADDR` | `0.0.0.0:8080` | |
| `JWT_SECRET` | random per start | **set in production** |
| `JWT_EXPIRE_HOURS` | `24` | |
| `STATIC_DIR` | unset | serve built frontend from `/` |
| `UPLOAD_DIR` / `UPLOAD_MAX_MB` | `uploads` / `10` | media storage / size |
| `STORAGE` | `local` | `s3` for S3-compatible buckets |
| `S3_BUCKET` / `S3_REGION` / `S3_ENDPOINT` | – / `us-east-1` / – | |
| `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY` | – | |
| `S3_VIRTUAL_HOSTED` | `false` | `true` for OSS / COS style addressing |
| `S3_PUBLIC_URL` | – | CDN / public bucket base URL |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_SECURITY` | – / by security / `starttls` | password-reset mail |
| `SMTP_USER` / `SMTP_PASSWORD` / `SMTP_FROM` | – | |
| `DEMO_MODE` | `false` | show demo accounts on login |
| `CAPTCHA_AFTER_FAILURES` | `3` | `0` always, `-1` never |
| `MAX_LOGIN_FAILURES` / `LOGIN_LOCKOUT_MINUTES` | `10` / `15` | |
| `SINGLE_LOGIN` | `false` | new sign-in ends other sessions |
| `SCHEDULER` | `true` | run cron jobs in this process |
| `QUEUE_WORKERS` | `4` | `0` = leave queue to other instances |
| `REDIS_URL` | unset | multi-instance shared captchas / cache events |
| `SETUP_TOKEN` | random per start | first-run wizard |
| `ANTHROPIC_API_KEY` | unset | AI assist (Claude) |
| `OPENAI_API_KEY` / `OPENAI_BASE_URL` | unset / OpenAI | OpenAI-compatible AI |
| `AI_MODEL` / `AI_PROVIDER` | `claude-opus-5-5` / – | |
| `CODEGEN_ROOT` | unset | write generated code; **dev only** |
| `RUST_LOG` | `rusteck_server=info,tower_http=info` | |

## 9. Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security issues per [SECURITY.md](SECURITY.md).

## 10. License

[MIT](LICENSE)
