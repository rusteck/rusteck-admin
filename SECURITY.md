# Security Policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.1.2   | Yes       |
| 0.1.1   | No — upgrade to 0.1.2 |
| 0.1.0   | No — upgrade to 0.1.2 |

## Known issues fixed in 0.1.2

**0.1.1 deployments that use Redis should upgrade to 0.1.2.** 0.1.1 is affected by the following availability issue (see the [0.1.2 changelog](CHANGELOG.md#012--2026-12-20)):

- **Concurrent logins could answer 500** — Argon2 password checks ran on the async worker threads, so a burst of logins (failed ones and unknown usernames included) stalled the runtime and in-flight Redis calls timed out, failing unrelated requests with 500. Exposure is a denial of service, not an auth bypass: no data is exposed and no check is skipped. 0.1.2 runs hashing on the blocking pool, at most one per CPU at a time. Without Redis the stall still slows other requests under a login burst, so upgrading is recommended for every 0.1.1 deployment

## Known issues fixed in 0.1.1

**All 0.1.0 deployments should upgrade (to 0.1.2, which includes these fixes).** 0.1.0 is affected by the following (see the [0.1.1 changelog](CHANGELOG.md#011--2026-12-20)):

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
- Leave `CODEGEN_ROOT` unset outside developer machines
- Put the app behind TLS; keep `/swagger-ui` off public edges if unused
- `/api/metrics` requires a bearer token with API permission (same roles as server monitor); scrape with an API token or stay on a private network
- Rotate SMTP and object-storage credentials; enable captcha / lockout defaults
