# Changelog

All notable changes to this project are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project aims to adhere to [Semantic Versioning](https://semver.org/).

## [0.1.0] — 2026-12-17

First public scaffold release: an integrated Rust + React admin for teams that need a complete back-office base.

### Added

- RBAC (users, roles, menus, APIs), button permissions, data scopes including department trees
- Multi-tenancy (`tenant_id`), tenant export / destroy
- JWT auth, captcha / lockout, API tokens, operation / login / error logs
- Plugins + code generator (`dto` / `service` / `api`), form designer, AI assist, MCP endpoint
- Task queue (retries, priority), scheduled jobs, SSE notifications
- Media library (local / S3, chunked upload), Excel import/export and export templates
- Departments and positions under Organization
- Public `GET /api/healthz`, `/api/readyz`, `/api/metrics`, and `x-request-id`
- Field-level HTTP 422 validation responses
- Docker single-image quick start; Postgres (+ optional Redis) via Compose
- Vertical core modules under `server/src/modules/` with `scope::query`

### Security

- Argon2 password hashing; setup wizard gated by `SETUP_TOKEN`
- `CODEGEN_ROOT` is development-only (preview without it)
- Production should set `JWT_SECRET` and a real `DATABASE_URL`

[0.1.0]: https://github.com/rusteck/rusteck-admin/releases/tag/v0.1.0
