# schemas

Generated JSON Schema (v1) for the typed contract, produced from the
`metrics-core` Rust types by `cargo xtask schemas`. Never hand-edit:
the drift test (`cargo test -p xtask`) fails when a committed schema
differs from the Rust contract.

The `estate.data` envelope itself is the estate-wide contract, defined
by the estate data standard, not by this repo.
