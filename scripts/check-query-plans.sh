#!/bin/bash
# Gate: warehouse queries must use indexes, never full table scans.
# Runs against a throwaway LOCAL D1 (no network, no production data).
set -euo pipefail
cd "$(dirname "$0")/../worker"

WRANGLER=(bunx wrangler@3)
persist=$(mktemp -d)
trap 'rm -rf "$persist"' EXIT

"${WRANGLER[@]}" d1 execute estate-metrics --local --persist-to "$persist" \
  --file ../migrations/0001_init.sql >/dev/null 2>&1

fails=0
check() {
  local name="$1" sql="$2" out
  out=$("${WRANGLER[@]}" d1 execute estate-metrics --local --persist-to "$persist" \
    --command "EXPLAIN QUERY PLAN $sql" 2>&1)
  if echo "$out" | grep -qE 'SCAN (metrics|snapshots|repos)'; then
    echo "FAIL $name: full table scan"
    echo "$out" | grep -E 'SCAN|SEARCH' | head -4
    fails=1
  else
    echo "ok $name"
  fi
}

check latest-by-repo \
  "SELECT metric FROM latest_metric WHERE repo = 'fetch-kit'"
check history-by-metric \
  "SELECT m.value_num FROM metrics m JOIN snapshots s ON s.id = m.snapshot_id WHERE s.repo_id = 1 AND m.name = 'ci.pass_rate.30d' ORDER BY s.collected_at"
check latest-snapshot-per-repo \
  "SELECT s2.id FROM snapshots s2 WHERE s2.repo_id = 1 ORDER BY s2.collected_at DESC, s2.id DESC LIMIT 1"

exit $fails
