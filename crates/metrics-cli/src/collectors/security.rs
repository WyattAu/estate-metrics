//! Security collector: open advisories from cargo audit.

use std::path::Path;

use metrics_core::envelope;
use serde_json::{json, Value};

pub fn collect(repo: &str, audit: &Value, at: Option<&str>) -> Value {
    let vulns = audit["vulnerabilities"]["list"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let advisories: Vec<Value> = vulns
        .iter()
        .map(|v| {
            json!({
                "id": v["advisory"]["id"].as_str().unwrap_or(""),
                "package": v["package"]["name"].as_str().unwrap_or(""),
                "title": v["advisory"]["title"].as_str().unwrap_or("").chars().take(160).collect::<String>(),
            })
        })
        .collect();
    let repo_name = Path::new(repo)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(repo);
    // Two-tier accounting: vulnerabilities (real, patched versions exist)
    // vs warnings (unmaintained/yanked/informational — no patch, a
    // dependency-health signal). The total stays `advisories_open` for
    // continuity; the split makes triage prioritizable.
    let warnings = audit["warnings"]["unmaintained"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let data = json!({
        "status": "ok",
        "advisories_open": advisories.len(),
        "vulns": advisories.len(),
        "warnings": warnings.len(),
        "advisories": advisories,
        "source": format!("cargo audit ({repo_name})"),
    });
    envelope("estate.metrics.security", data, at)
}

pub fn collect_repo(repo: &str, audit: Option<Value>, at: Option<&str>) -> Result<Value, String> {
    let payload = match audit {
        Some(v) => v,
        None => crate::upstream::run_audit(repo)?,
    };
    Ok(collect(repo, &payload, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advisory_captured() {
        let audit: Value =
            serde_json::from_str(include_str!("../../../../fixtures/audit.json")).unwrap();
        let env = collect("repo", &audit, Some("2026-12-21T12:00:00Z"));
        assert_eq!(env["data"]["advisories_open"], 1);
        assert_eq!(env["data"]["vulns"], 1);
        assert_eq!(env["data"]["advisories"][0]["id"], "RUSTSEC-2026-0001");
    }

    #[test]
    fn clean() {
        let audit: Value =
            serde_json::from_str(include_str!("../../../../fixtures/audit_clean.json")).unwrap();
        let env = collect("repo", &audit, None);
        assert_eq!(env["data"]["advisories_open"], 0);
        assert_eq!(env["data"]["vulns"], 0);
        assert_eq!(env["data"]["warnings"], 0);
    }
}
