# rusteck

English | [简体中文](README.zh-CN.md)

An admin scaffold in the spirit of [gin-vue-admin](https://github.com/flipped-aurora/gin-vue-admin),
built with **Rust (Axum + SeaORM)** on the back end and **React + shadcn/ui** on the front end.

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
- **Code generator**: describe a table (or pick an existing one) and get a plugin with entity, CRUD
  API, menu, button permissions and a list page with search and a form. Preview it, or write it into
  the checkout; generated plugins can be removed again.
- **Plugins**: a `Plugin` trait bundles tables, routes, menus, seed data and job handlers;
  front-end pages and UI slots (e.g. the dashboard) are picked up by folder. `notice` is the example.
- **Scheduled jobs**: cron schedules (seconds optional), run now, run history, handlers from code.
- **Dictionaries and parameters**: enum values with colored tags for forms and tables; key/value
  settings, some public (site name, footer).
- **Media library**: uploads with type allowlist and size limit, grid/list view, avatars.
- **Excel import/export** for users and logs.
- **Security**: captcha after failed logins, account lockout, token revocation on logout and
  password change, optional single sign-in.
- **First-run wizard**: replaces the default admin credentials and names the site.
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

## Stack

| | |
|---|---|
| Server | Axum 0.8, SeaORM 2 (PostgreSQL; MySQL/SQLite supported), utoipa, jsonwebtoken, argon2 |
| Web | Vite, React 19, TypeScript, Tailwind CSS v4, shadcn/ui (Base UI), TanStack Query, React Router, zustand |

## Try it with Docker

```bash
docker build -t rusteck-admin .
```

```bash
docker run --rm -p 8080:8080 -v rusteck-data:/data rusteck-admin
```

Open http://localhost:8080 and sign in with **admin / 123456**. The image uses SQLite in the `/data`
volume, so nothing else is needed. Set `JWT_SECRET` to keep sessions across restarts, and
`DATABASE_URL` to use PostgreSQL or MySQL instead.

## Development setup

Requires Rust (stable), Node 24 + pnpm, and Docker (for PostgreSQL).

```bash
docker compose up -d
```

```bash
cd server && cp .env.example .env && cargo run
```

```bash
cd web && pnpm install && pnpm dev
```

Open http://localhost:5173 and sign in with **admin / 123456** (everything) or **demo / 123456**
(dashboard and profile only). The first start creates the tables and these accounts, and the login page
sends you to a setup wizard that replaces the default admin password (and can drop `demo`).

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
| `DATABASE_URL` | `postgres://rusteck:rusteck@localhost:5432/rusteck` | `mysql://…` and `sqlite://…` also work |
| `SERVER_ADDR` | `0.0.0.0:8080` | |
| `JWT_SECRET` | random per start (warns) | **set this in production**; unset means sessions end on restart |
| `JWT_EXPIRE_HOURS` | `24` | |
| `STATIC_DIR` | unset | serve the built front end from `/` |
| `UPLOAD_DIR` / `UPLOAD_MAX_MB` | `uploads` / `10` | media library storage and size limit |
| `CAPTCHA_AFTER_FAILURES` | `3` | `0` always, `-1` never |
| `MAX_LOGIN_FAILURES` / `LOGIN_LOCKOUT_MINUTES` | `10` / `15` | account lockout |
| `SINGLE_LOGIN` | `false` | a new sign-in ends the user's other sessions |
| `SCHEDULER` | `true` | run scheduled jobs in this process |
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

**With the code generator** (*System → Code Generator*, start the server with `CODEGEN_ROOT=..`):
fill in the fields or start from a table, preview, *Generate*, then restart `cargo run`. You get
`server/src/plugins/<name>/` and `web/src/pages/plugins/<name>/index.tsx`, registered in
`server/src/plugins/mod.rs`, with menus and buttons seeded once. Edit the result freely.

**As a plugin by hand**: implement `Plugin` (see `server/src/plugins/notice/`) and list it in
`plugins::installed()`. `migrate` creates tables, `pages` adds menus, `routes` / `session_routes` add
APIs, `jobs` adds job handlers. Put pages in `web/src/pages/plugins/<name>/`; to render into a UI
slot, export `slots` from `web/src/plugins/<name>/index.tsx`.

**In the core**:

1. **Back end**: add a module under `server/src/api/`, annotate handlers with `#[utoipa::path]`, and
   merge its `routes()` into the protected router in `api/mod.rs`. New entities go in
   `server/src/entity/` with a migration in `server/src/migration.rs`.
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
  tests/rbac.rs     end-to-end tests on in-memory SQLite
web/
  src/pages/        pages, resolved from menu.component
  src/components/   layout, dynamic page loader, shared UI
  src/components/ui shadcn/ui components
  src/lib/          API client, types, queries, icons, theme, dictionaries, plugin slots
  src/pages/plugins plugin pages
  src/plugins/      plugin UI slot components
```

## Development

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm build
```

The integration tests need no database service: they run against in-memory SQLite. To run them on
PostgreSQL or MySQL (as CI does), point `TEST_DATABASE_URL` at a server; each test creates its own
`rusteck_t_*` database there:

```bash
cd server && TEST_DATABASE_URL=postgres://rusteck:rusteck@localhost:5432/postgres cargo test --test rbac
```

## Roadmap

- [x] CRUD code generator, plugins, scheduled jobs
- [x] Dictionaries, parameters, media library, Excel import/export
- [x] Token revocation, captcha and lockout, permission cache
- [x] Data scope, role switching, first-run wizard
- [ ] Object storage backends (S3 / OSS) for the media library
- [ ] Generator: relations between tables and per-field filters
- [ ] Multi-tenancy

Contributions are welcome. Please run the checks above before opening a pull request.

## License

[MIT](LICENSE)
