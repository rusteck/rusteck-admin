# rusteck

English | [简体中文](README.zh-CN.md)

**Open-source admin scaffold** in the spirit of [gin-vue-admin](https://github.com/flipped-aurora/gin-vue-admin):
**Rust (Axum + SeaORM)** + **React + shadcn/ui**. Built to be forked, extended with plugins, and run as one binary.

[Quick start](#try-it-in-one-minute) · [Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md) · [5‑minute plugin](docs/plugin-5min.zh-CN.md)

### Why rusteck

| | |
|---|---|
| **Performance** | Async Rust (Tokio / Axum), low RSS, suitable for dense multi-tenant installs |
| **One deploy unit** | Release binary serves API + built UI (+ Swagger) |
| **Extensible** | Compile-time plugins, code generator (`dto` / `service` / `api`), `modules/` slices |
| **Admin-complete** | RBAC, data scope, tenants, queue, jobs, media, Excel, notifications… |

### Try it in one minute

```bash
docker compose --profile demo up --build
```

Open http://localhost:8080 → finish the setup wizard (token in `docker compose logs admin`).
Or: `docker build -t rusteck-admin . && docker run --rm -p 8080:8080 -v rusteck-data:/data rusteck-admin`.

Health: `GET /api/healthz` · Ready: `GET /api/readyz` · Metrics: `GET /api/metrics`.

---

## Features

- **RBAC**: users ↔ roles ↔ menus / APIs, managed from the UI.
- **API permissions per route**: each protected request is checked against the caller's roles by
  route template + method (`PUT /api/users/{id}`). The `admin` role bypasses the check.
- **Dynamic menus and routes**: the sidebar and the pages a user can open come from the server.
  A menu's `component` maps to `web/src/pages/<component>.tsx`.
- **API registry from code**: handlers are documented with `utoipa`; on startup (or *Sync* in the UI)
  every protected route is registered for permission assignment. Swagger UI at `/swagger-ui`.
- **Button permissions**: actions inside a page (create, edit, delete…) are menu entries with a code
  such as `system:user:create`, granted to roles like any menu. `<Can code="…">` / `usePermission()`
  hide what the user may not do; the API check above still guards the server.
- **Data scope and role switching**: a role sees all data, its chosen roles' users, or only its own;
  users with several roles switch between them, each with its own home page.
- **Operation and login logs**: every write request with masked request/response bodies; every
  sign-in attempt. Both filterable and exportable.
- **Error log**: every 500 and panic is recorded with its request and user (callers only see a
  generic message) and can be marked resolved with a note.
- **API tokens**: long-lived `rtk_…` tokens for scripts, acting as a chosen user with that user's
  roles; shown once, stored hashed, revoked at once. A token can't mint tokens or change passwords.
  A token can be limited to chosen APIs and to so many requests a minute (shared across instances).
- **Multi-tenancy**: organizations share one installation and one set of tables (`tenant_id`).
  Each tenant gets an admin role and first user, an optional user limit and end date; its users
  see only their tenant's users, roles, forms, files, logs and generated records, can't call the
  routes that run the installation, and can grant roles only what they hold. Platform users see
  every tenant. Disabling or expiring a tenant signs its users out at once.
- **Form designer**: drag fields (text, number, choices from a list or a dictionary, switch, date,
  sections…) onto a canvas, set required/limits/width, preview, and share `/f/<key>`; answers are
  checked on the server, listed, and exported to Excel.
- **AI assist**: "Generate with AI" drafts a form or a code generator module from a sentence. Claude
  by default (`ANTHROPIC_API_KEY`, structured JSON output), or any OpenAI-compatible endpoint;
  answers are validated like hand-made ones and retried once with the error.
- **MCP server**: `POST /api/mcp` lets AI clients (Claude Code, Claude Desktop…) list and call the
  admin API with an API token, under that user's permissions, token scopes and rate limit.
- **Code generator**: describe a table (or pick an existing one) and get a plugin with entity, CRUD
  API, menu, button permissions and a list page with search and a form. Fields can be filters (exact,
  contains or range), reference another generated table (a select in the form, its label in the
  list) and the list exports to Excel. Preview it, or write it into the checkout; removing a
  generated plugin also clears its menus, APIs and, if asked, its table. Its templates can be
  overridden per project from the UI (kept in `server/codegen-templates/`), extra files can be
  generated from your own templates, and a module can keep its table in another database.
- **Plugins**: a `Plugin` trait bundles tables, routes, menus, seed data and job handlers;
  front-end pages and UI slots (e.g. the dashboard) are picked up by folder. `notice` is the example.
  A plugin can be packed as a zip and imported into another checkout from the UI.
- **Scheduled jobs**: cron schedules (seconds optional), run now, run history, handlers from code.
- **Task queue**: mail and exports run in the background, kept in the database so a restart loses
  nothing; failures are retried with growing waits, a dead server's tasks are taken over, and what
  fails for good is listed with its reason and a retry button. Plugins add their own tasks.
- **Notifications**: a bell with the unread count, live pop-ups (server-sent events) and a
  notification center; send one to everyone, to roles or to chosen users, or from code.
- **Dictionaries and parameters**: enum values with colored tags for forms and tables; key/value
  settings, some public (site name, footer).
- **Media library**: uploads with type allowlist and size limit, grid/list view, avatars, nested
  categories with batch move; local disk or any S3-compatible bucket; large files go up in
  resumable chunks.
- **Excel import/export** for users and logs, and **export templates**: pick any table's columns,
  headers, filters and sort order in the UI, export through it and import in the same layout
  (secrets such as password hashes are never offered). Templates show up in the matching business
  pages (users, generated modules) and can be limited to some roles.
- **Several instances**: with `REDIS_URL`, captchas, login failures and reset codes are shared and
  permission or settings changes reach every instance at once; scheduled jobs run once.
- **Security**: captcha after failed logins, account lockout, token revocation on logout and
  password change, optional single sign-in, password reset by mailed code (with SMTP set up).
- **First-run wizard**: replaces the default admin credentials and names the site, guarded by a
  setup token from the server log.
- **System settings**: captcha and lockout thresholds, single sign-in, session length and upload
  limit change from the UI and apply at once; a mail test; menus, dictionaries and parameters move
  between environments as one JSON file (with a dry-run preview before import).
- **Menus**: external links, embedded pages (iframe), route query, keep-alive pages.
- **Admin UI**: dashboard with write activity, tabs for visited pages (right-click to close others),
  ⌘K page search, breadcrumbs, light/dark theme, accent colors, English / 简体中文, and tables with
  filters, column settings, batch actions and pagination.
- **Server monitor**: CPU, memory, disks and process figures of the host, refreshed live.
- **JWT auth** with Argon2 password hashing.
- **One binary in production**: the server can serve the built front end itself.

## Screenshots

| | |
|---|---|
| ![Dashboard](docs/screenshots/dashboard.png) | ![Users](docs/screenshots/users.png) |
| ![Menus and buttons](docs/screenshots/menus.png) | ![Role permissions](docs/screenshots/role-permissions.png) |
| ![Code generator](docs/screenshots/codegen.png) | ![Jobs](docs/screenshots/jobs.png) |
| ![Plugins](docs/screenshots/plugins.png) | ![Files](docs/screenshots/files.png) |
| ![Dictionaries](docs/screenshots/dicts.png) | ![Operation logs](docs/screenshots/logs.png) |
| ![Server monitor](docs/screenshots/server.png) | ![Dark theme](docs/screenshots/dashboard-dark.png) |
| ![System settings](docs/screenshots/settings.png) | ![Login](docs/screenshots/login.png) |

## Stack

| | |
|---|---|
| Server | Axum 0.8, SeaORM 2 (PostgreSQL; MySQL/SQLite supported), utoipa, jsonwebtoken, argon2 |
| Web | Vite, React 19, TypeScript, Tailwind CSS v4, shadcn/ui (Base UI), TanStack Query, React Router, zustand |

## Try it with Docker

**Compose demo** (build + run, SQLite volume, `DEMO_MODE=true`):

```bash
docker compose --profile demo up --build
```

**Plain image**:

```bash
docker build -t rusteck-admin .
docker run --rm -p 8080:8080 -e JWT_SECRET=change-me -v rusteck-data:/data rusteck-admin
```

Open http://localhost:8080: the first visit runs the setup wizard (setup token in the container log,
line with `/setup?token=`). Set a real `JWT_SECRET` for any shared host; set `DATABASE_URL` for
PostgreSQL or MySQL. See [docs/release.zh-CN.md](docs/release.zh-CN.md) for a public-demo checklist.

## Development setup

Requires Rust (stable), Node 24 + pnpm, and Docker (for PostgreSQL).

```bash
docker compose up -d
```

Add `--profile redis` to also start Redis, for trying `REDIS_URL` and several instances.

```bash
cd server && cp .env.example .env && cargo run
```

```bash
cd web && pnpm install && pnpm dev
```

Open http://localhost:5173 and sign in with **admin / 123456** (everything) or **demo / 123456**
(dashboard and profile only). The first start creates the tables and these accounts, and the login page
sends you to a setup wizard that replaces the default admin password (and can drop `demo`). The
wizard asks for the setup token from the server log, so only whoever runs the server can claim the
admin account.

API docs: http://localhost:8080/swagger-ui

### Production

```bash
cd web && pnpm build
```

```bash
cd server && cargo build --release
```

Run `server/target/release/rusteck-server` with `STATIC_DIR=../web/dist`, a real `JWT_SECRET` and
your `DATABASE_URL`. It serves the UI, the API and Swagger from one port.

## Configuration

Environment variables (or `server/.env`):

| Variable | Default | |
|---|---|---|
| `DATABASE_URL` | unset | `postgres://…`, `mysql://…` or `sqlite://…`. Unset (and nothing saved in `DATABASE_FILE`): the server starts in **database setup** mode and `/setup` lets you pick one in the browser — test the connection, create the database, save |
| `DATABASE_FILE` | `data/database.url` | where a database chosen in the browser is saved; `DATABASE_URL` wins when both are set |
| `DATABASE_URL_<ALIAS>` | unset | more databases, e.g. `DATABASE_URL_REPORTS`; a generated module (or any plugin's `database()`) can keep its tables there |
| `SERVER_ADDR` | `0.0.0.0:8080` | |
| `JWT_SECRET` | random per start (warns) | **set this in production**; unset means sessions end on restart |
| `JWT_EXPIRE_HOURS` | `24` | |
| `STATIC_DIR` | unset | serve the built front end from `/` |
| `UPLOAD_DIR` / `UPLOAD_MAX_MB` | `uploads` / `10` | media library storage and size limit (the limit can also be changed under System Settings) |
| `STORAGE` | `local` | `s3` keeps uploads in any S3-compatible bucket (AWS S3, MinIO, RustFS, Cloudflare R2, Aliyun OSS, Tencent COS) |
| `S3_BUCKET` / `S3_REGION` / `S3_ENDPOINT` | – / `us-east-1` / – | the bucket; set the endpoint for anything but AWS |
| `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY` | – | bucket credentials |
| `S3_VIRTUAL_HOSTED` | `false` | `true` for `bucket.endpoint` addressing (OSS, COS) |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_SECURITY` | – / by security / `starttls` | outgoing mail (password reset codes); `tls` for port 465, `none` for a local relay |
| `SMTP_USER` / `SMTP_PASSWORD` / `SMTP_FROM` | – | SMTP login and sender, e.g. `rusteck <noreply@example.com>` |
| `DEMO_MODE` | `false` | public demo: the login page shows the demo accounts |
| `S3_PUBLIC_URL` | – | link files straight to the bucket or a CDN; unset, the server streams them at `/uploads` |
| `CAPTCHA_AFTER_FAILURES` | `3` | `0` always, `-1` never |
| `MAX_LOGIN_FAILURES` / `LOGIN_LOCKOUT_MINUTES` | `10` / `15` | account lockout |
| `SINGLE_LOGIN` | `false` | a new sign-in ends the user's other sessions |
| `SCHEDULER` | `true` | run scheduled jobs in this process (several instances are safe: each run is claimed once) |
| `QUEUE_WORKERS` | `4` | background tasks (mail, exports) this process runs at a time; `0` leaves them to other instances, so at least one must run them |
| `REDIS_URL` | unset | e.g. `redis://:password@host:6379/0`; needed to run **several instances**: captchas, login failures and reset codes are shared, and changes to permissions and system settings reach every instance at once. With bucket storage, unfinished chunked uploads are kept in the bucket too, so any instance can take the next piece; with local storage, put `UPLOAD_DIR` and `UPLOAD_DIR.parts` on a shared disk |
| `SETUP_TOKEN` | random per start | token the first-run wizard asks for; printed in the log while setup is pending |
| `ANTHROPIC_API_KEY` | unset | turns on **AI assist** with Claude (`claude-opus-5-5` unless `AI_MODEL` says otherwise); `ANTHROPIC_BASE_URL` for a proxy |
| `OPENAI_API_KEY` / `OPENAI_BASE_URL` | unset / `https://api.openai.com/v1` | use any OpenAI-compatible endpoint instead (needs `AI_MODEL`); `AI_PROVIDER=anthropic\|openai` settles it when both keys are set |
| `AI_MODEL` | `claude-opus-5-5` | model for AI assist |
| `CODEGEN_ROOT` | unset | repository root the code generator writes into; unset = preview only. **Development only.** |
| `RUST_LOG` | `rusteck_server=info,tower_http=info` | |

## How permissions work

```
request ─▶ require_auth ─▶ operation log ─▶ require_permission ─▶ handler
            (JWT, user      (writes only)     (admin role, or a role
             enabled)                          granted METHOD + route)
```

Routes come in three tiers (see `server/src/api/mod.rs`):

| Tier | Example | Check |
|---|---|---|
| public | `POST /api/auth/login` | none |
| session | `GET /api/auth/menus`, `/api/dashboard/stats` | logged in |
| protected | everything under users, roles, menus, apis, operation-logs | logged in **and** granted |

Only protected routes appear in the API list for granting to roles.

## Adding a feature

**New here? Follow the [business module tutorial](docs/business-module.md)**: a complete example from
table to production, with an action, a background task, a notification, a job and a test.

**With the code generator** (*System → Code Generator*, start the server with `CODEGEN_ROOT=..`):
fill in the fields or start from a table, preview, *Generate*, then restart `cargo run`. You get
`server/src/plugins/<name>/` and `web/src/pages/plugins/<name>/index.tsx`, registered in
`server/src/plugins/mod.rs`, with menus and buttons seeded once. Edit the result freely.

**As a plugin by hand**: implement `Plugin` (see `server/src/plugins/notice/`) and list it in
`plugins::installed()`. `migrate` creates tables, `pages` adds menus, `routes` / `session_routes` add
APIs, `jobs` adds job handlers, `tasks` adds background tasks. Put pages in `web/src/pages/plugins/<name>/`; to render into a UI
slot, export `slots` from `web/src/plugins/<name>/index.tsx`.

**In the core**:

1. **Back end (prefer a vertical slice)**: follow `server/src/modules/users/` (`dto` + `service` + thin
   `api`), use `crate::scope::query` for tenant + data-scope filtering, and merge `routes()` into
   `api/mod.rs`. New entities go in `server/src/entity/` with a migration in `server/src/migration.rs`.
   Existing code under `server/src/api/` still works; put new logic in `modules/` when you can.
2. Restart the server: the new routes are registered automatically.
3. **Front end**: add `web/src/pages/<name>.tsx` (default export).
4. In the UI: *System → Menus* add a menu with component `<name>`, then grant the menu and the
   APIs to roles in *System → Roles*.

## Project layout

```
server/
  src/api/          HTTP handlers (one module per resource) and the router
  src/entity/       SeaORM entities (the schema)
  src/middleware/   auth, permission check, operation log
  src/migration.rs  schema migrations
  src/seed.rs       first-run data (named, once-only steps)
  src/plugins/      the Plugin trait, installed plugins, the notice example
  src/codegen/      code generator: spec, templates, table introspection
  src/jobs/         scheduler and built-in job handlers
  src/queue.rs      background task queue (built-in tasks in src/queue/)
  src/notify.rs     notifications
  tests/api/        end-to-end tests, one file per area, on in-memory SQLite
web/
  src/pages/        pages, resolved from menu.component
  src/components/   layout, dynamic page loader, shared UI
  src/components/ui shadcn/ui components
  src/lib/          API client, types, queries, icons, theme, dictionaries, plugin slots
  src/pages/plugins plugin pages
  src/plugins/      plugin UI slot components
```

## Development

Front-end TypeScript types follow the `web/src/lib/types.ts` and per-page interfaces pattern;
they are not generated from OpenAPI. When you change an API, check
`/api-docs/openapi.json` (or Swagger UI) and update the matching types by hand.
`web/src/lib/types.generated.ts` documents this convention.

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm lint && pnpm test && pnpm build
```

The integration tests need no database service: they run against in-memory SQLite. To run them on
PostgreSQL or MySQL (as CI does), point `TEST_DATABASE_URL` at a server; each test creates its own
`rusteck_t_*` database there:

```bash
cd server && TEST_DATABASE_URL=postgres://rusteck:rusteck@localhost:5432/postgres cargo test --test api
```

## Roadmap

- [x] CRUD code generator, plugins, scheduled jobs
- [x] Dictionaries, parameters, media library, Excel import/export
- [x] Token revocation, captcha and lockout, permission cache
- [x] Data scope, role switching, first-run wizard
- [x] Object storage (S3-compatible) and resumable chunked uploads
- [x] Generator: relations between tables, per-field filters, Excel export
- [x] System settings in the UI, password reset by mail, configuration export/import
- [x] Redis for several instances, API tokens, error log, media categories, export templates,
      custom generator templates
- [x] Multi-tenancy, form designer, AI assist (Claude / OpenAI-compatible), MCP server, plugin
      packages, token scopes and rate limits, several databases and choosing one in the browser
- [x] Task queue with retries, background exports, live notifications
- [x] Vertical modules (`modules/` + `scope::query`), codegen emits service/api/dto
- [x] Departments / positions, data scopes `dept` / `dept_and_below`
- [x] Field-level 422 validation, `/api/healthz` `/api/readyz` `/api/metrics`, request IDs
- [x] Queue priority, tenant export and destroy
- [x] Open-source pack: CONTRIBUTING, SECURITY, Changelog, issue/PR templates, bench script, demo Compose profile

Contributions are welcome — see [CONTRIBUTING.md](CONTRIBUTING.md). Please run the checks above before opening a pull request.

Latency smoke: [docs/benchmark.md](docs/benchmark.md) / `./scripts/bench.sh`.

## License

[MIT](LICENSE)
