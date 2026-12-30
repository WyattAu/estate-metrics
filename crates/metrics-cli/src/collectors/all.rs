//! Merge the families into one snapshot envelope with flattened metric
//! rows. A failing family degrades to its own error envelope and never
//! blanks the others.

use std::process::Command;

use metrics_core::{envelope, Label, Metric, Unit};
use serde_json::{json, Value};

use super::{
    bench, cargo, ci, code, docs, git, graph, platform, progress, secrets, security, size,
};

#[cfg(not(target_arch = "wasm32"))]
fn fetch_history(api: &str, repo: &str, metric: &str) -> Result<Vec<(String, f64)>, String> {
    let agent = ureq::AgentBuilder::new()
        .user_agent("estate-metrics/0.1 (https://wyattau.com)")
        .build();
    let url = format!("{api}/repos/{repo}/history?metric={metric}");
    let res = agent.get(&url).call().map_err(|e| format!("{url}: {e}"))?;
    let body: Value = res.into_json().map_err(|e| format!("{url}: {e}"))?;
    let mut points = Vec::new();
    for h in body["history"].as_array().cloned().unwrap_or_default() {
        if let Some(v) = h["value_num"].as_f64() {
            if let Some(ts) = h["collected_at"].as_str() {
                points.push((ts.to_string(), v));
            }
        }
    }
    Ok(points)
}

#[cfg(target_arch = "wasm32")]
fn fetch_history(_api: &str, _repo: &str, _metric: &str) -> Result<Vec<(String, f64)>, String> {
    Err("history fetch not available on wasm".to_string())
}

/// Read every `.rs` file under the repo (excluding target, node_modules,
/// .git) as strings for marker/LOC scans. Bounded per-file read; skip
/// unreadable files silently.
fn collect_rs_sources(repo: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(repo)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                if name == "target" || name == "node_modules" || name == ".git" {
                    continue;
                }
                stack.push(path);
            } else if name.ends_with(".rs") {
                if let Ok(body) = std::fs::read_to_string(&path) {
                    out.push(body);
                }
            }
        }
    }
    out
}

fn git_commit(repo: &str) -> String {
    Command::new("git")
        .args(["-C", repo, "rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn row(rows: &mut Vec<Value>, name: &str, value: Value, unit: Unit, label: Label, source: &str) {
    if let Ok(m) = Metric::new(name, value, unit, label, source) {
        rows.push(serde_json::to_value(m).expect("metric serializes"));
    }
}

fn metric_rows(families: &[(&str, &Value)]) -> Vec<Value> {
    let mut rows = Vec::new();
    for (name, env) in families {
        let d = &env["data"];
        if d["status"] != "ok" {
            continue;
        }
        match *name {
            "cargo" => {
                let src = d["source"].as_str().unwrap_or("crates.io");
                row(
                    &mut rows,
                    "cargo.version.published",
                    d["version_published"].clone(),
                    Unit::Text,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "cargo.downloads",
                    d["downloads"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "workspace.crate_count",
                    d["workspace_crates"].clone(),
                    Unit::Count,
                    Label::Measured,
                    "cargo metadata",
                );
            }
            "ci" => {
                if !d["pass_rate"].is_null() {
                    let src = d["source"].as_str().unwrap_or("gh actions");
                    row(
                        &mut rows,
                        "ci.pass_rate.30d",
                        d["pass_rate"].clone(),
                        Unit::Ratio,
                        Label::Measured,
                        src,
                    );
                    row(
                        &mut rows,
                        "ci.runs_completed.30d",
                        d["runs_completed"].clone(),
                        Unit::Count,
                        Label::Measured,
                        src,
                    );
                }
            }
            "security" => {
                let src = d["source"].as_str().unwrap_or("cargo audit");
                row(
                    &mut rows,
                    "security.advisories.open",
                    d["advisories_open"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                if let Some(v) = d["vulns"].as_u64() {
                    row(
                        &mut rows,
                        "security.vulns",
                        json!(v),
                        Unit::Count,
                        Label::Measured,
                        src,
                    );
                }
                if let Some(w) = d["warnings"].as_u64() {
                    row(
                        &mut rows,
                        "security.warnings",
                        json!(w),
                        Unit::Count,
                        Label::Measured,
                        src,
                    );
                }
            }
            "bench" => {
                let src = d["source"].as_str().unwrap_or("cargo criterion");
                for b in d["benches"].as_array().cloned().unwrap_or_default() {
                    let name = b["name"].as_str().unwrap_or_default().to_string();
                    if name.is_empty() {
                        continue;
                    }
                    for (p, key) in [("p50", "p50_ms"), ("p95", "p95_ms"), ("p99", "p99_ms")] {
                        if let Some(v) = b[key].as_f64() {
                            row(
                                &mut rows,
                                &format!("bench.{name}.{p}"),
                                json!(v),
                                Unit::Millis,
                                Label::Measured,
                                src,
                            );
                        }
                    }
                }
            }
            "code" => {
                let src = d["source"].as_str().unwrap_or("source scan");
                row(
                    &mut rows,
                    "code.lines",
                    d["lines"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "code.files",
                    d["files"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "code.unsafe_blocks",
                    d["unsafe_blocks"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "code.unwraps",
                    d["unwrap_expect"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                if let Some(msrv) = d["msrv"].as_str() {
                    row(
                        &mut rows,
                        "code.msrv",
                        json!(msrv),
                        Unit::Text,
                        Label::Measured,
                        "Cargo.toml",
                    );
                }
            }
            "graph" if d["status"] == "ok" => {
                let src = d["source"].as_str().unwrap_or("Cargo.lock");
                row(
                    &mut rows,
                    "graph.lock_packages",
                    d["lock_packages"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "graph.deps_direct",
                    d["deps_direct"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "graph.duplicate_crates",
                    d["duplicate_crates"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
            }
            "size" if d["status"] == "ok" => {
                let src = d["source"].as_str().unwrap_or("artifact stat");
                row(
                    &mut rows,
                    "size.artifacts",
                    d["artifacts"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "size.total_bytes",
                    d["total_bytes"].clone(),
                    Unit::Bytes,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "size.largest_bytes",
                    d["largest_bytes"].clone(),
                    Unit::Bytes,
                    Label::Measured,
                    src,
                );
            }
            "progress" => {
                let src = d["source"].as_str().unwrap_or("source scan");
                row(
                    &mut rows,
                    "progress.todo",
                    d["todo"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                row(
                    &mut rows,
                    "progress.fixme",
                    d["fixme"].clone(),
                    Unit::Count,
                    Label::Measured,
                    src,
                );
                if !d["open_issues"].is_null() {
                    row(
                        &mut rows,
                        "progress.open_issues",
                        d["open_issues"].clone(),
                        Unit::Count,
                        Label::Measured,
                        "GitHub open issues+PRs",
                    );
                }
            }
            "secrets" if d["status"] == "ok" => {
                row(
                    &mut rows,
                    "security.secrets_found",
                    d["findings"].clone(),
                    Unit::Count,
                    Label::Measured,
                    "gitleaks detect",
                );
            }
            _ => {}
        }
    }
    rows
}

#[allow(clippy::too_many_arguments)]
pub fn collect(
    repo: &str,
    slug: &str,
    crates: Option<Value>,
    runs: Option<Value>,
    audit: Option<Value>,
    artifacts: Option<&str>,
    competitors: &[(&str, &str)],
    history_api: Option<&str>,
    at: Option<&str>,
) -> Result<Value, String> {
    let cargo_env = cargo::collect(repo, crates, at)?;
    let ci_env = ci::collect_slug(slug, runs, at)?;
    let sec_env = security::collect_repo(repo, audit, at)?;
    let code_env = code::collect(repo, at)?;
    let platform_env = platform::collect(repo, at)?;
    let competitors_env = super::competitors::collect(
        slug.split('/').next_back().unwrap_or(slug),
        slug,
        competitors,
        at,
    )?;
    let docs_env = docs::collect(repo, at);
    let git_env = git::collect(repo, at);
    let graph_env = graph::collect(repo, at)?;
    let size_env = size::collect(repo, artifacts, at);
    let bench_env = bench::collect(repo, at);
    let progress_env = {
        let sources = collect_rs_sources(repo);
        let name = slug.split('/').next_back().unwrap_or(slug);
        let issues = if std::env::var("ESTATE_SKIP_GH").is_ok() {
            None
        } else {
            super::super::upstream::gh_open_issues(slug)
                .or_else(|| super::super::upstream::gh_open_issues(&format!("WyattAu/{name}")))
        };
        progress::collect(repo, issues, &sources, at)
    };
    let secrets_env = secrets::collect(repo, at);
    let families = [
        ("cargo", &cargo_env),
        ("ci", &ci_env),
        ("security", &sec_env),
        ("code", &code_env),
        ("platform", &platform_env),
        ("competitors", &competitors_env),
        ("docs", &docs_env),
        ("git", &git_env),
        ("graph", &graph_env),
        ("size", &size_env),
        ("bench", &bench_env),
        ("progress", &progress_env),
        ("secrets", &secrets_env),
    ];
    let repo_name = std::path::Path::new(repo)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(repo);
    // Trend history per numeric metric (from the warehouse): the README
    // block renders Mermaid charts from these series. Needs >= 3 points
    // to be worth charting; the renderer enforces that.
    let mut history = serde_json::Map::new();
    if let Some(api) = history_api {
        for m in &metric_rows(&families) {
            let name = m["name"].as_str().unwrap_or("");
            if name.is_empty() || m["unit"] == "text" {
                continue;
            }
            match fetch_history(api, repo_name, name) {
                Ok(points) if points.len() >= 2 => {
                    history.insert(
                        name.to_string(),
                        serde_json::to_value(
                            points
                                .iter()
                                .map(|(ts, v)| json!({"ts": ts, "value": v}))
                                .collect::<Vec<_>>(),
                        )
                        .unwrap_or_default(),
                    );
                }
                _ => {}
            }
        }
    }
    let data = json!({
        "repo": repo_name,
        "repo_slug": slug,
        "commit": git_commit(repo),
        "collected_at": metrics_core::now_iso(at),
        "history": history,
        "families": {
            "cargo": cargo_env.clone(),
            "ci": ci_env.clone(),
            "security": sec_env.clone(),
            "code": code_env.clone(),
            "platform": platform_env.clone(),
            "competitors": competitors_env.clone(),
            "docs": docs_env.clone(),
            "git": git_env.clone(),
            "graph": graph_env.clone(),
            "size": size_env.clone(),
            "bench": bench_env.clone(),
            "progress": progress_env.clone(),
            "secrets": secrets_env.clone(),
        },
        "metrics": metric_rows(&families),
    });
    Ok(envelope("estate.metrics.snapshot", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_merges_families_with_fixtures() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo");
        let crates: Value =
            serde_json::from_str(include_str!("../../../../fixtures/crates_io.json")).unwrap();
        let runs: Value =
            serde_json::from_str(include_str!("../../../../fixtures/gh_runs.json")).unwrap();
        let audit: Value =
            serde_json::from_str(include_str!("../../../../fixtures/audit.json")).unwrap();
        let env = collect(
            repo,
            "WyattAu/fixture",
            Some(crates),
            Some(runs),
            Some(audit),
            Some(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/artifacts"
            )),
            &[("reqwest", "seanmonstar/reqwest")],
            None,
            Some("2026-12-21T12:00:00Z"),
        )
        .unwrap();
        assert_eq!(env["kind"], "estate.metrics.snapshot");
        assert_eq!(env["data"]["collected_at"], "2026-12-21T12:00:00Z");
        let names: Vec<&str> = env["data"]["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["name"].as_str().unwrap())
            .collect();
        assert!(names.contains(&"cargo.downloads"));
        assert!(names.contains(&"ci.pass_rate.30d"));
        assert!(names.contains(&"security.advisories.open"));
    }

    #[test]
    fn error_family_is_skipped_not_blanked() {
        let cargo_env = json!({"data": {"status": "error", "error": "boom"}});
        let ci_env = json!({"data": {"status": "ok", "pass_rate": 0.5, "runs_completed": 2, "source": "gh"}});
        let rows = metric_rows(&[("cargo", &cargo_env), ("ci", &ci_env)]);
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .all(|r| r["name"].as_str().unwrap().starts_with("ci.")));
    }
}
