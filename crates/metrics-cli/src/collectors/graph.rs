//! Dependency-graph collector from Cargo.lock: package count, direct
//! dependencies, and duplicate crate versions (same name, many versions).

use std::collections::BTreeMap;
use std::path::Path;

use metrics_core::envelope;
use serde_json::{json, Value};

pub fn collect(repo: &str, at: Option<&str>) -> Result<Value, String> {
    let lock_text = match std::fs::read_to_string(Path::new(repo).join("Cargo.lock")) {
        Ok(t) => t,
        Err(_) => {
            // No lockfile is a legitimate state (libraries often omit
            // it): a fact, not an error, and never a silent zero.
            return Ok(envelope(
                "estate.metrics.graph",
                json!({"status": "no-lockfile", "reason": "Cargo.lock absent"}),
                at,
            ));
        }
    };
    let lock: toml::Value = lock_text
        .parse()
        .map_err(|e| format!("{repo}/Cargo.lock: {e}"))?;
    let packages = lock
        .get("package")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let mut versions: BTreeMap<String, usize> = BTreeMap::new();
    for p in &packages {
        if let Some(name) = p.get("name").and_then(|n| n.as_str()) {
            *versions.entry(name.to_string()).or_insert(0) += 1;
        }
    }
    let duplicates: Vec<Value> = versions
        .iter()
        .filter(|(_, n)| **n > 1)
        .take(20)
        .map(|(name, n)| json!({"crate": name, "versions": n}))
        .collect();
    let manifest = std::fs::read_to_string(Path::new(repo).join("Cargo.toml"))
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))?;
    let doc: toml::Value = manifest
        .parse()
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))?;
    let direct: usize = ["dependencies", "dev-dependencies", "build-dependencies"]
        .iter()
        .filter_map(|k| {
            doc.get(k)
                .or_else(|| doc.get("workspace").and_then(|w| w.get(k)))
        })
        .filter_map(|t| t.as_table())
        .map(|t| t.len())
        .sum();
    let data = json!({
        "status": "ok",
        "lock_packages": packages.len(),
        "deps_direct": direct,
        "duplicates": duplicates,
        "duplicate_crates": versions.values().filter(|n| **n > 1).count(),
        "source": "Cargo.lock",
    });
    Ok(envelope("estate.metrics.graph", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_lock_stats() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo");
        let env = collect(repo, Some("2026-12-21T12:00:00Z")).unwrap();
        let d = &env["data"];
        assert_eq!(d["lock_packages"], 3);
        assert_eq!(d["deps_direct"], 2);
        assert_eq!(d["duplicate_crates"], 1);
        assert_eq!(d["duplicates"][0]["crate"], "itoa");
    }
}
