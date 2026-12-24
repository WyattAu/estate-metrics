//! Platform compatibility collector (NOW tier): facts from the manifest,
//! source scan and CI config. Actual cross-target builds are BUILD tier.

use std::path::Path;

use metrics_core::envelope;
use serde_json::{json, Value};

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

pub fn collect(repo: &str, at: Option<&str>) -> Result<Value, String> {
    let root = Path::new(repo);
    let manifest = read(&root.join("Cargo.toml")).ok_or("Cargo.toml missing")?;
    let doc: toml::Value = manifest.parse().map_err(|e| format!("Cargo.toml: {e}"))?;
    let pkg = doc.get("package");
    let ws = doc.get("workspace").and_then(|w| w.get("package"));
    let field = |k: &str| -> String {
        pkg.and_then(|p| p.get(k))
            .or_else(|| ws.and_then(|w| w.get(k)))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let msrv = field("rust-version");
    let edition = field("edition");
    let crate_type: Vec<String> = pkg
        .and_then(|p| p.get("crate-type"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_else(|| vec!["lib".to_string()]);

    // no_std: attribute scan over Rust sources
    let mut no_std = false;
    let mut has_async = false;
    for src in ["src", "crates"] {
        let dir = root.join(src);
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for e in entries.flatten() {
                let p = e.path();
                let text = if p.is_dir() {
                    continue;
                } else {
                    read(&p).unwrap_or_default()
                };
                if text.contains("#![no_std]") {
                    no_std = true;
                }
                if text.contains("async fn") || text.contains("#[tokio::") {
                    has_async = true;
                }
            }
        }
    }

    // CI config facts: is the wasm target tested, which OS runners appear
    let ci = read(&root.join(".github/workflows/ci.yml")).unwrap_or_default();
    let wasm_ci_tested = ci.contains("wasm-targets: true") || ci.contains("wasm32");
    let os_count = ci.matches("runs-on: ubuntu-latest").count()
        + ci.matches("runs-on: macos").count()
        + ci.matches("runs-on: windows").count();

    let data = json!({
        "status": "ok",
        "msrv": msrv,
        "edition": edition,
        "crate_type": crate_type,
        "no_std": no_std,
        "async_runtime": if has_async { "tokio/async" } else { "sync" },
        "wasm_ci_tested": wasm_ci_tested,
        "ci_os_runners": os_count,
        "source": "Cargo.toml + source scan + CI config",
    });
    Ok(envelope("estate.metrics.platform", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_std_scan_and_ci_facts() {
        let dir = std::env::temp_dir().join(format!("em-plat-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            "[package]\nname = \"p\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), "#![no_std]\n").unwrap();
        let env = collect(dir.to_str().unwrap(), Some("2026-12-22T12:00:00Z")).unwrap();
        assert_eq!(env["data"]["no_std"], true);
        assert_eq!(env["data"]["wasm_ci_tested"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fixture_manifest_facts() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo");
        let env = collect(repo, Some("2026-12-21T12:00:00Z")).unwrap();
        let d = &env["data"];
        assert_eq!(d["msrv"], "1.85");
        assert_eq!(d["edition"], "2021");
        assert_eq!(d["crate_type"], json!(["lib"]));
        assert_eq!(d["no_std"], false);
        assert_eq!(d["wasm_ci_tested"], false);
    }
}
