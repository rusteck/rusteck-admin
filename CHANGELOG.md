# Changelog

All notable changes to this project are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project aims to adhere to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.2] — 2026-12-20

### Added

- Release tags `vX.Y.Z` publish a multi-arch image (linux/amd64 + linux/arm64, built on native runners) to `ghcr.io/rusteck/rusteck-admin`, tagged `X.Y.Z`, `X.Y`, `latest` (not for pre-releases) and `sha-<commit>`, with OCI labels and a build provenance attestation; an existing tag can be published by hand (`workflow_dispatch`)
- CI builds the Docker image on every pull request (amd64, not pushed, GHA layer cache) and checks the container answers `/api/healthz`, so a broken Dockerfile shows up before a release
- One-click Render deploy: `render.yaml` Blueprint (GHCR image + free PostgreSQL, generated `JWT_SECRET` / `SETUP_TOKEN`) and a Deploy to Render button; README and getting-started document the GHCR image and the Render free-plan limits

### Fixed

- Concurrent logins could answer 500: Argon2 password checks (and hashing on password change/reset, user create/import, setup) ran on the async worker threads, so a burst of logins (every failed one costs a check, unknown usernames too since 0.1.1) stalled the runtime and in-flight Redis calls hit redis-rs's 500 ms response timeout; hashing now runs on the blocking pool, at most one per CPU at a time, so other requests and Redis replies keep flowing
- `scripts/bench.sh` benchmarked `/api/metrics` anonymously, which since it became permission-checked only timed the 401 path; it now takes `BENCH_TOKEN` (API token or JWT) or signs in once with `BENCH_USER`/`BENCH_PASSWORD` (no retries, so it can't trip the login lockout), checks every endpoint answers 200 before loading it, and skips auth-only endpoints with a notice when it has no token
- The web build bundled `src/pages/system/settings.test.tsx` (with testing-library, ~508 KB) because the dynamic page glob also matched test files, and a menu whose `component` pointed at it could load it; the glob now leaves out `*.test.tsx`, `*.spec.tsx`, `__tests__/` and `__mocks__/`, and CI fails when `dist/assets` contains a test chunk or testing-library code (`pnpm check:dist`)

## [0.1.1] — 2026-12-20

### Security

- Login, password reset, and authenticated API calls are refused while first-run setup is still pending (default `admin`/`demo` passwords cannot bypass the setup token)
- Completing setup deletes all API tokens and bumps every user's `token_version`
- Startup refuses known insecure `JWT_SECRET` placeholders (`change-me`, demo Compose secret, …) and secrets shorter than 16 characters; demo Compose leaves the secret unset so a random one is generated
- `GET /api/metrics` is permission-checked (no longer public); roles that can open server monitor inherit it via `grant:metrics`
- Platform users who aren't admins can no longer escalate their own privileges: they grant or revoke only menus/APIs their roles hold, assign or remove only roles within those permissions (user create, edit and Excel import), and cannot assign the platform `admin` role or edit, reset the password of, disable or delete an admin's account; only platform admins grant freely
- Login lockout counts failures atomically (concurrent guesses could all read the same count and get past `MAX_LOGIN_FAILURES` and the captcha); failed logins are also limited per client address (`MAX_IP_LOGIN_FAILURES`, default 50 per lockout window, keyed on the socket peer or the proxy-appended `X-Forwarded-For` hop so a forged header doesn't reset it); unknown usernames get a dummy Argon2 check so response time no longer reveals which accounts exist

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

[Unreleased]: https://github.com/rusteck/rusteck-admin/compare/v0.1.2...HEAD
[0.1.2]: https://github.com/rusteck/rusteck-admin/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/rusteck/rusteck-admin/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/rusteck/rusteck-admin/releases/tag/v0.1.0
