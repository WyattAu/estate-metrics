# estate-metrics

Estate metrics registry: collectors, README managed-block renderer, and
(read-only) warehouse API for the WyattAu estate.

Design and decision records live in the canon:
`WyattAu/estate-registries`, `docs/estate-metrics/` and `adr/0003`.

## Layout

| Path | Contents |
|---|---|
| `crates/metrics-core` | typed contract: `estate.data` envelopes, metric records, managed-block rendering |
| `crates/metrics-cli` | the `estate-metrics` binary: `collect cargo|ci|security|code|docs|git|graph|size|all`, `render readme` |
| `worker/` | Cloudflare Worker: read-only API over Postgres via Hyperdrive (Phase 1) |
| `schemas/` | JSON Schema per envelope kind (v1) |
| `fixtures/` | recorded upstream responses shared by tests |

## Usage

```
estate-metrics collect all --repo . --slug OWNER/REPO -o .estate/metrics/snapshot.json
estate-metrics render readme README.md --snapshot .estate/metrics/snapshot.json
estate-metrics render readme README.md --snapshot .estate/metrics/snapshot.json --check
```

Offline replay (tests, CI without network): pass `--crates-file`,
`--runs-file`, `--audit-file`.

## Rules

- Every persisted value is an `estate.data` v1 envelope.
- Every metric carries an honesty label (`measured`, `sampled`,
  `build-only`, `estimated`) and a source. Missing provenance is a
  construction error, not a runtime possibility.
- Collectors degrade loudly: an upstream failure is `status: "error"`
  with the reason, never a silent zero.
- Every metric family names a consumer (README block, gate, or site
  view) before its collector is written (REQ-METRICS-CONSUMER).
- The renderer owns only the managed block between the markers.

## Status

Phase 0 pilot port of `estate-registries/tools/metrics/` (Python) to Rust.
The ADR is proposed until the pilot acceptance criteria pass.
