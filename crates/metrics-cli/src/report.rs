//! Estate report: markdown summary of every repo's latest metrics from
//! the read API. Pure render function + IO fetch, fixture-testable.
//!
//! The report is the "reports" indicator surface: one table per estate
//! covering security (advisories, secrets), health (CI pass rate),
//! scale (lines, deps, downloads), and surface (unsafe, unwraps).

use std::collections::BTreeMap;

use serde_json::Value;

const UA: &str = "estate-metrics/0.1 (https://wyattau.com)";

/// One latest-metric row: metric name, numeric value (if numeric), text
/// value (if textual), and the collection timestamp.
pub type Row = (String, Option<f64>, Option<String>, String);

/// Fetch every repo's latest metrics. BTreeMap for deterministic output.
pub fn fetch_all(api: &str) -> Result<BTreeMap<String, Vec<Row>>, String> {
    let agent = ureq::AgentBuilder::new().user_agent(UA).build();
    let repos_res = agent
        .get(&format!("{api}/repos"))
        .call()
        .map_err(|e| format!("{api}/repos: {e}"))?;
    let repos: Value = repos_res
        .into_json()
        .map_err(|e| format!("{api}/repos: {e}"))?;
    let names: Vec<String> = repos["repos"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| r.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut map = BTreeMap::new();
    for name in names {
        if name.is_empty() || name == "." {
            continue;
        }
        let url = format!("{api}/repos/{name}");
        let res = match agent.get(&url).call() {
            Ok(r) => r,
            Err(e) => {
                // A repo row without detail rows is an orphan; skip it
                // rather than failing the whole report.
                eprintln!("report: {url}: {e}");
                continue;
            }
        };
        let body: Value = res.into_json().map_err(|e| format!("{url}: {e}"))?;
        let rows: Vec<Row> = body["metrics"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|m| {
                        (
                            m["metric"].as_str().unwrap_or_default().to_string(),
                            m["value_num"].as_f64(),
                            m["value_text"]
                                .as_str()
                                .map(|s| s.to_string())
                                .filter(|s| !s.is_empty()),
                            m["collected_at"].as_str().unwrap_or_default().to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        map.insert(name, rows);
    }
    Ok(map)
}

fn metric_num(rows: &[Row], name: &str) -> Option<f64> {
    rows.iter()
        .find(|(m, _, _, _)| m == name)
        .and_then(|(_, v, _, _)| *v)
}

/// Render the estate report. Column order: identity, security, health,
/// scale, surface. Missing metrics render as "-".
pub fn render(map: &BTreeMap<String, Vec<Row>>) -> String {
    let mut s = String::new();
    s.push_str("# Estate metrics report\n\n");
    s.push_str("Latest collected metrics per repository, from the estate warehouse.\n\n");
    s.push_str("| Repo | Vulns | Warnings | Secrets | CI pass | Downloads | Lines | Lock deps | Unsafe | Unwraps | TODO | Open issues | Updated |\n");
    s.push_str("|---|---|---|---|---|---|---|---|---|---|---|---|---|\n");
    let mut updated = String::new();
    for (repo, rows) in map {
        let advisories = metric_num(rows, "security.vulns");
        let warnings = metric_num(rows, "security.warnings");
        let secrets = metric_num(rows, "security.secrets_found");
        let ci_pass = metric_num(rows, "ci.pass_rate.30d");
        let downloads = metric_num(rows, "cargo.downloads");
        let lines = metric_num(rows, "code.lines");
        let deps = metric_num(rows, "graph.lock_packages");
        let unsafe_ = metric_num(rows, "code.unsafe_blocks");
        let unwraps = metric_num(rows, "code.unwraps");
        let todo = metric_num(rows, "progress.todo");
        let issues = metric_num(rows, "progress.open_issues");
        let cell = |v: Option<f64>, pct: bool| match v {
            Some(n) if pct => format!("{:.1}%", n * 100.0),
            Some(n) => format!("{n:.0}"),
            None => "-".to_string(),
        };
        updated = rows
            .first()
            .map(|(_, _, _, ts)| ts[..10.min(ts.len())].to_string())
            .unwrap_or_default();
        s.push_str(&format!(
            "| {repo} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {updated} |\n",
            cell(advisories, false),
            cell(warnings, false),
            cell(secrets, false),
            cell(ci_pass, true),
            cell(downloads, false),
            cell(lines, false),
            cell(deps, false),
            cell(unsafe_, false),
            cell(unwraps, false),
            cell(todo, false),
            cell(issues, false),
        ));
    }
    if !updated.is_empty() {
        s.push_str(&format!(
            "\n*Generated from the estate warehouse; last collection {updated}.*\n"
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> BTreeMap<String, Vec<Row>> {
        let mut m = BTreeMap::new();
        m.insert(
            "fetch-kit".to_string(),
            vec![
                (
                    "security.vulns".to_string(),
                    Some(0.0),
                    None,
                    "2026-12-27T01:00:00Z".to_string(),
                ),
                (
                    "security.warnings".to_string(),
                    Some(2.0),
                    None,
                    "2026-12-27T01:00:00Z".to_string(),
                ),
                (
                    "ci.pass_rate.30d".to_string(),
                    Some(0.6),
                    None,
                    "2026-12-27T01:00:00Z".to_string(),
                ),
                (
                    "code.unsafe_blocks".to_string(),
                    Some(1.0),
                    None,
                    "2026-12-27T01:00:00Z".to_string(),
                ),
                (
                    "cargo.downloads".to_string(),
                    Some(2558.0),
                    None,
                    "2026-12-27T01:00:00Z".to_string(),
                ),
                (
                    "code.msrv".to_string(),
                    None,
                    Some("1.85.0".to_string()),
                    "2026-12-27T01:00:00Z".to_string(),
                ),
            ],
        );
        m
    }

    #[test]
    fn renders_all_columns_and_marks_missing() {
        let md = render(&fixture());
        assert!(md.contains("| fetch-kit | 0 | 2 | - | 60.0% | 2558 |"));
        assert!(md.contains("Vulns"));
        assert!(md.contains("Warnings"));
        assert!(md.contains("last collection 2026-12-27"));
    }

    #[test]
    fn empty_map_renders_header_only() {
        let md = render(&BTreeMap::new());
        assert!(md.contains("# Estate metrics report"));
        assert!(!md.contains("last collection"));
    }
}
