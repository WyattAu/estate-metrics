#!/bin/bash
# The estate dependency-propagation order: given a crate name, emit the
# estate repos that depend on it, ordered shallowest-first (the bump
# order: bump the leaves, then the parents, then the root consumers).
#
# Usage: dep-chain.sh <crate-name> [estate-root]
# Evidence: the tokenkit 3.0.0 propagation (barbican -> ws-barbican ->
# aether-core) was walked by hand over 2 days; this computes it in one
# pass over the local checkouts' manifests.
set -u
crate="${1:?usage: dep-chain.sh <crate-name> [estate-root]}"
root="${2:-$HOME/dev/src/github.com/WyattAu}"

# Pass 1: the direct dependents (the repos whose manifests reference the crate)
declare -A depth
for dir in "$root"/*/; do
  repo=$(basename "$dir")
  [ -f "$dir/Cargo.toml" ] || continue
  if grep -qE "(^|[^a-z-])${crate}[ =\"'\]" "$dir/Cargo.toml" 2>/dev/null; then
    depth[$repo]=1
  fi
done

# Pass 2: the transitive dependents (the repos depending on a depth-N
# repo's crate, e.g. ws-barbican depends on barbican which depends on
# tokenkit) — iterate until stable.
changed=1
while [ "$changed" = "1" ]; do
  changed=0
  for dir in "$root"/*/; do
    repo=$(basename "$dir")
    [ -f "$dir/Cargo.toml" ] || continue
    [ -n "${depth[$repo]:-}" ] && continue
    for dep_repo in "${!depth[@]}"; do
      [ "$dep_repo" = "$repo" ] && continue
      if grep -qE "(^|[^a-z-])${dep_repo}[ =\"'\[]" "$dir/Cargo.toml" 2>/dev/null; then
        depth[$repo]=$((${depth[$dep_repo]} + 1))
        changed=1
        break
      fi
    done
  done
done

# Emit ordered by depth (the bump order).
for repo in $(for r in "${!depth[@]}"; do printf '%s %s\n' "${depth[$r]}" "$r"; done | sort -n | awk '{print $2}'); do
  echo "$repo (depth ${depth[$repo]})"
done
