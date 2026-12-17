#!/usr/bin/env bash
# Lightweight latency smoke for a running rusteck instance.
# Usage: ./scripts/bench.sh [BASE_URL]
# Needs: curl. Optional: hey (go install github.com/rakyll/hey@latest) or wrk.
set -euo pipefail

BASE="${1:-http://127.0.0.1:8080}"
N="${BENCH_N:-200}"
C="${BENCH_C:-20}"

echo "== rusteck bench against $BASE =="
echo

probe() {
  local path="$1"
  local code
  code=$(curl -sS -o /dev/null -w "%{http_code} %{time_total}" "$BASE$path" || true)
  echo "GET $path → $code s"
}

probe /api/healthz
probe /api/readyz
probe /api/metrics

echo
if command -v hey >/dev/null 2>&1; then
  echo "-- hey -n $N -c $C $BASE/api/healthz"
  hey -n "$N" -c "$C" "$BASE/api/healthz"
elif command -v wrk >/dev/null 2>&1; then
  echo "-- wrk -t2 -c$C -d10s $BASE/api/healthz"
  wrk -t2 -c"$C" -d10s "$BASE/api/healthz"
else
  echo "-- curl loop ($N requests, serial; install hey/wrk for load)"
  start=$(date +%s%N)
  ok=0
  for _ in $(seq 1 "$N"); do
    code=$(curl -sS -o /dev/null -w "%{http_code}" "$BASE/api/healthz" || echo 000)
    [[ "$code" == "200" ]] && ok=$((ok + 1))
  done
  end=$(date +%s%N)
  ms=$(( (end - start) / 1000000 ))
  echo "ok=$ok/$N total=${ms}ms avg=$(( ms / N ))ms"
fi

echo
echo "Tip: compare RSS with \`ps -o rss= -p \$(pgrep -n rusteck-server)\` (kB) after warm-up."
echo "Document numbers in docs/benchmark.md when you publish results."
