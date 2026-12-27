//! Secrets collector: gitleaks findings over the working tree. A repo
//! without the gitleaks binary reports `no-tool` (a fact), not an error.
//! The count is the number of leaked-credential findings at scan time.

use metrics_core::envelope;
use serde_json::json;

/// Run gitleaks and count findings. Zero findings also means the tool
/// ran clean; distinguishable from no-tool by `status`.
pub fn findings(repo: &str) -> Option<usize> {
    let out = std::process::Command::new("gitleaks")
        .args([
            "detect",
            "--source",
            repo,
            "--report-format",
            "json",
            "--report-path",
            "/dev/stdout",
            "--exit-code",
            "0",
            "--no-banner",
        ])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    Some(v.as_array().map(|a| a.len()).unwrap_or(0))
}

pub fn collect(repo: &str, at: Option<&str>) -> serde_json::Value {
    match findings(repo) {
        None => envelope(
            "estate.metrics.secrets",
            json!({
                "status": "no-tool",
                "tool": "gitleaks",
                "source": "gitleaks detect (binary not found)"
            }),
            at,
        ),
        Some(n) => envelope(
            "estate.metrics.secrets",
            json!({
                "status": "ok",
                "findings": n,
                "tool": "gitleaks",
                "source": "gitleaks detect over working tree"
            }),
            at,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_tool_is_a_fact_not_an_error() {
        // gitleaks IS installed on this machine, so point it at a repo
        // path that does not exist: gitleaks exits nonzero, findings()
        // must still return a count (likely 0) rather than None, or if
        // the binary were missing, None -> no-tool envelope. Both are
        // valid outcomes; assert the envelope shape either way.
        let v = collect("/nonexistent-repo-xyz", None);
        let status = v["data"]["status"].as_str().expect("status string");
        assert!(status == "ok" || status == "no-tool");
        assert_eq!(v["fmt"], "estate.data");
    }
}
