//! Artifact-size collector: measures existing build artifacts, never
//! builds. A repo without artifacts is `not-built` (a fact), not an
//! error.

use std::path::Path;

use metrics_core::envelope;
use serde_json::json;

pub struct Sizes {
    pub artifacts: usize,
    pub total_bytes: u64,
    pub largest_bytes: u64,
    pub largest_name: String,
}

/// Measure regular files directly inside `dir`.
pub fn scan(dir: &Path) -> Option<Sizes> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut s = Sizes {
        artifacts: 0,
        total_bytes: 0,
        largest_bytes: 0,
        largest_name: String::new(),
    };
    for entry in entries.flatten() {
        let meta = match entry.metadata() {
            Ok(m) if m.is_file() => m,
            _ => continue,
        };
        s.artifacts += 1;
        s.total_bytes += meta.len();
        if meta.len() > s.largest_bytes {
            s.largest_bytes = meta.len();
            s.largest_name = entry.file_name().to_string_lossy().into_owned();
        }
    }
    Some(s)
}

pub fn collect(repo: &str, artifacts: Option<&str>, at: Option<&str>) -> serde_json::Value {
    let dir = artifacts
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(repo).join("target").join("release"));
    match scan(&dir) {
        None => envelope(
            "estate.metrics.size",
            json!({"status": "not-built", "dir": dir.display().to_string()}),
            at,
        ),
        Some(s) => envelope(
            "estate.metrics.size",
            json!({
                "status": "ok",
                "dir": dir.display().to_string(),
                "artifacts": s.artifacts,
                "total_bytes": s.total_bytes,
                "largest_bytes": s.largest_bytes,
                "largest_name": s.largest_name,
                "source": "artifact stat (existing build output)",
            }),
            at,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_artifacts_measured() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/artifacts");
        let env = collect("ignored", Some(dir), Some("2026-12-21T12:00:00Z"));
        let d = &env["data"];
        assert_eq!(d["status"], "ok");
        assert_eq!(d["artifacts"], 2);
        assert_eq!(d["total_bytes"], 25);
        assert_eq!(d["largest_name"], "big.wasm");
    }

    #[test]
    fn missing_dir_is_not_built() {
        let env = collect("ignored", Some("/nonexistent/artifacts"), None);
        assert_eq!(env["data"]["status"], "not-built");
    }
}
