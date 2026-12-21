# rusteck

**Open-source Rust admin dashboard scaffold** — backend in **Axum + SeaORM**, UI in **React 19 + shadcn/ui**.  
Build an internal **admin panel** with JWT **RBAC**, dynamic menus, plugins, codegen, and multi-tenancy — then ship **one release binary** (API + SPA + Swagger).

<p align="center">
  <a href="https://github.com/rusteck/rusteck-admin/releases/tag/v0.2.0"><img alt="Release" src="https://img.shields.io/github/v/release/rusteck/rusteck-admin?include_prereleases&sort=semver" /></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Axum%20%2B%20SeaORM-dea584?logo=rust" />
  <img alt="React" src="https://img.shields.io/badge/React-19%20%2B%20shadcn%2Fui-61dafb?logo=react" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-blue" />
  <a href="https://github.com/rusteck/rusteck-admin/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/rusteck/rusteck-admin?style=social" /></a>
</p>

<p align="center">
  English | <a href="README.zh-CN.md">简体中文</a>
  · <a href="https://github.com/rusteck/rusteck-admin/releases/tag/v0.2.0">v0.2.0</a>
  · <a href="docs/getting-started.md">Getting started</a>
</p>

---

The Rust ecosystem still lacks a **batteries-included admin scaffold**: auth, menus, per-route permissions, codegen, plugins, tenancy, and queues usually get rebuilt from scratch.  
**rusteck** (this repo: [`rusteck-admin`](https://github.com/rusteck/rusteck-admin)) fills that gap — clone it, extend it, and spend time on product features instead of plumbing.

| You get | |
|---------|--|
| **Stack** | Rust / Axum / SeaORM · React / TypeScript / Vite / shadcn/ui |
| **Access control** | JWT + Argon2 · RBAC · button perms · data scopes · departments |
| **Extensibility** | Compile-time plugins · codegen (`dto` / `service` / `api`) · `modules/` |
| **Ops** | Docker demo · healthz/readyz/metrics · Postgres / MySQL / SQLite |

| Docs | Link |
|------|------|
| **Step-by-step usage** | [docs/getting-started.md](docs/getting-started.md) |
| **Directory layout** | [docs/directory.md](docs/directory.md) |
| 5‑minute plugin | [docs/plugin-5min.md](docs/plugin-5min.md) |
| Full module tutorial | [docs/business-module.md](docs/business-module.md) |
| Contributing | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Changelog | [CHANGELOG.md](CHANGELOG.md) |
| Security | [SECURITY.md](SECURITY.md) |

## Live demo

> Coming soon — placeholders until the demo site is up ([how it is hosted](docs/demo-site.md)).

| | |
|---|---|
| URL | `https://<demo-domain>` |
| Super Admin | `admin` / `<demo-password>` |
| Limited user | `demo` / `<demo-user-password>` |

Data is wiped every night (04:00 UTC+8); please don't enter real information. Uploads, system settings and changes to these accounts are disabled there.

## Try it in one minute

> Full steps (Docker / local / production): **[getting-started.md](docs/getting-started.md)**.

```bash
git clone https://github.com/rusteck/rusteck-admin.git
cd rusteck-admin
docker compose --profile demo up --build
```

1. Open [http://localhost:8080](http://localhost:8080)  
2. `docker compose logs admin | grep setup` → copy the setup token  
3. Finish the wizard and sign in  

| Probe | URL |
|------|------|
| health / ready (public) | `/api/healthz` · `/api/readyz` |
| metrics (auth) | `/api/metrics` — bearer token with permission |
| API docs | [http://localhost:8080/swagger-ui](http://localhost:8080/swagger-ui) |

> Use a real `JWT_SECRET` on any shared host; prefer PostgreSQL / MySQL in production.

### Prebuilt image (GHCR)

Every release tag publishes `ghcr.io/rusteck/rusteck-admin` (linux/amd64 + linux/arm64; tags `X.Y.Z`, `X.Y`, `latest`, `sha-…`):

```bash
docker run -d --name rusteck -p 8080:8080 -v rusteck-data:/data \
  -e JWT_SECRET="$(openssl rand -hex 32)" ghcr.io/rusteck/rusteck-admin:latest
docker logs rusteck 2>&1 | grep setup   # setup token for the wizard
```

In Compose, replace `build: .` with `image: ghcr.io/rusteck/rusteck-admin:latest`. Pin a version (`:0.1`) for real deploys.

### Deploy to Render

<a href="https://render.com/deploy?repo=https://github.com/rusteck/rusteck-admin"><img alt="Deploy to Render" src="https://render.com/images/deploy-to-render-button.svg" /></a>

One click creates the web service (GHCR image) and a free PostgreSQL from [`render.yaml`](render.yaml); `JWT_SECRET` and `SETUP_TOKEN` are generated — read `SETUP_TOKEN` under the service's **Environment** tab to finish the setup wizard. The free plan is for trying it out: the database expires after 30 days, the service sleeps after 15 idle minutes, and local uploads are lost on restart. Details: [getting-started.md](docs/getting-started.md#d-deploy-to-render).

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

Full guide: **[docs/getting-started.md](docs/getting-started.md)** (Docker / local / production).

### 3.1 Requirements

- Rust (stable), Node.js 24 + pnpm  
- Docker (PostgreSQL; Redis optional)

### 3.2 Local development

```bash
# 1) database
docker compose up -d

# 2) API
cd server && cp .env.example .env && cargo run

# 3) UI (other terminal)
cd web && pnpm install && pnpm dev
```

4. Open [http://localhost:5173](http://localhost:5173)  
5. Finish the setup wizard: it opens on first start and asks for the setup token the server log prints (`open /setup?token=…`, or set `SETUP_TOKEN`). It replaces the default `admin` / `123456` with the administrator name and password you choose (8+ characters), then you sign in with those  

| Account | Password | Access |
|---------|----------|--------|
| `admin` (or the name you chose) | the one you set in the wizard | Full |
| `demo` | the one you set in the wizard | Dashboard + profile; only if you tick "Keep the demo account" in the wizard, which then asks for a new password (the seeded `123456` is public) |

### 3.3 Production

```bash
cd web && pnpm build                # first: the release build embeds web/dist
cd ../server && cargo build --release
JWT_SECRET=… DATABASE_URL=… ./target/release/rusteck-server
```

The binary is the whole app: `web/dist` is compiled into it, so copy just `target/release/rusteck-server`; no `STATIC_DIR` and no `web/dist` next to it are needed (before 0.2.0 they were). It sends hashed `assets/` with a one-year cache (and the `.br` / `.gz` files `pnpm build` writes next to them when the browser accepts them), `index.html` with `no-cache`, and `index.html` for any other page path so the SPA's router takes over. Without a `web/dist` the server still compiles and serves the API only (cargo prints a warning); debug builds read `web/dist` from disk at run time instead of embedding it. Set `STATIC_DIR` to serve another build from disk without recompiling.

Pages are sent with a Content-Security-Policy (scripts only from the site itself, the inline theme script of `index.html` allowed by its hash, no `eval`), `X-Frame-Options: SAMEORIGIN` / `frame-ancestors 'self'`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: strict-origin-when-cross-origin` and a `Permissions-Policy` that turns off camera, microphone, location and the like. The sign-in token lives in `localStorage`, so the CSP is the backstop against XSS: an injected `<script>` or `onerror=` cannot run to read it. `/swagger-ui` gets a looser policy of its own (inline styles, `data:` images). Policy and reasoning: `server/src/web.rs`.

## 4. Tech stack

| Layer | Choice |
|------|--------|
| Server | Axum 0.8, SeaORM 2, utoipa, jsonwebtoken, Argon2 |
| Database | PostgreSQL (recommended); MySQL / SQLite supported |
| Cache | Optional Redis for multi-instance |
| Web | Vite, React 19, TypeScript, Tailwind v4, shadcn/ui, TanStack Query, React Router, Zustand |
| Docs | Swagger UI at `/swagger-ui` |

## 5. Layout

> **Loose files at the repo root are normal** (README, LICENSE, Docker, contributing).  
> App code lives only under `server/` and `web/`. Details: **[docs/directory.md](docs/directory.md)**.

```text
rusteck-admin/
├── README* / LICENSE / CHANGELOG / CONTRIBUTING* / SECURITY   ← docs for humans
├── Dockerfile / docker-compose.yml / .github/                 ← run & CI
├── docs/          guides & screenshots
├── scripts/       helpers
├── server/        Rust API  ← change here
│   └── src/{api,modules,plugins,entity,scope,codegen,…}
└── web/           React UI  ← change here
    └── src/{pages,plugins,components,lib,…}
```

| Task | Where |
|------|--------|
| Core admin (users, roles, …) | `server/src/modules/` |
| Pluggable business | `server/src/plugins/` + `web/src/pages/plugins/` |
| Menu page | `web/src/pages/…` (matches menu `component`) |
| Tenant / data scope | `server/src/scope/` |

### Permission pipeline

```text
request → require_auth → demo guard (DEMO_MODE only) → operation log (writes) → require_permission → handler
```

Tiers: **public** → **session** → **protected** (granted API).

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
cd web && pnpm lint && pnpm test && pnpm build && pnpm check:dist
# dependency audit (the Audit workflow): needs cargo-deny installed
cd server && cargo deny check && cd ../web && pnpm audit --prod --audit-level high
```

Latency smoke: `./scripts/bench.sh` (set `BENCH_TOKEN` to include auth-only endpoints such as `/api/metrics`) — see [docs/benchmark.md](docs/benchmark.md).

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
| `STATIC_DIR` | unset | not needed: release binaries carry the front end. Set it only to serve another build from disk at `/` instead of the embedded one |
| `UPLOAD_DIR` / `UPLOAD_MAX_MB` | `uploads` / `10` | media storage / size |
| `STORAGE` | `local` | `s3` for S3-compatible buckets |
| `S3_BUCKET` / `S3_REGION` / `S3_ENDPOINT` | – / `us-east-1` / – | |
| `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY` | – | |
| `S3_VIRTUAL_HOSTED` | `false` | `true` for OSS / COS style addressing |
| `S3_PUBLIC_URL` | – | CDN / public bucket base URL |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_SECURITY` | – / by security / `starttls` | password-reset mail |
| `SMTP_USER` / `SMTP_PASSWORD` / `SMTP_FROM` | – | |
| `DEMO_MODE` | `false` | public demo: show `DEMO_ACCOUNTS` on login and refuse risky writes (uploads, system settings, API tokens, mail/AI, changing the published accounts); see [demo-site.md](docs/demo-site.md) |
| `DEMO_ACCOUNTS` | – | `user:password,…` published on a demo's login page |
| `CAPTCHA_AFTER_FAILURES` | `3` | `0` always, `-1` never |
| `MAX_LOGIN_FAILURES` / `LOGIN_LOCKOUT_MINUTES` | `10` / `15` | |
| `MAX_IP_LOGIN_FAILURES` | `50` | failed logins per client address per lockout window (`0` never) |
| `TRUSTED_PROXIES` | unset (none) | reverse proxies whose `X-Forwarded-For` is believed, e.g. `10.0.0.0/8,127.0.0.1`; unset, the socket peer is the client. **Set it behind a proxy**, or every visitor shares the proxy's address (logs, login and captcha limits) |
| `SINGLE_LOGIN` | `false` | new sign-in ends other sessions |
| `SCHEDULER` | `true` | run cron jobs in this process |
| `QUEUE_WORKERS` | `4` | `0` = leave queue to other instances |
| `REDIS_URL` | unset | multi-instance shared captchas / cache events |
| `SETUP_TOKEN` | random per start | first-run wizard |
| `ANTHROPIC_API_KEY` / `ANTHROPIC_BASE_URL` | unset / Anthropic | AI assist (Claude); base URL for a proxy |
| `OPENAI_API_KEY` / `OPENAI_BASE_URL` | unset / OpenAI | OpenAI-compatible AI |
| `AI_MODEL` / `AI_PROVIDER` | `claude-opus-5-5` / – | model (required with OpenAI); `anthropic` or `openai` when both keys are set |
| `CODEGEN_ROOT` | unset | write generated code; **dev only**: outside a debug build with `RUSTECK_DEV=1` the server logs a warning and the server monitor shows it |
| `RUST_LOG` | `rusteck_server=info,tower_http=info` | |

## 9. Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report security issues per [SECURITY.md](SECURITY.md).

## 10. License

[MIT](LICENSE)
