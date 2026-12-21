//! `estate.data` v1 envelopes and timestamps.
//!
//! The timestamp is built from [`civil_date::civil_from_days`], the estate's
//! own civil-calendar kit, so this compiles on wasm with no clock crate.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

pub const FMT: &str = "estate.data";
pub const VER: u64 = 1;

/// RFC3339 UTC timestamp, or the injected value (tests pass a fixed one).
pub fn now_iso(fixed: Option<&str>) -> String {
    if let Some(at) = fixed {
        return at.to_string();
    }
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_date::civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// An `estate.data` v1 envelope for one metric family.
pub fn envelope(kind: &str, data: Value, at: Option<&str>) -> Value {
    json!({
        "fmt": FMT,
        "ver": VER,
        "kind": kind,
        "updated_at": now_iso(at),
        "data": data,
    })
}

/// Deterministic serialization: sorted keys, two-space indent, trailing newline.
pub fn to_pretty(env: &Value) -> String {
    let mut out = serde_json::to_string_pretty(env).expect("envelope serializes");
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_clock_is_verbatim() {
        assert_eq!(
            now_iso(Some("2026-12-21T12:00:00Z")),
            "2026-12-21T12:00:00Z"
        );
    }

    #[test]
    fn envelope_shape() {
        let env = envelope(
            "estate.metrics.test",
            json!({"a": 1}),
            Some("2026-12-21T12:00:00Z"),
        );
        assert_eq!(env["fmt"], "estate.data");
        assert_eq!(env["ver"], 1);
        assert_eq!(env["kind"], "estate.metrics.test");
        assert_eq!(env["updated_at"], "2026-12-21T12:00:00Z");
    }

    #[test]
    fn pretty_is_deterministic_and_sorted() {
        let a = envelope("k", json!({"z": 1, "a": 2}), Some("t"));
        let b = envelope("k", json!({"a": 2, "z": 1}), Some("t"));
        assert_eq!(to_pretty(&a), to_pretty(&b));
        assert!(to_pretty(&a).find("\"a\"").unwrap() < to_pretty(&a).find("\"z\"").unwrap());
    }
}
