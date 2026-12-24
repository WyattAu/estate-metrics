//! Git-history collector: recency and activity.
//!
//! Parsers are pure (fixture-tested); the git invocations live in
//! `upstream`. A git failure degrades to an error envelope, never a
//! silent zero, so `collect all` stays robust on non-git dirs.

use metrics_core::envelope;
use serde_json::json;

use super::timeparse::parse_ts;

/// `git shortlog -sne` output -> contributor count.
pub fn count_contributors(shortlog: &str) -> usize {
    shortlog.lines().filter(|l| !l.trim().is_empty()).count()
}

/// `git log --format=%ct` epochs -> (last-commit age in days, commits
/// in the last 90 days). Age is -1 when there is no history.
pub fn activity(epochs: &[i64], now: i64) -> (i64, usize) {
    let last = epochs.iter().max().copied().unwrap_or(0);
    let age_days = if last == 0 {
        -1
    } else {
        (now - last).max(0) / 86_400
    };
    let commits = epochs.iter().filter(|t| now - *t <= 90 * 86_400).count();
    (age_days, commits)
}

pub fn collect(repo: &str, at: Option<&str>) -> serde_json::Value {
    let now = parse_ts(&metrics_core::now_iso(at)).unwrap_or(0);
    let log = crate::upstream::git(repo, &["log", "--format=%ct"]);
    match log {
        Err(e) => envelope(
            "estate.metrics.git",
            json!({"status": "error", "error": e.chars().take(200).collect::<String>()}),
            at,
        ),
        Ok(log) => {
            let epochs: Vec<i64> = log.lines().filter_map(|l| l.trim().parse().ok()).collect();
            let (age_days, commits_90d) = activity(&epochs, now);
            let contributors = crate::upstream::git(repo, &["shortlog", "-sne", "HEAD"])
                .map(|s| count_contributors(&s))
                .unwrap_or(0);
            let tags = crate::upstream::git(repo, &["tag"])
                .map(|s| s.lines().filter(|l| !l.trim().is_empty()).count())
                .unwrap_or(0);
            envelope(
                "estate.metrics.git",
                json!({
                    "status": "ok",
                    "last_commit_age_days": age_days,
                    "commits_90d": commits_90d,
                    "contributors": contributors,
                    "tags": tags,
                    "source": "git log/shortlog/tag",
                }),
                at,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contributors_and_empty() {
        assert_eq!(count_contributors("  1  solo <a@b>\n"), 1);
        assert_eq!(count_contributors("\n\n"), 0);
    }

    #[test]
    fn activity_window() {
        let now = 1_767_000_000;
        let epochs = [now - 10 * 86_400, now - 200 * 86_400];
        let (age, commits) = activity(&epochs, now);
        assert_eq!(age, 10);
        assert_eq!(commits, 1);
    }

    #[test]
    fn empty_history() {
        assert_eq!(activity(&[], 100), (-1, 0));
    }

    #[test]
    fn contributors_count() {
        assert_eq!(
            count_contributors("  5  Wyatt <a@b>\n  2  Other <c@d>\n"),
            2
        );
        assert_eq!(count_contributors(""), 0);
    }
}
