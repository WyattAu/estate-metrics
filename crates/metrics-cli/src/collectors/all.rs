//! Merge the families into one snapshot envelope with flattened metric
//! rows. A failing family degrades to its own error envelope and never
//! blanks the others.

use std::process::Command;

use metrics_core::{envelope, Label, Metric, Unit};
use serde_json::{json, Value};

use super::{cargo, ci, security};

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
                row(
                    &mut rows,
                    "security.advisories.open",
                    d["advisories_open"].clone(),
                    Unit::Count,
                    Label::Measured,
                    "cargo audit",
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
    at: Option<&str>,
) -> Result<Value, String> {
    let cargo_env = cargo::collect(repo, crates, at)?;
    let ci_env = ci::collect_slug(slug, runs, at)?;
    let sec_env = security::collect_repo(repo, audit, at)?;
    let families = [
        ("cargo", &cargo_env),
        ("ci", &ci_env),
        ("security", &sec_env),
    ];
    let repo_name = std::path::Path::new(repo)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(repo);
    let data = json!({
        "repo": repo_name,
        "repo_slug": slug,
        "commit": git_commit(repo),
        "collected_at": metrics_core::now_iso(at),
        "families": {
            "cargo": cargo_env["data"].clone(),
            "ci": ci_env["data"].clone(),
            "security": sec_env["data"].clone(),
        },
        "metrics": metric_rows(&families),
    });
    Ok(envelope("estate.metrics.snapshot", data, at))
}
