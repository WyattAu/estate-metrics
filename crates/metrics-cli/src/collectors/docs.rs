//! Documentation collector: registered docs (doc-format v1 front
//! matter) in the repo, counted by kind and status.
//!
//! The parser is a strict YAML subset (scalars only); it never executes
//! anything. Unregistered Markdown is counted, never silently ignored.

use std::collections::BTreeMap;
use std::path::Path;

use metrics_core::envelope;
use serde_json::json;

/// Parse a leading `---` front matter block; returns key/value pairs.
pub fn parse_front_matter(text: &str) -> Option<BTreeMap<String, String>> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let mut meta = BTreeMap::new();
    for line in lines {
        if line.trim() == "---" {
            return Some(meta);
        }
        if let Some((k, v)) = line.split_once(':') {
            meta.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn walk_md(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if matches!(name.as_ref(), "target" | ".git" | "node_modules" | "dist") {
                continue;
            }
            walk_md(&path, out);
        } else if name.ends_with(".md") {
            out.push(path);
        }
    }
}

pub struct DocsScan {
    pub registered: usize,
    pub unregistered: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub by_status: BTreeMap<String, usize>,
}

pub fn scan(repo: &str) -> DocsScan {
    let mut files = Vec::new();
    walk_md(Path::new(repo), &mut files);
    let mut s = DocsScan {
        registered: 0,
        unregistered: 0,
        by_kind: BTreeMap::new(),
        by_status: BTreeMap::new(),
    };
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        match parse_front_matter(&text) {
            Some(meta) if meta.contains_key("id") => {
                s.registered += 1;
                if let Some(k) = meta.get("kind") {
                    *s.by_kind.entry(k.clone()).or_insert(0) += 1;
                }
                if let Some(st) = meta.get("status") {
                    *s.by_status.entry(st.clone()).or_insert(0) += 1;
                }
            }
            _ => s.unregistered += 1,
        }
    }
    s
}

pub fn collect(repo: &str, at: Option<&str>) -> serde_json::Value {
    let s = scan(repo);
    envelope(
        "estate.metrics.docs",
        json!({
            "status": "ok",
            "registered": s.registered,
            "unregistered": s.unregistered,
            "by_kind": s.by_kind,
            "by_status": s.by_status,
            "source": "front matter scan (doc-format v1)",
        }),
        at,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unregistered_markdown_counted() {
        let dir = std::env::temp_dir().join(format!("em-docs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plain.md"), "# no front matter\n").unwrap();
        std::fs::write(
            dir.join("reg.md"),
            "---\nid: X\nkind: adr\nstatus: draft\nversion: 1\n---\n\ntext\n",
        )
        .unwrap();
        let s = scan(dir.to_str().unwrap());
        assert_eq!(s.registered, 1);
        assert_eq!(s.unregistered, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fixture_tree_counts() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo_docs");
        let s = scan(repo);
        assert_eq!(s.registered, 2);
        assert_eq!(s.unregistered, 1);
        assert_eq!(s.by_kind.get("adr"), Some(&1));
        assert_eq!(s.by_status.get("proposed"), Some(&1));
    }

    #[test]
    fn parser_rejects_no_front_matter() {
        assert_eq!(parse_front_matter("# plain\n"), None);
        assert_eq!(parse_front_matter("---\nid: X\n"), None); // unterminated
    }
}
