# Security Policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.1.x   | Yes       |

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
- Put the app behind TLS; restrict who can reach `/swagger-ui` and `/api/metrics` if needed
- Rotate SMTP and object-storage credentials; enable captcha / lockout defaults
