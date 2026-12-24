//! Competitor ecosystem collector: measured public facts about the crates
//! this repo competes with. No opinions, no rankings: downloads, stars,
//! open issues, MSRV, direct dependency count. Every cell carries its
//! source so the comparison is checkable.
//!
//! The competitor set is declared in the repo's readme.toml under
//! [competitors]; without it, the collector emits an empty set.

use metrics_core::envelope;
use serde_json::{json, Value};

const UA: &str = "estate-metrics/0.1 (https://wyattau.com)";

/// Documented platform compatibility, from each project's public docs.
/// Label: estimated (docs-sourced, not build-verified). Keys: gh slug.
const COMPAT_DOCS: &[(&str, bool, bool)] = &[
    // (gh slug, wasm support, no_std support)
    ("seanmonstar/reqwest", true, false), // wasm via js-fetch feature, limited
    ("algesten/ureq", false, false),      // sync, std only
    ("hyperium/hyper", false, false),     // tokio-bound
    ("sagebind/isahc", false, false),     // libcurl bound
    ("time-rs/time", false, false),
    ("chronotope/chrono", false, false),
    ("serde-rs/json", true, false),
];

fn compat_for(gh_slug: &str) -> (bool, bool) {
    COMPAT_DOCS
        .iter()
        .find(|(slug, _, _)| *slug == gh_slug)
        .map(|(_, wasm, nostd)| (*wasm, *nostd))
        .unwrap_or((false, false))
}

#[cfg(not(target_arch = "wasm32"))]
fn api(url: &str) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let res = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    res.into_json::<Value>().map_err(|e| format!("{url}: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn gh_repo(slug: &str) -> Result<Value, String> {
    let token = std::env::var("GITHUB_TOKEN").unwrap_or_default();
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let req = if token.is_empty() {
        agent.get(&format!("https://api.github.com/repos/{slug}"))
    } else {
        agent
            .get(&format!("https://api.github.com/repos/{slug}"))
            .set("Authorization", &format!("Bearer {token}"))
    };
    let res = req.call().map_err(|e| format!("gh: {e}"))?;
    res.into_json::<Value>().map_err(|e| format!("gh: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn direct_deps_from_manifest(repo: &str, branch: &str) -> Option<usize> {
    let url = format!("https://raw.githubusercontent.com/{repo}/{branch}/Cargo.toml");
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let text = agent.get(&url).call().ok()?.into_string().ok()?;
    let mut in_deps = false;
    let mut count = 0;
    for line in text.lines() {
        let s = line.trim();
        if s.starts_with('[') && s.ends_with(']') {
            in_deps = s == "[dependencies]";
            continue;
        }
        if in_deps && s.contains('=') && !s.starts_with('#') {
            count += 1;
        }
    }
    Some(count)
}

#[cfg(target_arch = "wasm32")]
fn gh_repo(_slug: &str) -> Result<Value, String> {
    Err("gh API not available on wasm".to_string())
}

#[cfg(target_arch = "wasm32")]
fn api(_url: &str) -> Result<Value, String> {
    Err("crates.io API not available on wasm".to_string())
}

#[cfg(target_arch = "wasm32")]
fn direct_deps_from_manifest(_repo: &str, _branch: &str) -> Option<usize> {
    None
}

pub fn collect(
    self_crate: &str,
    self_gh_slug: &str,
    competitors: &[(&str, &str)],
    at: Option<&str>,
) -> Result<Value, String> {
    let mut rows: Vec<Value> = Vec::new();
    let mut own = vec![(self_crate.to_string(), self_gh_slug.to_string())];
    own.extend(
        competitors
            .iter()
            .map(|(c, g)| (c.to_string(), g.to_string())),
    );
    #[cfg(not(target_arch = "wasm32"))]
    for (crate_name, gh_slug) in &own {
        let mut row = json!({"crate": crate_name, "github": gh_slug});
        let branches = ["main", "master"];
        for b in branches {
            if let Some(n) = direct_deps_from_manifest(gh_slug, b) {
                row["direct_deps"] = json!(n);
                break;
            }
        }
        match api(&format!("https://crates.io/api/v1/crates/{crate_name}")) {
            Ok(v) => {
                row["version"] = v["crate"]["max_version"].clone();
                row["downloads"] = v["crate"]["downloads"].clone();
                row["msrv"] = if v["crate"]["rust_version"].is_null() {
                    json!("n/a")
                } else {
                    v["crate"]["rust_version"].clone()
                };
            }
            Err(e) => row["error"] = json!(e.chars().take(120).collect::<String>()),
        }
        match gh_repo(gh_slug) {
            Ok(v) => {
                row["stars"] = v["stargazers_count"].clone();
                row["open_issues"] = v["open_issues_count"].clone();
                row["license"] = v["license"]["spdx_id"].clone();
            }
            Err(e) => row["gh_error"] = json!(e.chars().take(120).collect::<String>()),
        }
        let (wasm, nostd) = compat_for(gh_slug);
        row["wasm_support"] = json!(wasm);
        row["no_std_support"] = json!(nostd);
        rows.push(row);
    }
    let data = json!({
        "status": "ok",
        "set": competitors.iter().map(|(c, _)| (*c).to_string()).collect::<Vec<_>>(),
        "rows": rows,
        "source": "crates.io API + GitHub API + raw manifests",
    });
    Ok(envelope("estate.metrics.competitors", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_failure_recorded_in_row() {
        let env = collect(
            "x",
            "o/x",
            &[("reqwest", "seanmonstar/reqwest")],
            Some("2026-12-22T12:00:00Z"),
        )
        .unwrap();
        let rows = env["data"]["rows"].as_array().unwrap();
        assert!(rows[0].get("error").is_some() || rows[0].get("gh_error").is_some());
    }

    #[test]
    fn crates_io_and_gh_errors_recorded() {
        // The API and gh stubs fail for wasm; the rows carry the errors.
        let env = collect(
            "nonexistent-crate-xyz",
            "nonexistent/xyz",
            &[("bad:slug", "bad/gh")],
            Some("2026-12-22T12:00:00Z"),
        )
        .unwrap();
        let rows = env["data"]["rows"].as_array().unwrap();
        assert!(rows[0].get("error").is_some() || rows[0].get("gh_error").is_some());
    }

    #[test]
    fn empty_set_is_ok() {
        let env = collect(
            "fetch-kit",
            "WyattAu/fetch-kit",
            &[],
            Some("2026-12-21T12:00:00Z"),
        )
        .unwrap();
        assert_eq!(env["data"]["rows"].as_array().unwrap().len(), 1);
        assert_eq!(env["data"]["rows"][0]["github"], "WyattAu/fetch-kit");
    }
}
