#!/bin/bash
# The warehouse-driven remediation queue: pull the advisory counts from
# the estate warehouse API and emit the prioritized markdown queue —
# the triage the campaign maintained by hand in a ledger file, generated
# instead.
#
# Usage: gen-queue.sh [api-base] — default: the estate-metrics worker.
set -u
api="${1:-https://estate-metrics-worker.wyatt-au.workers.dev/api/estate}"

curl -s -A "estate-metrics/0.1 (wyattau.com)" "$api/repos" | jq -r '.repos[]' | while read -r repo; do
  detail=$(curl -s -A "estate-metrics/0.1 (wyattau.com)" "$api/repos/$(printf '%s' "$repo" | jq -Rr @uri)")
  vulns=$(printf '%s' "$detail" | jq -r '[.metrics[] | select(.metric == "security.vulns") | .value_num] | first // empty')
  warns=$(printf '%s' "$detail" | jq -r '[.metrics[] | select(.metric == "security.warnings") | .value_num] | first // empty')
  collected=$(printf '%s' "$detail" | jq -r '[.metrics[0].collected_at] | first // empty' | cut -dT -f1)
  if [ -n "$vulns" ] && [ "$vulns" != "0" ]; then
    echo "FIX: $repo — $vulns vulns (+${warns:-0} warnings) as of $collected"
  elif [ -n "$warns" ] && [ "$warns" != "0" ]; then
    echo "REVIEW: $repo — $warns unmaintained-dep warnings as of $collected"
  fi
done | sort -t' ' -k2
