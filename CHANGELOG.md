# Changelog

All notable changes to this project are documented in this file.
Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project aims to adhere to [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] — 2026-12-21

### Upgrade notes / breaking

- **Behind a reverse proxy, set `TRUSTED_PROXIES`.** It is empty by default, and a private socket peer is no longer taken for a proxy by itself: without it `X-Forwarded-For` is ignored and every visitor shares the proxy's address in logs and for the per-address login, captcha and password-reset limits. List only your proxies (CIDR blocks or addresses, comma-separated)
- **Public demos (`DEMO_MODE`) need `DEMO_USER_PASSWORD`** in `deploy/demo/.env`: setup that keeps the `demo` account now requires a new password for it (`demo_password`), so `demo` / `123456` no longer survives. `deploy/demo/reset.sh` refuses to run without it
- **Role and position codes are unique per tenant.** Migrations `m20261225_000001_role_code_per_tenant` and `m20261226_000001_position_code_per_tenant` run automatically at startup on Postgres, MySQL and SQLite and keep every row and id; nothing to do. Going back to 0.1.x afterwards fails once two tenants share a code
- **`STATIC_DIR` is no longer needed**: the release binary and the Docker image carry the web build. Remove it unless you mean to serve another build from disk instead of the embedded one
- New passwords need at least 8 characters (existing passwords keep working until changed)
- `/api/params` refuses `system.config` and `system.initialized` (400): change settings with `PUT /api/system/config` or a bundle import
- With Redis, use `maxmemory-policy volatile-ttl` or `noeviction` (not `allkeys-*`)

### Added

- CI: an Audit workflow (pushes, pull requests and weekly) runs `cargo deny check` against `server/deny.toml`, which covers RustSec advisories, a permissive-only license allow-list, crates.io-only sources and duplicate versions as warnings. It also runs `pnpm audit --prod --audit-level high`, which fails on high or critical advisories in shipped front-end dependencies; the full audit, dev tooling included, is printed without failing
- Integration tests for chunked uploads (pieces out of order, repeated or missing, size limits, other users' uploads, path traversal in ids and names), configuration bundles, System Settings (every bound and what each setting does), positions (including tenants), "Forgot password?" (unknown addresses get the same answer, per-address rate limit) and role switching
- `server/.env.example` lists the AI variables (`ANTHROPIC_*`, `OPENAI_*`, `AI_MODEL`, `AI_PROVIDER`), `DATABASE_URL_<ALIAS>`, `DATABASE_FILE` and `DEMO_ACCOUNTS`
- The release binary now contains the front end: `web/dist` is compiled in (rust-embed), so the one file serves API, pages and Swagger as the README says. `STATIC_DIR` still serves a build from disk instead; debug builds read `web/dist` at run time, and without one the server still compiles (API only, with a cargo warning). The Docker image no longer copies `web/dist` separately or sets `STATIC_DIR`, and a `STATIC_DIR` without an `index.html` (such as the old image's `/app/web`) falls back to the embedded build with a warning
- Pages: hashed `assets/` are cached for a year, `index.html` is `no-cache` with an `ETag`, missing files under `assets/` (or with an extension) are 404 instead of `index.html`, text types say `charset=utf-8`, and `pnpm build` writes `.br` / `.gz` copies of the assets that the server sends to browsers that accept them
- Security headers on pages: a Content-Security-Policy (scripts from the site only, the inline theme script by hash, no `unsafe-eval`; inline styles, `data:` / `https:` images and `http(s)` frames for embedded menus allowed), `X-Frame-Options: SAMEORIGIN`, `X-Content-Type-Options: nosniff`, `Referrer-Policy: strict-origin-when-cross-origin` and a `Permissions-Policy`. Swagger UI has its own looser policy; API responses get `nosniff`. The token stays in `localStorage`; the CSP is the XSS backstop
- Web: screen lock from the header lock button, the user menu, the command palette or Alt+L (⌥L on a Mac). The app stays mounted under a blurred overlay showing the user's avatar, name and the time, so open pages keep their state; it stays locked across reloads and in the site's other browser tabs. The password is checked by the new `POST /api/auth/unlock` (signed in; answers 204), which is not a sign-in: the session keeps its token, nothing is written to the login log, the username's login failures and captcha are left alone, and under single sign-in other sessions stay signed in. Wrong passwords answer 400 and have their own limit (10 per user within the lockout window, then 429). Five wrong passwords, the server's limit or a disabled account sign out. Optional idle lock after 5–60 minutes without input in any of the site's browser tabs (Interface settings → General; off by default)
- Web: the ⌘K / Ctrl K palette lists recently visited pages before you type and offers actions: light/dark, language, layout mode, refresh this page, maximize content, interface settings, keyboard shortcuts, lock and sign out, each with its shortcut in this platform's keys. `?` opens a list of every shortcut (new: Alt+R refresh this page, Alt+M maximize or restore, Alt+T light/dark)
- Web: switching light/dark grows the new theme as a circle from the click (View Transitions API); browsers without it, and users who prefer reduced motion, switch at once
- Web: Interface settings add a tab limit (opening one more closes the oldest unpinned tab), keeping tabs in localStorage so new browser tabs and windows open with them (tabs and recent pages saved in a browser are emptied when another user signs in there), and a fixed 1200 px content width
- Web: "Import" in Interface settings applies pasted settings JSON (unknown or invalid entries are ignored); users who may edit parameters can "Save as site defaults", stored as the public parameter `ui.defaults`, which browsers that have not changed their own settings follow and Reset returns to
- Web: a notice with a Reload button when a new build has been deployed (the served `index.html` loads another entry script), checked every 5 minutes and when the browser tab comes back into view

### Changed

- Server: role codes are unique per tenant instead of across the whole installation, so two tenants can each have a `finance` role; a clash names only the caller's own tenant. Migration `m20261225_000001_role_code_per_tenant` replaces the unique on `sys_roles.code` with one on `(tenant_id, code)` on Postgres, MySQL and SQLite (where the table is rebuilt), keeping every role and id. Only the platform's own `admin` role bypasses permission checks, now checked by tenant as well as code
- Server: position codes are unique per tenant instead of across the whole installation. Migration `m20261226_000001_position_code_per_tenant` replaces the unique on `sys_positions.code` with one on `(tenant_id, code)` on Postgres, MySQL and SQLite (where the table is rebuilt), keeping every position and id
- Server: the auth and permission caches are dropped only by writes that change them, and only for what changed: a user's entry (`/users/{id}`, password changes, role switches), the holders of a role plus the permission index (`/roles/{id}…`), the permission index (`/apis`), a tenant's users (`/tenants/{id}`) or API tokens. Marking notifications read, uploading an avatar, editing menus or departments and other unrelated writes no longer empty every cache or broadcast an invalidation to other instances. Cache events over Redis now name what to drop; during a rolling upgrade an older instance ignores the new targeted events and catches up within the caches' one-minute lifetime
- utoipa 5 → 6, utoipa-axum 0.2 → 0.3 and utoipa-swagger-ui 9 → 10. The OpenAPI document keeps the same paths and schemas; empty response descriptions are no longer emitted
- Web: phones no longer show the page tab bar (the menu drawer and breadcrumb navigate there)
- Web: the main bundle went from 997 kB (322 kB gzip) to 257 kB (78 kB gzip), with no chunk over 500 kB: React, React Router, Base UI and TanStack Query load as separate chunks that stay cached across deployments of app changes, and the sign-in, setup, forgot-password, form and notification screens, the command palette, the lock screen and the shortcut list load when first needed
- Web: picking a theme preset no longer resets the watermark, color filters, tab limit and storage, or the idle lock

### Fixed

- Web: the ⌘K palette ranked its groups in a fixed order (cmdk sorts items within a group, not the groups), so the first match, which Enter runs, was always an action: typing "Users" in English and pressing Enter opened Keyboard shortcuts. While searching, groups now go in order of their best match
- Server: keyword searches (users, APIs, logs, dictionaries, files, forms, tenants, jobs, …) treated `%` and `_` as wildcards, so searching `%` listed everything and `a_b` matched `axb`. They now match literally, with `ESCAPE '!'` on all three databases; plugin removal's `/api/plugins/{name}/` route match is escaped the same way, and generated plugins search the same way
- Server: a request that hit a database unique constraint (two requests racing past the same existence check) answered 500; it is now a 409 on Postgres (23505), MySQL (1062 and kin) and SQLite (2067/1555), without the database's message, which can name another tenant's values
- Building the server pulled in zip 3.0.0 (through utoipa-swagger-ui 9), which has six RustSec advisories; it now uses zip 9. The unmaintained `paste` crate is gone too
- Importing a configuration bundle that carries System Settings (`system.config`) saved them without applying them until the next restart and without telling other instances. It also accepted values the settings page refuses. Import now validates them and applies them at once
- Creating or renaming a position with a code another tenant already uses answered 500. Position codes are now unique per tenant, like role codes: another tenant's codes are free, and a clash within the tenant answers 409
- README, CONTRIBUTING and the docs: the CI check commands left out `pnpm check:dist`, the permission pipeline left out the demo guard, the configuration table had no `ANTHROPIC_BASE_URL`, the benchmark example used `size=` instead of `page_size=`, and the directory guides left out `render.yaml`
- Web: a request still in flight with a token that had since been replaced signed the new session out when it came back 401

### Security

- "Forgot password?": `POST /api/auth/forgot` is also limited per client address (10 requests per 15 minutes, then 429), on top of one mail a minute per email address, so one client can no longer mail every account in turn. The client address is resolved through `TRUSTED_PROXIES`, as for login limits
- Parameters: `system.config` (System Settings) and `system.initialized` (the setup flag) can no longer be created, edited, renamed or deleted through `/api/params` (400). The list wrote them unchecked: settings outside their bounds applied at the next start, and `system.initialized = false` reopened the first-run wizard. They change only through System Settings, bundle import and setup, which validate and apply them
- Tenants: a platform user who may create tenants but isn't an admin can no longer hand the new tenant's admin role more than they hold. A template role with menus or APIs beyond the caller is refused (403), and the default package is cut down to the caller's own grants; platform admins are unaffected
- Captchas can no longer push security state out of memory: `GET /api/auth/captcha` is limited to 30 per minute per client address (429 past that), and in memory captchas live in a store of their own, so a flood only evicts other captchas, never login failure counts, lockouts or reset codes. With Redis, use `maxmemory-policy volatile-ttl` (the demo Compose file now does) or `noeviction`
- Client addresses: new `TRUSTED_PROXIES` (CIDR blocks or addresses, comma-separated; empty by default). `X-Forwarded-For` is believed only when the socket peer is listed, taking the rightmost hop that isn't; logs and login limits now use the same address. **Behind a reverse proxy, set it**: a private peer is no longer taken for a proxy by itself, so without it every visitor shares the proxy's address and its login limits. The demo Compose file sets it
- One password rule everywhere a password is set (setup, reset by code, changing your own, creating, resetting and importing users, a new tenant's admin): at least 8 characters, counted as characters rather than bytes (it was 6 bytes in most places)
- Setup: keeping the `demo` account now requires a new password for it (`demo_password`; a field in the wizard), so `demo` / `123456` no longer survives setup. The demo deployment reads it from the new `DEMO_USER_PASSWORD` in `deploy/demo/.env` (required)
- `CODEGEN_ROOT` set outside development (a release build, or no `RUSTECK_DEV=1`) logs a loud warning at startup and shows on the server monitor (`warnings` in `GET /api/system/server`)

## [0.1.4] — 2026-12-21

### Added

- Interface settings, grouped into Look / Layout / General tabs and still saved per browser (settings saved by 0.1.3 keep loading): four layout modes — sidebar (default), top menu (groups as dropdowns, menus that don't fit fold into "More"), mixed sidebar (a column of top-level menus beside the chosen group's pages) and top and side (top-level menus in the header, the group's pages in the sidebar); phones keep the full menu in the drawer in every mode
- Theme presets (default, classic, compact, soft, top bar), corner radius (0–16 px), a dark sidebar on a light page, and "Copy settings", which copies the current settings as JSON to paste into `web/src/stores/settings.ts` as a project's defaults
- Button-style tabs, a choice of page transition (slide, fade, zoom, none), a watermark (the user's name by default, or custom text; not a security control) and grayscale / color-weak modes. Radius and color filters apply before first paint, so pages don't jump
- Page tabs can be reordered by dragging (all tab styles and layout modes): the mouse needs 6 px of travel before a drag starts, so clicking still switches tabs and the close button and middle click still close them; touch starts a drag after a 200 ms hold, so swiping still scrolls the bar; with the keyboard, Space picks up the focused tab, the left and right arrow keys move it, Space drops it and Escape cancels (announced to screen readers in both languages). The bar scrolls by itself when a tab is dragged to its edge, and the new order is kept for the browser tab's session like the tabs themselves. Uses `@dnd-kit/core` + `@dnd-kit/sortable` (+16 kB gzip)
- Page tabs: right-click adds Close to the left, Pin / Unpin, Maximize content and Open in new window. Pinned tabs stay first, show an unpin button instead of close, are skipped by Close others / to the left / to the right / all and by middle click, are saved with the tabs for the browser tab's session, and dragging keeps each tab inside its group (pinned or not). Pins are the user's own in the browser; a menu-level default (`affix`) is not part of this
- Page tabs: the chevron at the end of the bar opens a searchable list of every open tab (icon, pinned mark, current one ticked) followed by the close actions
- Maximize content: a button on the tab bar and an item in the tab menu hide the sidebar and header so the page fills the window; Escape (or the button) restores it. Not saved across reloads
- Browser tab titles read `{page} - {site name}` (sign-in, setup and forgot-password pages too) instead of always `rusteck admin`; a page can name its own tab and browser tab with `useTabTitle('Edit Alice')` (`web/src/lib/tab-title.ts`)

### Changed

- README screenshots (`docs/screenshots/`, English and Chinese) reshot on the current UI, now repeatable with `cd web && pnpm screenshots` (Playwright on the installed Chrome; steps in `docs/release.zh-CN.md`); `role-permissions.png` now shows a role's permission dialog instead of the APIs page
- A page tab shows its title as a tooltip only when the label is cut off; it used to repeat the visible title on every hover

### Fixed

- README and getting-started (English and Chinese) still told new users to sign in as `admin` / `123456`, which the setup wizard (required since 0.1.1) replaces; they now walk through the wizard and say `demo` / `123456` exists only if kept there
- Web: collapsing the sidebar left each menu label squeezed into the icon column, wrapped one character per line (权限管理 stacked as 权/管), and the logo text clipped beside the mark. The collapsed sidebar now shows centred icons only, with the title in a tooltip; groups open their pages in a flyout on hover or click (nested groups as submenus) and stay highlighted while one of their pages is open; the logo shows only its mark. Labels stay on one line and fade while the width animates instead of reflowing. The mix-mode rail wraps English titles between words instead of mid-word and opens a flyout when collapsed. The collapsed state now really survives a reload (it was saved in a cookie that nothing read). On phones the sidebar is a full drawer that closes once a page is chosen. Menus with no known icon show their first letter instead of an empty circle, and the seeded Departments / Positions icons (`Network`, `Briefcase`) are now in the icon set
- Chinese screens showed the menus Departments and Positions and the buttons Export, Import, Destroy, Run, Upload, Rename, Resolve, Revoke, Import package and Download package in English; a web test now fails when a title seeded by the server (`server/src/**/*.rs`) has no Chinese translation
- Refresh on a page tab refetched every cached query, so kept-alive pages and the header reloaded too; it now refetches only the queries of the refreshed page, which keeps showing its data meanwhile
- Page tabs that overflow the bar: a vertical mouse wheel scrolls them sideways, the cut-off edges fade, and the current tab scrolls back into view when the window narrows; the chevron button was labelled "Close all" though it held several actions
- The search button showed `⌘K` on Windows and Linux too; it shows `Ctrl K` there
- After the session expired (or any sign-out by a 401), signing in again went to the home page; it now returns to the page the user was on (`/login?redirect=…`, followed only for paths on the same site)
- The accent colors in Interface settings were labelled with their internal keys (`blue`, `violet`) in both languages
- The `/setup?token=…` link in the server log percent-encodes the token, so a Render-generated (base64) `SETUP_TOKEN` containing `+` or `/` works from the link; `SETUP_TOKEN` is trimmed, so a pasted trailing space or newline no longer makes every token wrong
- Getting started (Render): the token must equal `SETUP_TOKEN` exactly, and a changed value needs **Save and deploy**

## [0.1.3] — 2026-12-20

### Added

- `deploy/demo/`: a public demo site for a small VPS — Compose with the pinned GHCR image, Postgres, optional Redis and Caddy (automatic HTTPS, domain from `.env`), memory limits for a 2 GB machine, `reset.sh` (unattended nightly wipe: drop and recreate the database, clear files, finish setup with `SETUP_TOKEN`, check the published accounts sign in), `update.sh <version>` and a systemd timer; guide in `docs/demo-site.zh-CN.md` / `docs/demo-site.md`, README has a "Live demo" placeholder
- `DEMO_ACCOUNTS=user:password,…`: the accounts a demo's login page shows (`GET /api/auth/options` → `demo_accounts`); the page used to hard-code `admin / 123456`, which stopped working once setup (required since 0.1.1) replaced that password

### Changed

- The root `docker-compose.yml` `--profile demo` no longer sets `DEMO_MODE`, so the local try-out keeps uploads and settings

### Security

- `DEMO_MODE` only changed the login page (0.1.0–0.1.2 refuse no writes), so on a public demo any visitor signed in as the published admin could change its password or disable it and lock everyone else out, switch on single sign-in or a one-failure lockout, upload files served from the demo's domain, or issue API tokens. With `DEMO_MODE` on, the server now refuses system settings, uploads (media, chunked, avatar), API tokens, test mail, AI generation, bundle import and codegen/plugin writes for everyone, and password/profile changes, edits, disabling and deletion of the `DEMO_ACCOUNTS` users (also through `/api/mcp`); everyday CRUD stays open and is wiped by the nightly reset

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

[Unreleased]: https://github.com/rusteck/rusteck-admin/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/rusteck/rusteck-admin/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/rusteck/rusteck-admin/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/rusteck/rusteck-admin/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/rusteck/rusteck-admin/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/rusteck/rusteck-admin/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/rusteck/rusteck-admin/releases/tag/v0.1.0
