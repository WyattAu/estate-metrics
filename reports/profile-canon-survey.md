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

## Remainder closed (2027-01-02)

All 33 remaining workspaces fixed: 32 pushed (origin; estate-data-kit and
need-radar pushed to forgejo+github), 1 local-only (tachyon-plugins, no
git remote). DEVIATE repos kept existing keys and gained only the missing
canon keys (tachyon kept opt-level=z/panic=abort); every Cargo.toml was
TOML-validated. estate-metrics' own profile is fixed in 675c4f1.

- MISSING (26): advent-of-code 92debec, algo-kit be3edf5, alloc-kit 741534d, archive-kit e8ee56c, atomic-write-kit d87f055, bar-store-kit 06bea8d, bench-kit 7ce4667, bt-engine c8799aa, chisel-platform a4b7e74, civil-date 67aa7ad, ds-kit 1ec2546, enc-kit fd154e0, estate-data-kit 5827fc7, estate-metrics 675c4f1, lru-policy 929978b, math-kit a02b0d5, mcp-fleet-doctor 86afbd9, need-radar 4fc111f, pay-kit dfd7b1c, polyfont 5ec1eeb, reggap b46aa7d, si-kit f84c0f3, stats-kit b838671, text-kit 50dbc4c, type-kit b99f65c, units-kit 8ff41aa
- DEVIATE (7): comfyui-kit 5411efd, problem-miner 4c8ba9f, reply-watcher f8fb8f8, signalkit 95d7270, skillkit 727b891, tachyon-plugins 2558220 (local-only), trendkit da2d9fd
