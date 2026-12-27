//! Progress collector: markers of unfinished work and the size of the
//! safety net. Pure function of (repo state, upstream issue count).
//!
//! Metrics: TODO/FIXME/HACK marker counts, `#[cfg(test)]` module count
//! (inline safety net), and the repo's open issue+PR count from GitHub.
//! Marker counts include test code (stated in the source string) because
//! the honest number is the raw one; narrowing is a later refinement.

use metrics_core::envelope;
use serde_json::json;

/// Count work markers in Rust source. `scan_fn` supplies the file
/// contents so tests can inject fixtures.
pub fn count_markers<F>(sources: F) -> (usize, usize, usize)
where
    F: Fn() -> Vec<String>,
{
    let (mut todo, mut fixme, mut hack) = (0, 0, 0);
    for code in sources() {
        for (marker, count) in [
            ("TODO", &mut todo),
            ("FIXME", &mut fixme),
            ("HACK", &mut hack),
        ] {
            *count += count_marker(&code, marker);
        }
    }
    (todo, fixme, hack)
}

/// Whole-word marker count ("TODO" not "TODOS", "AUTODOC" not "TODO").
fn count_marker(code: &str, marker: &str) -> usize {
    code.split(|c: char| !c.is_ascii_uppercase() && !c.is_ascii_lowercase() && c != '_')
        .filter(|w| *w == marker)
        .count()
}

/// Collect progress metrics for a repo. `open_issues` comes from the
/// caller (GitHub); None degrades to absent, not zero.
pub fn collect(
    repo: &str,
    open_issues: Option<usize>,
    sources: &[String],
    at: Option<&str>,
) -> serde_json::Value {
    let scan = super::code::scan(repo);
    let (todo, fixme, hack) = count_markers(|| sources.to_vec());
    envelope(
        "estate.metrics.progress",
        json!({
            "status": "ok",
            "todo": todo,
            "fixme": fixme,
            "hack": hack,
            "open_issues": open_issues,
            "lines": scan.lines,
            "files": scan.files,
            "source": "source scan (raw word counts incl. tests) + GitHub open issues+PRs"
        }),
        at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_count_whole_words_only() {
        let code = "// TODO fix\n// FIXME later\n// HACK\nlet todos = 1; // TODOS".to_string();
        let (todo, fixme, hack) = count_markers(|| vec![code.clone()]);
        assert_eq!(todo, 1); // TODOS and todos do not count
        assert_eq!(fixme, 1);
        assert_eq!(hack, 1);
    }

    #[test]
    fn empty_sources_zero_counts() {
        let (todo, fixme, hack) = count_markers(Vec::new);
        assert_eq!((todo, fixme, hack), (0, 0, 0));
    }

    #[test]
    fn envelope_carries_absent_issues_as_null() {
        let v = collect("/nonexistent", None, &[], None);
        assert_eq!(v["data"]["status"], "ok");
        assert!(v["data"]["open_issues"].is_null());
        assert_eq!(v["fmt"], "estate.data");
    }
}
