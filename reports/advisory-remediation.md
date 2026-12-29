# Advisory remediation triage (2026-12-27)

Method: `cargo audit --json` per repo for the advisory list, then
`cargo tree --locked -i <pkg>` per package to classify reachability.
Two categories, both real but with different urgency:

- **default-graph**: the vulnerable crate is in a build with default
  features. Every default build of the repo carries it.
- **feature-gated**: reachable only when a non-default feature is
  enabled. Consumers enabling that feature carry it; default builds do
  not. `cargo audit` counts these because the lockfile records all
  optional-dep packages.

## Default-graph debt (22 vulns, 6 repos) - the real queue

| Repo | Vulns | Packages | Fix path |
|---|---|---|---|
| aperture-vault | 5 | crypto-bigint 0.5->0.7, curve25519-dalek 4->5, libsqlite3-sys 0.30->0.39, rsa 0.9->0.10, zip 2->9 | Major migrations per crate |
| ai-memory | 5 | libsqlite3-sys 0.39, quinn-udp (done in wave 1, lock pre-dates), rmcp 2->3.7, serde_json (done, lock pre-dates), url | rmcp + libsqlite3-sys majors; lock refresh |
| argus | 5 | crypto-bigint 0.7, curve25519-dalek 5, rsa 0.10, serde_json (lock pre-dates), url | RustCrypto 0.14 stack + rsa 0.10 |
| authbox | 3 | crypto-bigint 0.7, rustls-webpki, url | RustCrypto 0.14 stack |
| barbican | 3 | crypto-bigint 0.7, curve25519-dalek 5, rsa 0.10 | RustCrypto 0.14 stack |
| alertkit | 1 | url 2.5.9 | Semver: `cargo update -p url` |

Highest-leverage single change: **tokenkit's jsonwebtoken backend**.
tokenkit enables jsonwebtoken's `rust_crypto` feature, which pulls the
vulnerable rsa 0.9 chain into accessctl, argus, barbican (and
aperture-vault via its own jsonwebtoken). Migrating tokenkit to the
default (ring) backend or to a rsa-0.10-capable release clears the rsa
advisory in every dependent repo with one crate change. Key-type API
differences between backends make this a real migration, not a flag
flip.

Second cluster: the **RustCrypto 0.13 stack** (elliptic-curve 0.13 ->
crypto-bigint 0.5; ed25519-dalek 2 -> curve25519-dalek 4) feeds
crypto-bigint and curve25519-dalek everywhere. The 0.14 stack
(crypto-bigint 0.7, curve25519-dalek 5.1) is the fix; it lands via
elliptic-curve/p256/ed25519-dalek majors in the same crates.

## Feature-gated debt (9 vulns, 3 repos)

| Repo | Vulns | Packages | Gate |
|---|---|---|---|
| accessctl | 3 | rsa, crypto-bigint, curve25519-dalek | `tokenkit` feature (optional, not default) |
| auditlog | 5 | libsqlite3-sys, rsa (sqlx-mysql), rustls-webpki, url, webpki-roots | sqlx/mysql + webpki feature paths |
| cachekit | 1 | libsqlite3-sys | feature path |

These clear automatically when the parent crates migrate; they also
resolve for any consumer that does not enable the gate feature.

## aether-core (route fixes landed 2026-12-28; gate green; the semver wave 82 -> 49)

The compatible wave (276 crates) cleared the stale-lock advisories. The
remaining 49 entries are majors, in three clusters:

| Cluster | Crates | Patched |
|---|---|---|
| RustCrypto 0.14 stack | crypto-bigint 0.7.6, curve25519-dalek 5.1, rsa 0.10 | via tokenkit 0.1.1 -> 2.0.0 (backend switch) or direct jsonwebtoken feature change |
| sqlite | libsqlite3-sys 0.41 | via rusqlite 0.32 -> 0.44 (proven in aperture-vault) |
| wasmtime runtime | wasmtime 25.0.3 -> 34.0.2, wasmtime-wasi 45.0.0 | the WASM actor-executor seam; the largest single migration in the estate |

wasmtime's advisory has no 25.x patch (the fix was backported only to
24.0.4 and forward-ported to 33/34), so the runtime must take the major.

## Already clean (0 vulns)

uring-kit, civil-date, bench-kit, api-types, app-error (semver wave 1),
and the following pruned or fixed in waves 1-2: alertkit's serde_json,
cachekit's serde_json/url, authbox's serde_json, barbican's serde_json.

## What was fixed in waves 1-2 (semver-compatible, shipped)

15 lockfile commits across 13 repos: serde_json 1.0.157, url 2.5.9,
rustls 0.23.49, libz-sys 1.1.33, webpki-roots 1.0.12, quinn-proto/quinn-udp
(blobkit pending branch merge), plus orphan-phantom pruning in accessctl.

## Measurement notes

- `cargo audit` counts are lockfile-wide (upper bound); the
  default-graph count is the lower bound. The warehouse's
  `security.advisories.open` uses the audit count; the dashboard and
  report inherit that. A future refinement: record both counts.
- blobkit: no quinn dependency exists on `main` at all - the earlier
  "6 vulns" measured the `wasm-gate` checkout's local lock, not the
  default branch. With the lockfile also gitignored (RH-5), main's
  advisory state has no audit artifact; the repo is excluded from
  estate totals until it tracks a lock.
- aether-core: excluded (active reqwest-0.13 wave from another session
  occupies the tree; its 82-advisory count is mostly unmaintained
  warnings and re-locks after the wave).
