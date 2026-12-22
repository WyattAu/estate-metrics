#!/bin/bash
# Collect the pilot repos' metric families and ship them to the D1
# warehouse. Idempotent: snapshots are keyed (repo, commit), so re-runs
# on an unchanged commit insert nothing.
#
# Run by the daily `estate-metrics-ingest` automation; can be run by hand.
set -euo pipefail

ESTATE=~/dev/src/github.com/WyattAu
KEYDIR=~/.config/opencode/keys
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/fast/cargo-target-estate-metrics}"
BIN="$CARGO_TARGET_DIR/release/estate-metrics"
PILOTS=(fetch-kit civil-date tape-kit)

cd "$(dirname "$0")/.."   # estate-metrics repo root

if [ ! -x "$BIN" ]; then
  cargo build --release -p metrics-cli
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
: > "$tmp/ingest.sql"

for repo in "${PILOTS[@]}"; do
  if [ ! -d "$ESTATE/$repo" ]; then
    echo "skip (absent): $repo" >&2
    continue
  fi
  "$BIN" collect all \
    --repo "$ESTATE/$repo" --slug "WyattAu/$repo" \
    -o "$tmp/$repo.snapshot.json" || echo "collect failed: $repo" >&2
  [ -f "$tmp/$repo.snapshot.json" ] && "$BIN" ship --snapshot "$tmp/$repo.snapshot.json" >> "$tmp/ingest.sql"
done

if [ ! -s "$tmp/ingest.sql" ]; then
  echo "nothing to ship" >&2
  exit 0
fi

export CLOUDFLARE_API_TOKEN=$(cat "$KEYDIR/cloudflare-wyattau-com")
export CLOUDFLARE_ACCOUNT_ID=26966ba2f4b3a12cb750cd615c8d0bcf
bunx wrangler@3 d1 execute estate-metrics --remote --file "$tmp/ingest.sql" 2>&1 \
  | grep -E '"Total queries executed"|"success"' || true
echo "shipped $(grep -c 'insert or ignore' "$tmp/ingest.sql") statement(s)"
