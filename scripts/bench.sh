#!/usr/bin/env bash
# Lightweight latency smoke for a running rusteck instance.
# Usage: ./scripts/bench.sh [BASE_URL]
# Needs: curl. Optional: hey (go install github.com/rakyll/hey@latest) or wrk;
# jq when signing in with BENCH_USER / BENCH_PASSWORD.
#
# Public probes (/api/healthz, /api/readyz) always run. Endpoints that need auth
# (BENCH_AUTH_PATHS, default /api/metrics) run only with a token:
#   BENCH_TOKEN                  an API token (rtk_…) or a JWT — preferred
#   BENCH_USER + BENCH_PASSWORD  sign in once via POST /api/auth/login to get a JWT
# Without either, the auth endpoints are skipped. The token is never printed.
set -euo pipefail
set -f # paths may carry `?` query strings: no globbing

BASE="${1:-http://127.0.0.1:8080}"
BASE="${BASE%/}"
N="${BENCH_N:-200}"
C="${BENCH_C:-20}"
PUBLIC_PATHS="${BENCH_PUBLIC_PATHS-/api/healthz /api/readyz}"
AUTH_PATHS="${BENCH_AUTH_PATHS-/api/metrics}"

die() {
  echo "error: $*" >&2
  exit 1
}

command -v curl >/dev/null 2>&1 || die "curl is required"

# The Authorization header lives in a private temp file (curl -H @file) so the token
# stays out of argv and out of this script's output.
HDR_FILE=""
cleanup() { if [[ -n "$HDR_FILE" ]]; then rm -f "$HDR_FILE"; fi; }
trap cleanup EXIT

# Signs in exactly once. No retries: every failed attempt counts towards
# MAX_LOGIN_FAILURES / MAX_IP_LOGIN_FAILURES and the captcha threshold.
login() {
  command -v jq >/dev/null 2>&1 || die "jq is required to sign in with BENCH_USER/BENCH_PASSWORD (or set BENCH_TOKEN)"
  local out code body msg token
  # Password goes through stdin, never argv.
  out=$(jq -n --arg u "$BENCH_USER" --arg p "$BENCH_PASSWORD" '{username: $u, password: $p}' |
    curl -sS -X POST -H 'Content-Type: application/json' --data-binary @- \
      -w $'\n%{http_code}' "$BASE/api/auth/login") || die "login request to $BASE/api/auth/login failed"
  code="${out##*$'\n'}"
  body="${out%$'\n'*}"
  if [[ "$code" != "200" ]]; then
    msg=$(jq -r '.msg // empty' <<<"$body" 2>/dev/null || true)
    case "$code" in
      400) die "login refused (400): ${msg:-invalid username or password}. Not retrying: failures count towards the lockout." ;;
      403) die "login refused (403): ${msg:-forbidden}. Finish first-run setup (/setup) or check the account is enabled." ;;
      428) die "login needs a captcha (428): ${msg:-captcha required}. The script can't solve it; create an API token in the UI and pass BENCH_TOKEN instead." ;;
      429) die "login locked out (429): ${msg:-too many failed logins}. Wait for the lockout to expire, or use BENCH_TOKEN." ;;
      *) die "login failed with HTTP $code${msg:+: $msg}" ;;
    esac
  fi
  token=$(jq -r '.data.token // empty' <<<"$body" 2>/dev/null || true)
  [[ -n "$token" ]] || die "login answered 200 but carried no token"
  printf '%s' "$token"
}

TOKEN="${BENCH_TOKEN:-}"
if [[ -z "$TOKEN" && -n "${BENCH_USER:-}" ]]; then
  [[ -n "${BENCH_PASSWORD:-}" ]] || die "BENCH_USER is set but BENCH_PASSWORD is empty"
  echo "Signing in as $BENCH_USER (once) …"
  TOKEN=$(login)
fi

RUN_PATHS=()
for p in $PUBLIC_PATHS; do RUN_PATHS+=("$p"); done
if [[ -n "$TOKEN" ]]; then
  HDR_FILE=$(mktemp "${TMPDIR:-/tmp}/rusteck-bench.XXXXXX")
  chmod 600 "$HDR_FILE"
  printf 'Authorization: Bearer %s\n' "$TOKEN" >"$HDR_FILE"
fi

echo "== rusteck bench against $BASE =="
echo

# GET with the auth header (when there is one); prints "<status> <seconds>".
get() {
  local path="$1"
  if [[ -n "$HDR_FILE" ]]; then
    curl -sS -o /dev/null -w "%{http_code} %{time_total}" -H "@$HDR_FILE" "$BASE$path" || echo "000 0"
  else
    curl -sS -o /dev/null -w "%{http_code} %{time_total}" "$BASE$path" || echo "000 0"
  fi
}

# Preflight: every path we load must answer 200 first, or we'd be timing error pages.
preflight() {
  local path="$1" kind="$2" res code
  res=$(get "$path")
  code="${res%% *}"
  echo "GET $path → $res s"
  if [[ "$code" != "200" ]]; then
    case "$kind:$code" in
      auth:401) die "$path answered 401: the token is invalid or expired" ;;
      auth:403) die "$path answered 403: the token's user lacks this API's permission (or setup is pending)" ;;
      *) die "$path answered $code, expected 200; not benchmarking an error path" ;;
    esac
  fi
}

for p in $PUBLIC_PATHS; do preflight "$p" public; done
if [[ -n "$TOKEN" ]]; then
  for p in $AUTH_PATHS; do
    preflight "$p" auth
    RUN_PATHS+=("$p")
  done
else
  for p in $AUTH_PATHS; do
    echo "skip $p — needs auth; set BENCH_TOKEN, or BENCH_USER and BENCH_PASSWORD"
  done
fi

load() {
  local path="$1" url="$BASE$1"
  echo
  if command -v hey >/dev/null 2>&1; then
    echo "-- hey -n $N -c $C${HDR_FILE:+ -H 'Authorization: Bearer ***'} $url"
    if [[ -n "$HDR_FILE" ]]; then
      hey -n "$N" -c "$C" -H "Authorization: Bearer $TOKEN" "$url"
    else
      hey -n "$N" -c "$C" "$url"
    fi
  elif command -v wrk >/dev/null 2>&1; then
    echo "-- wrk -t2 -c$C -d10s${HDR_FILE:+ -H 'Authorization: Bearer ***'} $url"
    if [[ -n "$HDR_FILE" ]]; then
      wrk -t2 -c"$C" -d10s -H "Authorization: Bearer $TOKEN" "$url"
    else
      wrk -t2 -c"$C" -d10s "$url"
    fi
  else
    echo "-- curl loop $path ($N requests, serial; install hey/wrk for load)"
    local i
    for ((i = 0; i < N; i++)); do get "$path"; echo; done |
      awk -v n="$N" '$1 == 200 { ok++ } { t += $2 }
        END { printf "ok=%d/%d total=%.0fms avg=%.2fms\n", ok, n, t * 1000, (n ? t * 1000 / n : 0) }'
  fi
}

for p in ${RUN_PATHS[@]+"${RUN_PATHS[@]}"}; do load "$p"; done

echo
echo "Tip: compare RSS with \`ps -o rss= -p \$(pgrep -n rusteck-server)\` (kB) after warm-up."
echo "Document numbers in docs/benchmark.md when you publish results."
