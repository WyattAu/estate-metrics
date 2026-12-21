//! Cargo/crates.io collector: local version, published version,
//! downloads, workspace crate count.

use std::path::Path;

use metrics_core::envelope;
use serde_json::{json, Value};

const UA: &str = "estate-metrics/0.1 (https://wyattau.com)";

fn read_manifest(repo: &str) -> Result<toml::Value, String> {
    let text = std::fs::read_to_string(Path::new(repo).join("Cargo.toml"))
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))?;
    text.parse::<toml::Value>()
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))
}

fn workspace_crates(repo: &str, doc: &toml::Value) -> usize {
    let members = match doc
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(|m| m.as_array())
    {
        Some(m) => m,
        None => return 1,
    };
    let mut count = 0;
    for m in members {
        if let Some(pattern) = m.as_str() {
            let (dir, _) = pattern.split_once('*').unwrap_or((pattern, ""));
            let base = Path::new(repo).join(dir);
            if let Ok(entries) = std::fs::read_dir(&base) {
                for entry in entries.flatten() {
                    if entry.path().join("Cargo.toml").is_file() {
                        count += 1;
                    }
                }
            }
        }
    }
    count.max(1)
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch_crates(name: &str) -> Result<Value, String> {
    let url = format!("https://crates.io/api/v1/crates/{name}");
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let res = agent
        .get(&url)
        .call()
        .map_err(|e| format!("crates.io: {e}"))?;
    res.into_json::<Value>()
        .map_err(|e| format!("crates.io: {e}"))
}

#[cfg(target_arch = "wasm32")]
fn fetch_crates(_name: &str) -> Result<Value, String> {
    Err("network not available on wasm; pass --crates-file".to_string())
}

pub fn collect(repo: &str, crates: Option<Value>, at: Option<&str>) -> Result<Value, String> {
    let doc = read_manifest(repo)?;
    let pkg = doc.get("package");
    let ws_pkg = doc.get("workspace").and_then(|w| w.get("package"));
    let dirname = Path::new(repo)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();
    let name = pkg
        .and_then(|p| p.get("name"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or(dirname);
    let local = pkg
        .and_then(|p| p.get("version"))
        .or_else(|| ws_pkg.and_then(|w| w.get("version")))
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let mut data = json!({
        "status": "ok",
        "crate": name,
        "version_local": local,
        "workspace_crates": workspace_crates(repo, &doc),
        "source": format!("https://crates.io/crates/{name}"),
    });
    match crates.map(Ok).unwrap_or_else(|| fetch_crates(&name)) {
        Ok(payload) => {
            let c = &payload["crate"];
            data["version_published"] = c["max_version"].clone();
            data["downloads"] = c["downloads"].clone();
            data["downloads_recent"] = c["recent_downloads"].clone();
        }
        Err(e) => {
            data["status"] = json!("error");
            data["error"] = json!(e.chars().take(200).collect::<String>());
        }
    }
    Ok(envelope("estate.metrics.cargo", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fixture_repo_and_crates_io() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo");
        let crates: Value =
            serde_json::from_str(include_str!("../../../../fixtures/crates_io.json")).unwrap();
        let env = collect(repo, Some(crates), Some("2026-12-21T12:00:00Z")).unwrap();
        assert_eq!(env["fmt"], "estate.data");
        assert_eq!(env["updated_at"], "2026-12-21T12:00:00Z");
        assert_eq!(env["data"]["crate"], "fixture-crate");
        assert_eq!(env["data"]["version_local"], "0.2.0");
        assert_eq!(env["data"]["version_published"], "0.3.1");
        assert_eq!(env["data"]["downloads"], 1234);
        assert_eq!(env["data"]["workspace_crates"], 1);
    }

    #[test]
    fn workspace_root_falls_back_to_dir_name() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo_ws");
        let crates: Value =
            json!({"crate": {"max_version": "0.2.0", "downloads": 1, "recent_downloads": 0}});
        let env = collect(repo, Some(crates), None).unwrap();
        assert_eq!(env["data"]["crate"], "repo_ws");
        assert_eq!(env["data"]["version_local"], "0.2.0");
    }
}
