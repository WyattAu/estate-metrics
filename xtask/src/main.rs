//! Dev tasks for this repo only. Consumer repos use the released
//! `estate-metrics` binary and never run xtask.
//!
//! Usage: `cargo xtask schemas [--check]`

use std::path::{Path, PathBuf};

use metrics_core::render::Snapshot;
use metrics_core::Metric;
use schemars::schema_for;

/// (file stem, generated schema) pairs, sorted by stem.
fn generated() -> Vec<(&'static str, serde_json::Value)> {
    let mut out = vec![
        (
            "metric",
            serde_json::to_value(schema_for!(Metric)).expect("schema serializes"),
        ),
        (
            "snapshot",
            serde_json::to_value(schema_for!(Snapshot)).expect("schema serializes"),
        ),
    ];
    out.sort_by_key(|(name, _)| *name);
    out
}

fn schemas_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("schemas")
        .join("v1")
}

fn render(value: &serde_json::Value) -> String {
    let mut text = serde_json::to_string_pretty(value).expect("schema renders");
    text.push('\n');
    text
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("schemas") => {
            let check = args.iter().any(|a| a == "--check");
            let dir = schemas_dir();
            if !check {
                std::fs::create_dir_all(&dir).expect("create schemas dir");
            }
            let mut drift = 0;
            for (name, value) in generated() {
                let path = dir.join(format!("{name}.schema.json"));
                let text = render(&value);
                if check {
                    let committed = std::fs::read_to_string(&path).unwrap_or_default();
                    if committed != text {
                        eprintln!("STALE: {}: run cargo xtask schemas", path.display());
                        drift += 1;
                    }
                } else {
                    std::fs::write(&path, &text).expect("write schema");
                    println!("wrote {}", path.display());
                }
            }
            if drift > 0 {
                std::process::exit(1);
            }
        }
        other => {
            eprintln!("xtask: unknown task {other:?}; available: schemas [--check]");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drift gate: the committed schemas must equal the Rust contract.
    /// Runs in the normal test job, so CI enforces it with no extra wiring.
    #[test]
    fn committed_schemas_match_the_contract() {
        let dir = schemas_dir();
        for (name, value) in generated() {
            let path = dir.join(format!("{name}.schema.json"));
            let committed = std::fs::read_to_string(&path)
                .unwrap_or_else(|_| panic!("missing {}: run cargo xtask schemas", path.display()));
            assert_eq!(committed, render(&value), "{name} schema is stale");
        }
    }

    #[test]
    fn generation_is_deterministic() {
        assert_eq!(generated(), generated());
    }
}
