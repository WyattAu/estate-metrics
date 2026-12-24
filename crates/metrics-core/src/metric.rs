//! Metric records: the only shape a rendered number can take.
//!
//! A [`Metric`] always carries an honesty label and a source. Missing
//! provenance is a construction error, not a runtime possibility.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The honesty label, mandatory on every metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Label {
    /// Direct observation, reproducible command.
    Measured,
    /// Observed on a percentage of traffic or runs; the rate is stated.
    Sampled,
    /// Compiled for the target, not executed (io-lanes rule).
    BuildOnly,
    /// Derived or extrapolated; the method is stated.
    Estimated,
}

impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Label::Measured => "measured",
            Label::Sampled => "sampled",
            Label::BuildOnly => "build-only",
            Label::Estimated => "estimated",
        };
        f.write_str(s)
    }
}

/// The unit of a metric value. A unit change requires a new metric name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    Count,
    Ratio,
    Seconds,
    Millis,
    Bytes,
    Text,
}

impl fmt::Display for Unit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Unit::Count => "count",
            Unit::Ratio => "ratio",
            Unit::Seconds => "seconds",
            Unit::Millis => "millis",
            Unit::Bytes => "bytes",
            Unit::Text => "text",
        };
        f.write_str(s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetricError {
    EmptyName,
    EmptySource,
    ValueUnitMismatch { unit: Unit },
}

impl fmt::Display for MetricError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MetricError::EmptyName => f.write_str("metric name is empty"),
            MetricError::EmptySource => {
                f.write_str("metric has no source (provenance is mandatory)")
            }
            MetricError::ValueUnitMismatch { unit } => {
                write!(f, "value does not match unit {unit}")
            }
        }
    }
}

impl std::error::Error for MetricError {}

/// One metric row: name, value, unit, honesty label, source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Metric {
    pub name: String,
    pub value: Value,
    pub unit: Unit,
    pub label: Label,
    pub source: String,
}

impl Metric {
    pub fn new(
        name: impl Into<String>,
        value: Value,
        unit: Unit,
        label: Label,
        source: impl Into<String>,
    ) -> Result<Self, MetricError> {
        let name = name.into();
        let source = source.into();
        if name.is_empty() {
            return Err(MetricError::EmptyName);
        }
        if source.is_empty() {
            return Err(MetricError::EmptySource);
        }
        let value_ok = match unit {
            Unit::Count | Unit::Seconds | Unit::Millis | Unit::Bytes => value.is_number(),
            Unit::Ratio => value.is_number(),
            Unit::Text => value.is_string(),
        };
        if !value_ok {
            return Err(MetricError::ValueUnitMismatch { unit });
        }
        Ok(Metric {
            name,
            value,
            unit,
            label,
            source,
        })
    }

    /// Human formatting for the README table. Must stay byte-identical
    /// to the Python pilot renderer: ratios as percent, counts with
    /// thousands separators.
    pub fn display_value(&self) -> String {
        match (&self.value, self.unit) {
            (Value::Number(n), Unit::Ratio) => {
                format!("{:.1} %", n.as_f64().unwrap_or(0.0) * 100.0)
            }
            (Value::Number(n), Unit::Count) => match n.as_u64() {
                Some(v) => group_thousands(v),
                None => n.to_string(),
            },
            (Value::Number(n), _) => n.to_string(),
            (Value::String(s), _) => s.clone(),
            (v, _) => v.to_string(),
        }
    }
}

fn group_thousands(v: u64) -> String {
    let digits = v.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_missing_source() {
        let err = Metric::new("x", json!(1), Unit::Count, Label::Measured, "");
        assert_eq!(err, Err(MetricError::EmptySource));
    }

    #[test]
    fn rejects_unit_mismatch() {
        let err = Metric::new("x", json!("text"), Unit::Count, Label::Measured, "src");
        assert_eq!(
            err,
            Err(MetricError::ValueUnitMismatch { unit: Unit::Count })
        );
    }

    #[test]
    fn ratio_renders_percent() {
        let m = Metric::new(
            "ci.pass_rate",
            json!(0.75),
            Unit::Ratio,
            Label::Measured,
            "gh",
        )
        .unwrap();
        assert_eq!(m.display_value(), "75.0 %");
    }

    #[test]
    fn display_values_by_unit() {
        let n = Metric::new("n", json!(42), Unit::Count, Label::Measured, "s").unwrap();
        assert_eq!(n.display_value(), "42");
        let t = Metric::new("t", json!("0.3.1"), Unit::Text, Label::Measured, "s").unwrap();
        assert_eq!(t.display_value(), "0.3.1");
        let ms = Metric::new("ms", json!(12.5), Unit::Millis, Label::Sampled, "s").unwrap();
        assert_eq!(ms.display_value(), "12.5");
    }

    #[test]
    fn errors_display_and_text_unit_mismatch() {
        assert_eq!(MetricError::EmptyName.to_string(), "metric name is empty");
        assert!(MetricError::EmptySource.to_string().contains("provenance"));
        let err = Metric::new("x", json!(1), Unit::Text, Label::Measured, "src");
        assert!(err.unwrap_err().to_string().contains("text"));
    }

    #[test]
    fn count_uses_thousands_separators() {
        let m = Metric::new("d", json!(2499), Unit::Count, Label::Measured, "s").unwrap();
        assert_eq!(m.display_value(), "2,499");
        let small = Metric::new("d", json!(42), Unit::Count, Label::Measured, "s").unwrap();
        assert_eq!(small.display_value(), "42");
        let big = Metric::new("d", json!(1234567), Unit::Count, Label::Measured, "s").unwrap();
        assert_eq!(big.display_value(), "1,234,567");
    }

    #[test]
    fn label_display_all_variants() {
        assert_eq!(Label::Measured.to_string(), "measured");
        assert_eq!(Label::Sampled.to_string(), "sampled");
        assert_eq!(Label::BuildOnly.to_string(), "build-only");
        assert_eq!(Label::Estimated.to_string(), "estimated");
    }

    #[test]
    fn unit_display_all_variants() {
        assert_eq!(Unit::Count.to_string(), "count");
        assert_eq!(Unit::Ratio.to_string(), "ratio");
        assert_eq!(Unit::Seconds.to_string(), "seconds");
        assert_eq!(Unit::Millis.to_string(), "millis");
        assert_eq!(Unit::Bytes.to_string(), "bytes");
        assert_eq!(Unit::Text.to_string(), "text");
    }

    #[test]
    fn empty_name_rejected() {
        let err = Metric::new("", json!(1), Unit::Count, Label::Measured, "src");
        assert_eq!(err, Err(MetricError::EmptyName));
    }

    #[test]
    fn metric_serializes_with_provenance() {
        let m = Metric::new(
            "cargo.downloads",
            json!(2558),
            Unit::Count,
            Label::Measured,
            "https://crates.io",
        )
        .unwrap();
        let j = serde_json::to_value(&m).unwrap();
        assert_eq!(j["name"], "cargo.downloads");
        assert_eq!(j["value"], 2558);
        assert_eq!(j["unit"], "count");
        assert_eq!(j["label"], "measured");
        assert_eq!(j["source"], "https://crates.io");
    }

    #[test]
    fn label_kebab_case_roundtrip() {
        let m = Metric::new("x", json!(1), Unit::Count, Label::BuildOnly, "s").unwrap();
        let j = serde_json::to_value(&m).unwrap();
        assert_eq!(j["label"], "build-only");
        let back: Metric = serde_json::from_value(j).unwrap();
        assert_eq!(back, m);
    }
}
