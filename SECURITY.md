# Security Policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.2.0   | Yes       |
| 0.1.4   | No — upgrade to 0.2.0 |
| 0.1.3   | No — upgrade to 0.2.0 |
| 0.1.2   | No — upgrade to 0.2.0 |
| 0.1.1   | No — upgrade to 0.2.0 |
| 0.1.0   | No — upgrade to 0.2.0 |

## Known issues fixed in 0.2.0

**All 0.1.x deployments should upgrade to 0.2.0**, and read its [upgrade notes](CHANGELOG.md#020--2026-12-21) first: behind a reverse proxy `TRUSTED_PROXIES` must now be set. 0.1.4 and earlier are affected by the following:

- **Forged client addresses behind a private network** — any private socket peer was taken for a proxy, so `X-Forwarded-For` from such a peer chose the address that logs and the per-address login and captcha limits used. 0.2.0 believes the header only from peers listed in `TRUSTED_PROXIES` (empty by default)
- **Tenant creation beyond the creator's grants** — a platform user who may create tenants but is not an admin could give the new tenant's admin role menus and APIs they did not hold themselves. 0.2.0 refuses such templates and cuts the default package down to the creator's grants
- **Captcha floods evicting security state** — unlimited `GET /api/auth/captcha` could push login failure counts, lockouts and reset codes out of the in-memory store. 0.2.0 limits captchas per address and keeps them in a store of their own
- **The setup flag and settings through the parameter list** — a user allowed to edit parameters could write `system.config` unchecked or set `system.initialized` to `false`, reopening the first-run wizard. 0.2.0 refuses both keys on `/api/params`
- **Weak passwords and the public demo password** — passwords of 6 bytes were accepted, and `demo` / `123456` survived setup when the demo account was kept. 0.2.0 requires 8 characters everywhere and a new password for a kept `demo` account
- **Reset mail to every account** — `/api/auth/forgot` was limited only per email address, so one client could have every account mailed a code each minute. 0.2.0 also limits it per client address

## Known issues fixed in 0.1.3

**Anyone running a public demo (`DEMO_MODE=true`) on 0.1.2 or earlier should upgrade to 0.2.0 (0.1.3 or later has the fix).** Deployments without `DEMO_MODE` are not affected (see the [0.1.3 changelog](CHANGELOG.md#013--2026-12-20)):

- **`DEMO_MODE` gave no protection** — in 0.1.0–0.1.2 `DEMO_MODE` only changed the login page and the server refused no writes, so any visitor signed in with the published accounts could change or reset the shared admin's password, disable or delete it and lock everyone else out, switch on single sign-in or a one-failure lockout, upload files served from the demo's domain, issue API tokens, send test mail or run AI generation. 0.1.3 refuses those writes while `DEMO_MODE` is on, and refuses password/profile changes, edits, disabling and deletion of the `DEMO_ACCOUNTS` users (also through `/api/mcp`). `deploy/demo/reset.sh` refuses to publish an image without the guard. After upgrading, reset the demo (or at least check the admin password, users, API tokens, system settings and uploaded files)

## Known issues fixed in 0.1.2

**0.1.1 deployments that use Redis should upgrade (to 0.2.0, which includes this fix).** 0.1.1 is affected by the following availability issue (see the [0.1.2 changelog](CHANGELOG.md#012--2026-12-20)):

- **Concurrent logins could answer 500** — Argon2 password checks ran on the async worker threads, so a burst of logins (failed ones and unknown usernames included) stalled the runtime and in-flight Redis calls timed out, failing unrelated requests with 500. Exposure is a denial of service, not an auth bypass: no data is exposed and no check is skipped. 0.1.2 runs hashing on the blocking pool, at most one per CPU at a time. Without Redis the stall still slows other requests under a login burst, so upgrading is recommended for every 0.1.1 deployment

## Known issues fixed in 0.1.1

**All 0.1.0 deployments should upgrade (to 0.2.0, which includes these fixes).** 0.1.0 is affected by the following (see the [0.1.1 changelog](CHANGELOG.md#011--2026-12-20)):

- **Login before setup** — while the first-run wizard was still pending, the seeded `admin` / `demo` accounts could log in, reset passwords and call the API with the default passwords, bypassing `SETUP_TOKEN`. API tokens issued before setup also stayed valid afterwards. 0.1.1 refuses login and API auth until setup completes, and completing setup revokes all API tokens and existing sessions
- **Weak `JWT_SECRET` accepted** — known placeholders (`change-me`, the demo Compose secret) and short secrets were accepted, letting anyone who knew them forge tokens. 0.1.1 refuses them at startup
- **`GET /api/metrics` was public** — anyone could read server metrics without authentication. 0.1.1 requires a token with that API permission
- **Privilege escalation by platform non-admins** — a platform user who could manage users, roles or permissions could grant menus/APIs or assign roles (including the platform `admin` role) beyond what they held, and could edit, reset the password of, disable or delete admin accounts. 0.1.1 limits non-admins to the permissions their own roles hold
- **Login lockout bypass and user enumeration** — concurrent login attempts could get past `MAX_LOGIN_FAILURES` and the captcha because failures were not counted atomically, there was no per-address limit, and response time revealed whether a username existed. 0.1.1 counts failures atomically, adds `MAX_IP_LOGIN_FAILURES`, and makes unknown usernames take the same time

After upgrading, rotate `JWT_SECRET` if it was a placeholder, and review users, roles and API tokens for changes you did not make.

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security problems.

Email or message a maintainer of the [rusteck](https://github.com/rusteck) organization with:

- affected version / commit
- impact (auth bypass, data leak, RCE, …)
- steps to reproduce (minimal)

We aim to acknowledge within a few days and coordinate a fix before disclosure.

## Hardening checklist (operators)

- Set a long random `JWT_SECRET` (`openssl rand -hex 32`). Known placeholders (`change-me`, …) are **refused at startup**
- Finish the first-run wizard before exposing the port: login and API auth stay closed while setup is pending
- Use PostgreSQL (or MySQL) in production, not the demo SQLite volume alone if you need durability/HA
- Leave `CODEGEN_ROOT` unset outside developer machines (a deployed server with it set warns at startup and on the server monitor)
- Behind a reverse proxy, set `TRUSTED_PROXIES` to its address(es): otherwise `X-Forwarded-For` is ignored and every visitor shares the proxy's address for logs and login / captcha limits. Never list addresses clients can reach you from directly
- With `REDIS_URL`, use a `maxmemory-policy` of `volatile-ttl` or `noeviction` (not `allkeys-*`): login failures, lockouts and reset codes live there next to captchas
- A public demo needs `DEMO_MODE=true` and `DEMO_ACCOUNTS` on 0.1.3 or later; use `deploy/demo/` (see `docs/demo-site.md`)
- Put the app behind TLS; keep `/swagger-ui` off public edges if unused
- Keep the security headers the server sends on pages (CSP, `X-Frame-Options`, `nosniff`, `Referrer-Policy`, `Permissions-Policy`; see `server/src/web.rs`) when a proxy sits in front. The sign-in token is in `localStorage`, so the CSP is what keeps an XSS from reading it
- `/api/metrics` requires a bearer token with API permission (same roles as server monitor); scrape with an API token or stay on a private network
- Rotate SMTP and object-storage credentials; enable captcha / lockout defaults
