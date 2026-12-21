#!/usr/bin/env bash
# Wipe the public demo and start it fresh: stop the server, drop and recreate the database, clear
# stored files (and Redis), start the server, finish the first-run wizard with SETUP_TOKEN, check
# that the published accounts sign in, then make sure every service (Caddy too) is up.
#
# Unattended: everything comes from .env next to this script. Also the first-time install.
# Run by systemd/rusteck-demo-reset.timer (or cron) every night; exits non-zero on any failure.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENV_FILE="$DIR/.env"
log() { printf '[%s] %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*"; }
die() { log "ERROR: $*" >&2; exit 1; }

[ -f "$ENV_FILE" ] || die "$ENV_FILE is missing (cp .env.example .env)"

# Read one key from .env without sourcing it (last assignment wins, optional quotes stripped).
env_get() {
  local line
  line="$(grep -E "^[[:space:]]*$1=" "$ENV_FILE" | tail -n 1 || true)"
  line="${line#*=}"
  line="${line%$'\r'}"
  case "$line" in
    \"*\") line="${line:1:${#line}-2}" ;;
    \'*\') line="${line:1:${#line}-2}" ;;
  esac
  printf '%s' "$line"
}

SETUP_TOKEN="$(env_get SETUP_TOKEN)"
ADMIN_USER="$(env_get DEMO_ADMIN_USER)"; ADMIN_USER="${ADMIN_USER:-admin}"
ADMIN_PASSWORD="$(env_get DEMO_ADMIN_PASSWORD)"
DEMO_PASSWORD="$(env_get DEMO_USER_PASSWORD)"
SITE_NAME="$(env_get DEMO_SITE_NAME)"; SITE_NAME="${SITE_NAME:-rusteck demo}"

[ -n "$SETUP_TOKEN" ] || die "SETUP_TOKEN is empty in .env"
[ ${#ADMIN_PASSWORD} -ge 8 ] || die "DEMO_ADMIN_PASSWORD must be at least 8 characters"
[ "$ADMIN_PASSWORD" != "$ADMIN_USER" ] || die "DEMO_ADMIN_PASSWORD must differ from DEMO_ADMIN_USER"
[ ${#DEMO_PASSWORD} -ge 8 ] || die "DEMO_USER_PASSWORD must be at least 8 characters"
[ "$DEMO_PASSWORD" != "demo" ] && [ "$DEMO_PASSWORD" != "$ADMIN_PASSWORD" ] \
  || die "DEMO_USER_PASSWORD must differ from demo and from DEMO_ADMIN_PASSWORD"
# Written into DEMO_ACCOUNTS (comma-separated, Compose-interpolated) and into JSON below.
case "$ADMIN_PASSWORD$ADMIN_USER$DEMO_PASSWORD" in
  *[,\$\"\\\'\`[:space:]]*) die "DEMO_ADMIN_USER / DEMO_ADMIN_PASSWORD / DEMO_USER_PASSWORD may not contain , \$ quotes backslashes or spaces" ;;
esac
[[ "$ADMIN_USER" =~ ^[A-Za-z0-9_.-]{3,}$ ]] || die "DEMO_ADMIN_USER: at least 3 letters, digits, _ . or -"

json_str() { local s="${1//\\/\\\\}"; s="${s//\"/\\\"}"; printf '"%s"' "$s"; }

compose() { docker compose --project-directory "$DIR" -f "$DIR/docker-compose.yml" --env-file "$ENV_FILE" "$@"; }

# In-container HTTP call to the server (it isn't published on the host; Caddy fronts it).
api() { compose exec -T admin curl -fsS --max-time 30 -H 'Content-Type: application/json' "$@"; }

log "pulling images (pinned versions; a local-only image is kept)"
compose pull --quiet --ignore-pull-failures

log "stopping the server"
compose rm --stop --force admin >/dev/null 2>&1 || true

log "recreating the database"
compose up -d --wait postgres
compose exec -T postgres psql -v ON_ERROR_STOP=1 -q -U rusteck -d postgres \
  -c 'DROP DATABASE IF EXISTS rusteck WITH (FORCE);' \
  -c 'CREATE DATABASE rusteck OWNER rusteck;'

log "clearing stored files (uploads, exports)"
compose run --rm --no-deps -T --entrypoint sh admin -c 'find /data -mindepth 1 -delete'

if grep -qx redis <<<"$(compose ps --status running --services)"; then
  log "flushing Redis"
  compose exec -T redis redis-cli FLUSHALL >/dev/null
fi

log "starting the server"
compose up -d --wait admin || { compose logs --tail 50 admin >&2; die "the server did not become healthy"; }

# Images from before the demo guard ignore DEMO_ACCOUNTS and refuse nothing: never publish those.
options="$(api http://127.0.0.1:8080/api/auth/options)" || die "GET /api/auth/options failed"
case "$options" in
  *'"demo":true'*'"demo_accounts":[{'*) ;;
  *) compose stop admin >/dev/null 2>&1 || true
     die "this image has no DEMO_MODE guard (no demo_accounts in /api/auth/options): use a newer RUSTECK_VERSION" ;;
esac

log "finishing first-run setup as $ADMIN_USER"
body="{\"token\":$(json_str "$SETUP_TOKEN"),\"site_name\":$(json_str "$SITE_NAME"),\"username\":$(json_str "$ADMIN_USER"),\"nickname\":\"Demo Admin\",\"password\":$(json_str "$ADMIN_PASSWORD"),\"email\":null,\"keep_demo\":true,\"demo_password\":$(json_str "$DEMO_PASSWORD")}"
api -X POST --data-binary @- http://127.0.0.1:8080/api/setup <<<"$body" >/dev/null \
  || die "POST /api/setup failed (wrong SETUP_TOKEN, or the password was rejected: see compose logs admin)"

log "checking the published accounts"
for account in "$ADMIN_USER:$ADMIN_PASSWORD" "demo:$DEMO_PASSWORD"; do
  user="${account%%:*}"; pass="${account#*:}"
  answer="$(api -X POST --data-binary @- http://127.0.0.1:8080/api/auth/login \
    <<<"{\"username\":$(json_str "$user"),\"password\":$(json_str "$pass")}")" || die "login as $user failed"
  case "$answer" in *'"token"'*) ;; *) die "login as $user returned no token: $answer" ;; esac
done

log "starting every service"
compose up -d --remove-orphans
log "demo reset done"
