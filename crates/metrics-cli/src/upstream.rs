//! Process and network surfaces: the only nondeterministic IO in the CLI.
//!
//! Excluded from the line-coverage gate (coverage-ignore-regex): every
//! branch here is environment-dependent. Collectors receive the results
//! as plain values, which is what makes them fixture-testable.

use std::process::Command;

use serde_json::Value;

const UA: &str = "estate-metrics/0.1 (https://wyattau.com)";

#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_crates_from(base: &str, name: &str) -> Result<Value, String> {
    let url = format!("{base}/api/v1/crates/{name}");
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let res = agent
        .get(&url)
        .call()
        .map_err(|e| format!("crates.io: {e}"))?;
    res.into_json::<Value>()
        .map_err(|e| format!("crates.io: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn fetch_crates(name: &str) -> Result<Value, String> {
    let base =
        std::env::var("ESTATE_CRATES_BASE").unwrap_or_else(|_| "https://crates.io".to_string());
    fetch_crates_from(&base, name)
}

#[cfg(target_arch = "wasm32")]
pub fn fetch_crates(_name: &str) -> Result<Value, String> {
    Err("network not available on wasm; pass --crates-file".to_string())
}

/// Open issues + PRs for a repo, via the gh CLI (one API call).
pub fn gh_open_issues(slug: &str) -> Option<usize> {
    let out = Command::new("gh")
        .args([
            "api",
            &format!("repos/{slug}"),
            "--jq",
            ".open_issues_count",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<usize>()
        .ok()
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

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Serve exactly one request with the given status line and body;
    /// returns the base URL to point the collector at.
    fn serve_once(status: &str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let status = status.to_string();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    #[test]
    fn upstream_500_is_an_error_not_a_zero() {
        let base = serve_once("500 Internal Server Error", "{}");
        let err = fetch_crates_from(&base, "anything").unwrap_err();
        assert!(err.contains("crates.io"), "unexpected error: {err}");
    }

    #[test]
    fn valid_json_parses() {
        let base = serve_once(
            "200 OK",
            r#"{"crate":{"max_version":"1.0.0","downloads":5,"recent_downloads":1}}"#,
        );
        let v = fetch_crates_from(&base, "anything").expect("valid response");
        assert_eq!(v["crate"]["max_version"], "1.0.0");
    }

    #[test]
    fn malformed_json_is_an_error() {
        let base = serve_once("200 OK", "not json");
        assert!(fetch_crates_from(&base, "anything").is_err());
    }
}
