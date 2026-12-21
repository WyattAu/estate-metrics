//! Process and network surfaces: the only nondeterministic IO in the CLI.
//!
//! Excluded from the line-coverage gate (coverage-ignore-regex): every
//! branch here is environment-dependent. Collectors receive the results
//! as plain values, which is what makes them fixture-testable.

use std::process::Command;

use serde_json::Value;

const UA: &str = "estate-metrics/0.1 (https://wyattau.com)";

#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_crates(name: &str) -> Result<Value, String> {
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
pub fn fetch_crates(_name: &str) -> Result<Value, String> {
    Err("network not available on wasm; pass --crates-file".to_string())
}

/// Last 60 workflow runs via the gh CLI.
pub fn gh_runs(slug: &str) -> Result<Vec<Value>, String> {
    let out = Command::new("gh")
        .args([
            "run",
            "list",
            "--repo",
            slug,
            "--limit",
            "60",
            "--json",
            "workflowName,conclusion,createdAt",
        ])
        .output()
        .map_err(|e| format!("gh: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "gh failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice::<Vec<Value>>(&out.stdout).map_err(|e| format!("gh json: {e}"))
}

/// cargo audit in the repo. It exits non-zero when advisories exist;
/// the JSON on stdout is parsed regardless of exit code.
pub fn run_audit(repo: &str) -> Result<Value, String> {
    let out = Command::new("cargo")
        .args(["audit", "--json"])
        .current_dir(repo)
        .output()
        .map_err(|e| format!("cargo audit: {e}"))?;
    serde_json::from_slice::<Value>(&out.stdout).map_err(|e| format!("cargo audit json: {e}"))
}

/// Run git in the repo, returning stdout. Used by the git-history collector.
pub fn git(repo: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(["-C", repo])
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
