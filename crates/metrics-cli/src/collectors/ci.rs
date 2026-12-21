//! CI collector: pass rate over a window plus the last failure.

use std::process::Command;

use metrics_core::envelope;
use serde_json::{json, Value};

use super::timeparse::parse_ts;

/// Shell out to gh for the last 60 workflow runs (native only).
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

pub fn collect(slug: &str, runs: &[Value], window_days: i64, at: Option<&str>) -> Value {
    let now = parse_ts(&metrics_core::now_iso(at)).unwrap_or(0);
    let cutoff = now - window_days * 86_400;
    let mut done: Vec<(i64, &Value)> = runs
        .iter()
        .filter(|r| {
            let c = r["conclusion"].as_str().unwrap_or("");
            !matches!(c, "" | "in_progress" | "queued" | "null")
        })
        .filter_map(|r| {
            let ts = parse_ts(r["createdAt"].as_str()?)?;
            (ts >= cutoff).then_some((ts, r))
        })
        .collect();
    done.sort_by_key(|e| std::cmp::Reverse(e.0));
    let total = done.len();
    let success = done
        .iter()
        .filter(|(_, r)| r["conclusion"] == "success")
        .count();
    let last_failure = done
        .iter()
        .find(|(_, r)| r["conclusion"] == "failure")
        .map(|(ts, r)| {
            let (y, m, d) = civil_date::civil_from_days(ts.div_euclid(86_400));
            let rem = ts.rem_euclid(86_400);
            json!({
                "workflow": r["workflowName"].as_str().unwrap_or(""),
                "at": format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60),
            })
        });
    let pass_rate = if total == 0 {
        Value::Null
    } else {
        json!(((success as f64 / total as f64) * 1000.0).round() / 1000.0)
    };
    let data = json!({
        "status": "ok",
        "repo": slug,
        "window_days": window_days,
        "runs_completed": total,
        "runs_success": success,
        "pass_rate": pass_rate,
        "last_failure": last_failure,
        "source": format!("https://github.com/{slug}/actions"),
    });
    envelope("estate.metrics.ci", data, at)
}

pub fn collect_slug(slug: &str, runs: Option<Value>, at: Option<&str>) -> Result<Value, String> {
    let list = match runs {
        Some(v) => v.as_array().cloned().unwrap_or_default(),
        None => gh_runs(slug)?,
    };
    Ok(collect(slug, &list, 30, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_and_pass_rate() {
        let runs: Vec<Value> =
            serde_json::from_str(include_str!("../../../../fixtures/gh_runs.json")).unwrap();
        let env = collect("WyattAu/fixture", &runs, 30, Some("2026-12-21T12:00:00Z"));
        let d = &env["data"];
        assert_eq!(d["runs_completed"], 4);
        assert_eq!(d["runs_success"], 3);
        assert_eq!(d["pass_rate"], 0.75);
        assert_eq!(d["last_failure"]["workflow"], "ci.yml");
        assert_eq!(d["last_failure"]["at"], "2026-12-15T09:30:00Z");
    }

    #[test]
    fn no_runs_is_null_not_zero() {
        let env = collect("WyattAu/fixture", &[], 30, Some("2026-12-21T12:00:00Z"));
        assert_eq!(env["data"]["pass_rate"], Value::Null);
        assert_eq!(env["data"]["last_failure"], Value::Null);
    }
}
