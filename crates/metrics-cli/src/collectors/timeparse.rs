//! Timestamp parsing for window arithmetic, built on the estate's
//! civil-date kit (no chrono, wasm-clean).

use civil_date::days_from_civil;

/// Parse `YYYY-MM-DDTHH:MM:SSZ` into epoch seconds.
pub fn parse_ts(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> { s.get(r)?.parse().ok() };
    let y = num(0..4)?;
    let m = num(5..7)?;
    let d = num(8..10)?;
    let h = num(11..13)?;
    let mi = num(14..16)?;
    let se = num(17..19)?;
    Some(days_from_civil(y, m as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + se)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_orders() {
        let a = parse_ts("2026-12-21T12:00:00Z").unwrap();
        let b = parse_ts("2026-12-20T12:00:00Z").unwrap();
        assert_eq!(a - b, 86_400);
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_ts("yesterday"), None);
    }
}
