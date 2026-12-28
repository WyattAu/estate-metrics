#!/bin/bash
# Collect the pilot repos' metric families and ship them to the D1
# warehouse. Idempotent: snapshots are keyed (repo, commit), so re-runs
# on an unchanged commit insert nothing.
#
# Run by the daily `estate-metrics-ingest` automation; can be run by hand.
set -euo pipefail

# FoundationDB client for aether-core's test gate (user-local lib from
# the CI .deb; gcc expands LIBRARY_PATH into linker -L paths).
export LIBRARY_PATH="${HOME}/.local/lib${LIBRARY_PATH:+:${LIBRARY_PATH}}"

ESTATE=~/dev/src/github.com/WyattAu
KEYDIR=~/.config/opencode/keys
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/fast/cargo-target-estate-metrics}"
BIN="$CARGO_TARGET_DIR/release/estate-metrics"
PILOTS=(
  fetch-kit civil-date tape-kit
  uring-kit atomic-write-kit conformance-kit sql-kit
  alloc-kit argus auditlog bench-hub
  aperture-vault analytics-kit algo-kit
  a11y-kit accessctl actor-kit aether-core
  ai-memory alertkit alloc-suite api-types
  app-error archive-kit audiobook-core authbox
  barbican bar-store-kit bench-kit billing-kit
  blobkit breaker cachekit chaos-kit
)

# Competitor sets: crate:github-slug pairs per pilot repo (the
# ecosystem comparison table is rendered from this measured data).
declare -A COMPETITORS=(
  ["fetch-kit"]="reqwest:seanmonstar/reqwest,ureq:algesten/ureq,hyper:hyperium/hyper,isahc:sagebind/isahc"
  ["civil-date"]="time:time-rs/time,chrono:chronotope/chrono"
  ["tape-kit"]="serde_json:serde-rs/json"
)

cd "$(dirname "$0")/.."   # estate-metrics repo root

# Rebuild when any workspace source is newer than the binary.
newest_src=$(find crates xtask Cargo.toml -name '*.rs' -newer "$BIN" -o \
  -name 'Cargo.toml' -newer "$BIN" 2>/dev/null | head -1)
if [ ! -x "$BIN" ] || [ -n "$newest_src" ]; then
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
  comp_args=()
  if [ -n "${COMPETITORS[$repo]:-}" ]; then
    comp_args=(--competitors "${COMPETITORS[$repo]}")
  fi
  "$BIN" collect all \
    --repo "$ESTATE/$repo" --slug "WyattAu/$repo" \
    "${comp_args[@]}" \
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
shipped=$(grep -c 'insert or ignore' "$tmp/ingest.sql")
echo "shipped $shipped statement(s)"

# Pipeline self-monitoring: record the ingest result in D1.
log_sql="insert into ingest_log (ran_at, repos_collected, statements, success) values (datetime('now'), ${#PILOTS[@]}, $shipped, 1);"
bunx wrangler@3 d1 execute estate-metrics --remote --command "$log_sql" 2>&1 | grep -E '"success"' | head -1

# Retention: raw snapshots older than 90 days are dropped (aggregates
# keep their rows via latest_metric views on recent snapshots only).
"${RETENTION_SQL:-true}" || true
retention_sql="delete from metrics where snapshot_id in (select id from snapshots where collected_at < date('now', '-90 days'));
delete from snapshots where collected_at < date('now', '-90 days');"
echo "$retention_sql" > "$tmp/retention.sql"
bunx wrangler@3 d1 execute estate-metrics --remote --file "$tmp/retention.sql" 2>&1 \
  | grep -E '"Total queries executed"' | sed 's/^/retention: /' || true

# Refresh the managed README block in each pilot repo with the snapshot
# just collected. Pushes only with a repo lease (the fleet gate), and
# only when the rendered block actually changed.
for repo in "${PILOTS[@]}"; do
  dir="$ESTATE/$repo"
  snap="$tmp/$repo.snapshot.json"
  [ -d "$dir" ] && [ -f "$snap" ] || continue

  # Only touch checkouts sitting on the repo's default branch. Feature and
  # study branches stay untouched: rendering into them pollutes working
  # trees and commits blocks onto the wrong line of history (seen on
  # analytics-kit's study branch and sql-kit's q1-plan).
  default_branch="$(git -C "$dir" remote show origin 2>/dev/null | sed -n 's/.*HEAD branch: //p')"
  current_branch="$(git -C "$dir" branch --show-current)"
  if [ -z "$default_branch" ] || [ "$current_branch" != "$default_branch" ]; then
    echo "readme $repo: skipped (on '$current_branch', default '$default_branch')" >&2
    continue
  fi

  mkdir -p "$dir/.estate/metrics"
  cp "$snap" "$dir/.estate/metrics/snapshot.json"
  "$BIN" render readme "$dir/README.md" --snapshot "$dir/.estate/metrics/snapshot.json" >/dev/null 2>&1
  if git -C "$dir" diff --quiet -- README.md .estate; then
    echo "readme $repo: unchanged"
    continue
  fi
  if ! repo-lease acquire "$repo" 15 >/dev/null 2>&1; then
    echo "readme $repo: changed but lease busy, leaving for the operator" >&2
    continue
  fi
  git -C "$dir" add README.md .estate
  git -C "$dir" commit -q -m "docs: estate-metrics block refresh (automated)"
  git -C "$dir" pull --rebase --autostash -q origin "$default_branch" 2>/dev/null || true
  if git -C "$dir" push origin "$default_branch" 2>&1 | grep -E 'error|rejected|failed' >&2; then
    echo "readme $repo: push failed, commit kept locally" >&2
  else
    echo "readme $repo: refreshed and pushed"
  fi
done
