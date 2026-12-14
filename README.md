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
- **Operation logs** for every write request: user, method, path, status, latency, IP.
- **JWT auth** with Argon2 password hashing.
- **One binary in production**: the server can serve the built front end itself.

## Stack

| | |
|---|---|
| Server | Axum 0.8, SeaORM 2 (PostgreSQL; MySQL/SQLite supported), utoipa, jsonwebtoken, argon2 |
| Web | Vite, React 19, TypeScript, Tailwind CSS v4, shadcn/ui (Base UI), TanStack Query, React Router, zustand |

## Quick start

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
(dashboard and profile only). The first start creates the tables and these accounts; change the passwords.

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
| `JWT_SECRET` | insecure dev value (warns) | **set this in production** |
| `JWT_EXPIRE_HOURS` | `24` | |
| `STATIC_DIR` | unset | serve the built front end from `/` |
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
  src/seed.rs       first-run data
  tests/rbac.rs     end-to-end tests on in-memory SQLite
web/
  src/pages/        pages, resolved from menu.component
  src/components/   layout, dynamic page loader, shared UI
  src/components/ui shadcn/ui components
  src/lib/          API client, types, queries, icons, theme
```

## Development

```bash
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

```bash
cd web && pnpm build
```

The integration tests need no database service: they run against in-memory SQLite.

## Roadmap

- [ ] CRUD code generator (entity → handlers → page), like gin-vue-admin's *AutoCode*
- [ ] Dictionaries, file upload, system config
- [ ] Token revocation on password change / logout (token version or denylist)
- [ ] Permission cache instead of a query per request
- [ ] i18n (English / 简体中文)
- [ ] Dockerfile for a single image

Contributions are welcome. Please run the checks above before opening a pull request.

## License

[MIT](LICENSE)
