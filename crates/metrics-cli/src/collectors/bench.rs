//! Criterion bench collector: parses existing `target/criterion` output,
//! never runs benches. A repo without bench output is `no-benches` (a
//! fact), not an error.
//!
//! Running the suites is the caller's job (CI job or operator):
//! `cargo bench --workspace -- --save-baseline collect`. This module
//! reads whatever the last run left behind.
//!
//! Criterion writes `samples.json` per benchmark per baseline:
//! `{"iters": [u64; N], "times": [f64; N]}` where `times[i]` is the
//! total wall time for `iters[i]` iterations. Per-iteration latency is
//! `times[i] / iters[i]`; percentiles are taken over that distribution
//! (upper-index method, nearest-rank on sorted samples).

use std::path::Path;

use metrics_core::envelope;
use serde_json::json;

/// Percentile summary for one benchmark, in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchPercentiles {
    pub name: String,
    pub samples: usize,
    pub p50_ms: f64,
    pub p90_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub p999_ms: f64,
    pub mean_ms: f64,
}

/// Nearest-rank percentile of a sorted slice.
fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((p / 100.0) * (sorted.len() as f64)).ceil() as usize;
    let idx = rank.min(sorted.len()) - 1;
    sorted[idx]
}

/// Compute percentiles from criterion samples.json data.
pub fn from_samples(iters: &[u64], times: &[f64]) -> Option<BenchPercentiles> {
    if iters.len() != times.len() || iters.is_empty() {
        return None;
    }
    let per_iter: Vec<f64> = iters
        .iter()
        .zip(times.iter())
        .filter(|(i, t)| **i > 0 && **t >= 0.0)
        .map(|(i, t)| t / *i as f64)
        .collect();
    if per_iter.is_empty() {
        return None;
    }
    let mut sorted = per_iter.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = sorted.len() as f64;
    let mean = sorted.iter().sum::<f64>() / n;
    // samples.json reports nanoseconds per iteration.
    let ns_to_ms = |v: f64| v / 1_000_000.0;
    Some(BenchPercentiles {
        name: String::new(),
        samples: sorted.len(),
        p50_ms: ns_to_ms(percentile(&sorted, 50.0)),
        p90_ms: ns_to_ms(percentile(&sorted, 90.0)),
        p95_ms: ns_to_ms(percentile(&sorted, 95.0)),
        p99_ms: ns_to_ms(percentile(&sorted, 99.0)),
        p999_ms: ns_to_ms(percentile(&sorted, 99.9)),
        mean_ms: ns_to_ms(mean),
    })
}

/// Slugify a criterion benchmark path (`group/function/value`) into a
/// metric-name-safe identifier: lowercase, dots as separators.
fn bench_slug(rel: &Path) -> String {
    rel.components()
        .filter_map(|c| c.as_os_str().to_str())
        .map(|s| s.to_lowercase().replace(['/', ' ', '_'], "-"))
        .collect::<Vec<_>>()
        .join(".")
}

/// Walk `target/criterion`, returning percentiles per benchmark from the
/// newest baseline found for each bench directory. When no criterion
/// output exists, fall back to `<repo>/.estate/bench/summary.json`
/// (committed by CI bench jobs so the daily ingest sees bench data
/// without a local build). Unknown or unreadable entries are skipped
/// silently (the fact of no data is the envelope).
pub fn collect(repo: &str, at: Option<&str>) -> serde_json::Value {
    let criterion = Path::new(repo).join("target").join("criterion");
    // One entry per bench: newest baseline wins (criterion writes both
    // `new/` and a named baseline like `collect/`).
    let mut newest: std::collections::BTreeMap<String, (std::time::SystemTime, BenchPercentiles)> =
        std::collections::BTreeMap::new();

    let mut stack = vec![criterion.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let entries: Vec<std::fs::DirEntry> = entries.flatten().collect();
        // A directory containing sample(s).json is a baseline dir for its
        // parent bench.
        let has_samples = entries.iter().any(|e| {
            e.file_name() == "samples.json" || e.file_name() == "sample.json"
        });
        if has_samples {
            if let Some(b) = parse_baseline(&dir, &criterion) {
                let mtime = ["sample.json", "samples.json"]
                    .iter()
                    .filter_map(|f| dir.join(f).metadata().ok())
                    .filter_map(|m| m.modified().ok())
                    .min()
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                match newest.get(&b.name) {
                    Some((t, _)) if *t >= mtime => {}
                    _ => {
                        newest.insert(b.name.clone(), (mtime, b));
                    }
                }
            }
            continue;
        }
        for entry in entries {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(entry.path());
            }
        }
    }
    let mut benches: Vec<BenchPercentiles> =
        newest.into_values().map(|(_, b)| b).collect();

    // CI fallback: .estate/bench/summary.json, same shape as the
    // envelope's benches array.
    if benches.is_empty() {
        let summary = Path::new(repo).join(".estate/bench/summary.json");
        if let Ok(raw) = std::fs::read_to_string(&summary) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                for b in v.as_array().cloned().unwrap_or_default() {
                    let get = |k: &str| b[k].as_f64().unwrap_or(0.0);
                    benches.push(BenchPercentiles {
                        name: b["name"].as_str().unwrap_or_default().to_string(),
                        samples: b["samples"].as_u64().unwrap_or(0) as usize,
                        p50_ms: get("p50_ms"),
                        p90_ms: get("p90_ms"),
                        p95_ms: get("p95_ms"),
                        p99_ms: get("p99_ms"),
                        p999_ms: get("p999_ms"),
                        mean_ms: get("mean_ms"),
                    });
                }
            }
        }
    }

    benches.sort_by(|a, b| a.name.cmp(&b.name));
    let source = if benches.is_empty() {
        "target/criterion (existing bench output)"
    } else {
        "criterion samples.json (nearest-rank percentiles over per-iteration latencies)"
    };
    if benches.is_empty() {
        return envelope(
            "estate.metrics.bench",
            json!({
                "status": "no-benches",
                "dir": criterion.display().to_string(),
                "source": source
            }),
            at,
        );
    }
    let bench_json: Vec<serde_json::Value> = benches
        .iter()
        .map(|b| {
            json!({
                "name": b.name,
                "samples": b.samples,
                "p50_ms": b.p50_ms,
                "p90_ms": b.p90_ms,
                "p95_ms": b.p95_ms,
                "p99_ms": b.p99_ms,
                "p999_ms": b.p999_ms,
                "mean_ms": b.mean_ms,
            })
        })
        .collect();
    envelope(
        "estate.metrics.bench",
        json!({
            "status": "ok",
            "benches": bench_json,
            "source": source
        }),
        at,
    )
}

/// Parse one baseline directory (`.../<bench>/<baseline>/`). Criterion
/// 0.4+ writes `sample.json`; older versions wrote `samples.json`. Both
/// hold `{"iters": [...], "times": [...]}` (flat, or nested arrays under
/// some sampling modes — flattened before use).
fn parse_baseline(dir: &Path, criterion_root: &Path) -> Option<BenchPercentiles> {
    let samples_path = ["sample.json", "samples.json"]
        .iter()
        .map(|f| dir.join(f))
        .find(|p| p.exists())?;
    let raw = std::fs::read_to_string(&samples_path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let flat = |key: &str| -> Vec<f64> {
        match &v[key] {
            serde_json::Value::Array(items) => items
                .iter()
                .flat_map(|x| match x {
                    serde_json::Value::Array(inner) => {
                        inner.iter().filter_map(|y| y.as_f64()).collect::<Vec<_>>()
                    }
                    _ => x.as_f64().into_iter().collect(),
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    let iters: Vec<u64> = flat("iters").iter().map(|f| *f as u64).collect();
    let times: Vec<f64> = flat("times");
    let mut b = from_samples(&iters, &times)?;
    // Bench name: path relative to criterion root, minus the baseline
    // segment. `fetch/parse/64/base` -> `fetch.parse.64`.
    let rel = dir.strip_prefix(criterion_root).ok()?;
    let mut parts: Vec<&std::ffi::OsStr> = rel.components().map(|c| c.as_os_str()).collect();
    parts.pop(); // drop baseline segment
    let name_path = parts
        .iter()
        .filter_map(|s| s.to_str())
        .collect::<Vec<_>>()
        .join("/");
    b.name = bench_slug(Path::new(&name_path));
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn percentiles_from_simple_distribution() {
        // 100 samples: per-iter == times[i] (iters all 1) in ns 1..=100.
        let iters: Vec<u64> = vec![1; 100];
        let times: Vec<f64> = (1..=100).map(|i| i as f64).collect();
        let b = from_samples(&iters, &times).expect("percentiles computed");
        assert_eq!(b.samples, 100);
        assert!((b.p50_ms - 50.0 / 1_000_000.0).abs() < 1e-12);
        assert!((b.p99_ms - 99.0 / 1_000_000.0).abs() < 1e-12);
        assert!(b.p999_ms >= b.p99_ms);
        assert!(b.mean_ms > 0.0);
    }

    #[test]
    fn iters_normalize_total_times() {
        // Same distribution as above but iters=10, times x10.
        let iters: Vec<u64> = vec![10; 100];
        let times: Vec<f64> = (1..=100).map(|i| (i as f64) * 10.0).collect();
        let b = from_samples(&iters, &times).expect("percentiles computed");
        let iters1: Vec<u64> = vec![1; 100];
        let times1: Vec<f64> = (1..=100).map(|i| i as f64).collect();
        let b1 = from_samples(&iters1, &times1).expect("percentiles computed");
        assert!((b.p50_ms - b1.p50_ms).abs() < 1e-15);
    }

    #[test]
    fn mismatched_lengths_returns_none() {
        assert!(from_samples(&[1, 2], &[1.0]).is_none());
        assert!(from_samples(&[], &[]).is_none());
    }

    #[test]
    fn no_criterion_dir_is_a_fact_not_an_error() {
        let v = collect("/nonexistent-repo-xyz", None);
        assert_eq!(v["data"]["status"], "no-benches");
        assert_eq!(v["fmt"], "estate.data");
    }

    #[test]
    fn parses_criterion_fixture_tree() {
        let tmp = std::env::temp_dir().join(format!("estate-bench-test-{}", std::process::id()));
        let base = tmp.join("target/criterion/fetch/parse/64/base");
        std::fs::create_dir_all(&base).expect("dirs created");
        std::fs::write(
            base.join("samples.json"),
            r#"{"iters":[1,1,1,1],"times":[1000.0,2000.0,3000.0,4000.0]}"#,
        )
        .expect("fixture written");
        let v = collect(tmp.to_str().expect("utf8 tmp"), None);
        let d: &Value = &v["data"];
        assert_eq!(d["status"], "ok");
        let benches = d["benches"].as_array().expect("benches array");
        assert_eq!(benches.len(), 1);
        assert_eq!(benches[0]["name"], "fetch.parse.64");
        assert_eq!(benches[0]["samples"], 4);
        let p50 = benches[0]["p50_ms"].as_f64().expect("numeric");
        // Nearest-rank p50 of [1000,2000,3000,4000] is the 2nd sample.
        assert!((p50 - 2000.0 / 1_000_000.0).abs() < 1e-12); // 2.0 us
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn ci_summary_json_fallback_when_no_criterion_output() {
        let tmp = std::env::temp_dir().join(format!("estate-bench-ci-{}", std::process::id()));
        let dir = tmp.join(".estate/bench");
        std::fs::create_dir_all(&dir).expect("dirs created");
        std::fs::write(
            dir.join("summary.json"),
            r#"[{"name":"fetch.parse","samples":42,"p50_ms":0.001,"p90_ms":0.002,"p95_ms":0.003,"p99_ms":0.004,"p999_ms":0.005,"mean_ms":0.0015}]"#,
        )
        .expect("fixture written");
        let v = collect(tmp.to_str().expect("utf8"), None);
        let d = &v["data"];
        assert_eq!(d["status"], "ok");
        assert_eq!(d["benches"][0]["name"], "fetch.parse");
        assert_eq!(d["benches"][0]["p99_ms"], 0.004);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn slug_is_metric_name_safe() {
        let p = Path::new("Fetch Group/parse_url big/64");
        assert_eq!(bench_slug(p), "fetch-group.parse-url-big.64");
    }
}
