//! Ingest: turn a snapshot envelope into refreshable warehouse SQL.
//!
//! Pure function plus a CLI surface: `estate-metrics ship --snapshot S`
//! prints the SQL; pipe it into `wrangler d1 execute --remote` (or any
//! SQLite client, the statements are ANSI-ish). Upsert on the natural
//! keys: replaying an envelope is always safe (one row per natural key),
//! and a re-collection of the same commit refreshes the collected_at and
//! the metric values in place - the snapshot freshness pulse the
//! warehouse-freshness watchdog measures. The history stays one point
//! per (repo, commit): the trends track commits, not runs.

use metrics_core::render::Snapshot;
use serde_json::Value;

fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Escape-free SQL generation for one snapshot envelope.
pub fn snapshot_sql(env: &Value) -> Result<String, String> {
    let snap = Snapshot::from_envelope(env).map_err(|e| format!("invalid snapshot: {e}"))?;
    let commit = if snap.commit.is_empty() {
        "unknown"
    } else {
        &snap.commit
    };
    let mut out = Vec::new();
    out.push(format!(
        "insert or ignore into repos(name) values ({});",
        q(&snap.repo)
    ));
    // Upsert, not ignore: a re-collection of an unchanged commit refreshes
    // the snapshot's collected_at (the freshness pulse the watchdog
    // measures), keeping the same snapshot_id so the metric rows stay
    // linked. The history remains one point per (repo, commit).
    out.push(format!(
        "insert into snapshots(repo_id, commit_sha, collected_at) select id, {}, {} from repos where name = {} \
on conflict(repo_id, commit_sha) do update set collected_at = excluded.collected_at;",
        q(commit),
        q(&snap.collected_at),
        q(&snap.repo)
    ));
    for m in &snap.metrics {
        let (num, text) = match &m.value {
            Value::Number(n) => (n.to_string(), "null".to_string()),
            Value::String(s) => ("null".to_string(), q(s)),
            other => ("null".to_string(), q(&other.to_string())),
        };
        // Upsert on the (snapshot_id, name) primary key: a re-collection
        // refreshes the values in place (the snapshot's collected_at
        // already carries the freshness).
        out.push(format!(
            "insert into metrics(snapshot_id, name, value_num, value_text, unit, label, source_url) \
select s.id, {name}, {num}, {text}, {unit}, {label}, {src} from snapshots s join repos r on r.id = s.repo_id \
where r.name = {repo} and s.commit_sha = {commit} \
on conflict(snapshot_id, name) do update set value_num = excluded.value_num, value_text = excluded.value_text, \
unit = excluded.unit, label = excluded.label, source_url = excluded.source_url;",
            name = q(&m.name),
            unit = q(&m.unit.to_string()),
            label = q(&m.label.to_string()),
            src = q(&m.source),
            repo = q(&snap.repo),
            commit = q(commit),
        ));
    }
    Ok(out.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn env() -> Value {
        json!({
            "fmt": "estate.data", "ver": 1, "kind": "estate.metrics.snapshot",
            "updated_at": "2026-12-21T12:00:00Z",
            "data": {
                "repo": "fetch-kit", "repo_slug": "WyattAu/fetch-kit",
                "commit": "89bf496", "collected_at": "2026-12-21T12:00:00Z",
                "families": {},
                "metrics": [
                    {"name": "cargo.downloads", "value": 2499, "unit": "count", "label": "measured", "source": "https://crates.io/crates/fetch-kit"},
                    {"name": "code.msrv", "value": "1.85", "unit": "text", "label": "measured", "source": "Cargo.toml"}
                ]
            }
        })
    }

    #[test]
    fn emits_idempotent_sql_with_types() {
        let sql = snapshot_sql(&env()).unwrap();
        assert!(sql.contains("insert or ignore into repos(name) values ('fetch-kit');"));
        assert!(sql.contains("'89bf496', '2026-12-21T12:00:00Z'"));
        assert!(sql.contains("'cargo.downloads', 2499, null"));
        assert!(sql.contains("'code.msrv', null, '1.85'"));
        assert_eq!(sql, snapshot_sql(&env()).unwrap());
    }

    #[test]
    fn quotes_are_escaped() {
        let mut e = env();
        e["data"]["metrics"][1]["value"] = json!("it's");
        let sql = snapshot_sql(&e).unwrap();
        assert!(sql.contains("'it''s'"));
    }

    #[test]
    fn invalid_snapshot_is_an_error() {
        assert!(snapshot_sql(&json!({"data": {"repo": 1}})).is_err());
    }
}
