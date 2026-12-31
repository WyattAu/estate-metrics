# Profile canon survey (2026-12-31, lane 28Q2-S2-pre)

Canon: OmniRust-template `[profile.release]` — `lto = "thin"`,
`codegen-units = 1`, `strip = true` (OMNI-CORE "Release profile canon").
Roadmap contract: repos missing the canon profile fail ADVISORY for one
loop, then gate.

Method: grep pass over every dev-tree workspace root
(`*/Cargo.toml` containing `[workspace]`), classifying CANON (has
`[profile.release]` with `lto` + `codegen-units`), DEVIATE (has the
section but missing canon keys), MISSING (no section). Profile-only
changes do not affect `Cargo.lock` or compile results.

## Counts (103 workspace repos)

| Class | Repos |
|---|---|
| CANON | 57 |
| DEVIATE (partial keys) | 11 |
| MISSING (cargo defaults: no LTO, codegen-units=16, no strip) | 35 |

## Fixed this lane (8, largest/most-built first)

trade-tester, morph, pipe-kit, hash-kit, num-kit, ironclaw, typed-id,
validkit. Commit hashes: see the repos themselves (commits are
Cargo.toml-only). ironclaw gained `lto`/`codegen-units` on its existing
`strip` block; the kit repos kept their existing `[profile.bench]
debug = true` (already canon).

## Skipped, with reason

- **dirty**: skygauge (runtime ledger/data files modified),
  bizkit (Cargo.toml/lock already modified in-flight), test-kit
  (ci.yml modified).
- **foreign (upstream mirrors, do not diverge)**: quinn, tao
  (both also in the offender set; leave to upstream).
- **vendor-locked (per lane contract)**: clawdius, pdfcraft,
  tumbleweed, chisel-doc — none were in the offender set.

## Remainder for the next loop (33)

- MISSING (26): advent-of-code, algo-kit, alloc-kit, archive-kit,
  atomic-write-kit, bar-store-kit, bench-kit, bt-engine,
  chisel-platform, civil-date, ds-kit, enc-kit, estate-data-kit,
  estate-metrics, lru-policy, math-kit, mcp-fleet-doctor, need-radar,
  pay-kit, polyfont, reggap, si-kit, stats-kit, text-kit, type-kit,
  units-kit.
- DEVIATE (7): comfyui-kit, problem-miner, reply-watcher, signalkit,
  skillkit, tachyon-plugins, trendkit.
- estate-metrics itself is on the list: fix its own Cargo.toml in a
  follow-up lane (this lane only adds this report).
