# Public demo site (VPS + Docker)

English | [简体中文](demo-site.zh-CN.md)

A public demo on a small Linux VPS: visitors sign in with published accounts and click around; the data is
**wiped and rebuilt every night**. Everything lives in [`deploy/demo/`](../deploy/demo/):

| File | Purpose |
|------|---------|
| `docker-compose.yml` | Postgres + rusteck (pinned GHCR image) + Caddy (automatic HTTPS) + optional Redis, memory limits for 2 GB |
| `.env.example` | Copy to `.env`: domain, image version, secrets, the published demo password |
| `Caddyfile` | Reverse proxy, certificates, security headers, a "resetting" page while the server restarts |
| `reset.sh` | Nightly reset and first install: stop → drop/recreate DB → clear files → start → finish setup → check the accounts sign in → start everything |
| `update.sh` | Switch to another pinned version, then reset |
| `systemd/` | Timer running `reset.sh` at 04:00 Asia/Shanghai |

The Chinese guide is the complete one (risk list, step-by-step server hardening, troubleshooting); this page is the
short version.

> **Image version**: 0.1.3 or later. The demo relies on the server's `DEMO_MODE` write guard and `DEMO_ACCOUNTS` (see CHANGELOG).
> Older images refuse nothing; `reset.sh` detects that and stops.

## What `DEMO_MODE` does

- The login page lists `DEMO_ACCOUNTS` (`user:password,…`; Compose builds it from `DEMO_ADMIN_USER` /
  `DEMO_ADMIN_PASSWORD` plus `demo:DEMO_USER_PASSWORD`).
- Refused for everyone (403 "disabled on the public demo"), also when called through `/api/mcp`: system settings,
  uploads (media, chunked, avatar), API tokens, test mail, AI generation, bundle import, codegen writes and plugin
  import.
- The `DEMO_ACCOUNTS` users can't change their own password or profile, and nobody can reset their password, edit,
  disable or delete them. Accounts visitors create stay fully editable.
- Everyday CRUD (departments, roles, menus, dicts, params, forms, tenants, notifications, …) stays open; the nightly
  reset cleans up. `MAX_LOGIN_FAILURES=0` keeps anyone from locking the published user names (failures are still
  limited per IP, with a captcha). Don't set `CODEGEN_ROOT`, `SMTP_*`, `ANTHROPIC_API_KEY` / `OPENAI_API_KEY` or
  `STORAGE=s3`.
- Super Admins can read login/operation logs, which include other visitors' IP addresses; they are wiped nightly too.

## Steps (fresh Ubuntu 24.04, 2 vCPU / 2 GB)

1. **DNS**: an A (and AAAA) record for `demo.example.com` → the VPS.
2. **Base system**: SSH keys only, `apt upgrade`, `unattended-upgrades`, 2 GB swap.
3. **Firewall**: `ufw default deny incoming; ufw allow 22/tcp; ufw allow 80/tcp; ufw allow 443/tcp; ufw allow 443/udp; ufw enable`.
   Only Caddy publishes ports; never add `ports:` to the other services (Docker bypasses ufw).
4. **Docker**: `curl -fsSL https://get.docker.com | sudo sh`.
5. **Files**:
   ```bash
   sudo mkdir -p /opt/rusteck-demo && sudo chown "$USER" /opt/rusteck-demo
   git clone --depth 1 https://github.com/rusteck/rusteck-admin.git /tmp/rusteck-admin
   cp -r /tmp/rusteck-admin/deploy/demo/. /opt/rusteck-demo/ && cd /opt/rusteck-demo
   cp .env.example .env && chmod 600 .env
   for k in POSTGRES_PASSWORD JWT_SECRET SETUP_TOKEN; do sed -i "s/^$k=.*/$k=$(openssl rand -hex 32)/" .env; done
   ```
   Then set `DEMO_DOMAIN`, `CADDY_TLS` (your email), `RUSTECK_VERSION` (at least `0.1.3`, never `latest`) and
   `DEMO_ADMIN_PASSWORD` and `DEMO_USER_PASSWORD` (both public; ≥ 8 characters, not `123456`, no `,` `$` quotes
   backslashes or spaces). Compose sets `TRUSTED_PROXIES` to the private ranges Caddy talks from, so logs and login
   limits see visitors' addresses.
6. **First start**: `./reset.sh`. Since 0.1.1 every API answers 403 until setup is done; the script finishes setup
   inside the container with `SETUP_TOKEN` (renaming `admin` to `DEMO_ADMIN_USER` with `DEMO_ADMIN_PASSWORD`, keeping
   `demo` with `DEMO_USER_PASSWORD`), signs in with both accounts, and only then starts Caddy.
7. **Nightly reset**:
   ```bash
   sudo cp systemd/rusteck-demo-reset.* /etc/systemd/system/
   sudo systemctl daemon-reload && sudo systemctl enable --now rusteck-demo-reset.timer
   journalctl -u rusteck-demo-reset -n 50
   ```
   Or cron: `0 4 * * * /opt/rusteck-demo/reset.sh >> /opt/rusteck-demo/reset.log 2>&1`.
8. **Upgrade**: `./update.sh 0.1.4` (pulls the tag first, edits `.env`, resets). Roll back the same way.
9. **Logs**: `docker compose logs -f admin`, `docker compose logs -f caddy` (JSON access log), `docker stats`,
   `journalctl -u rusteck-demo-reset`.
10. **Backups**: none needed — the data is thrown away every day. Keep a copy of `.env` in a password manager.
