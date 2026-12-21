//! Code-shape collector: Rust source size, unsafe blocks, panic-prone
//! calls, plus manifest facts (MSRV, edition, feature count).

use std::path::Path;

use metrics_core::envelope;
use serde_json::{json, Value};

/// Walk `.rs` files under `root`, skipping build and VCS dirs.
fn walk_rs(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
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
            walk_rs(&path, out);
        } else if name.ends_with(".rs") {
            out.push(path);
        }
    }
}

pub struct Scan {
    pub files: usize,
    pub lines: usize,
    pub unsafe_blocks: usize,
    pub unwrap_expect: usize,
}

pub fn scan(repo: &str) -> Scan {
    let mut files = Vec::new();
    walk_rs(Path::new(repo), &mut files);
    let mut s = Scan {
        files: files.len(),
        lines: 0,
        unsafe_blocks: 0,
        unwrap_expect: 0,
    };
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        s.lines += text.lines().count();
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            if code.contains("unsafe") {
                s.unsafe_blocks += 1;
            }
            s.unwrap_expect += code.matches(".unwrap()").count() + code.matches(".expect(").count();
        }
    }
    s
}

pub fn collect(repo: &str, at: Option<&str>) -> Result<Value, String> {
    let manifest = std::fs::read_to_string(Path::new(repo).join("Cargo.toml"))
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))?;
    let doc: toml::Value = manifest
        .parse()
        .map_err(|e| format!("{repo}/Cargo.toml: {e}"))?;
    let pkg = doc.get("package");
    let ws = doc.get("workspace").and_then(|w| w.get("package"));
    let field = |k: &str| -> String {
        pkg.and_then(|p| p.get(k))
            .or_else(|| ws.and_then(|w| w.get(k)))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    let features = doc
        .get("features")
        .and_then(|f| f.as_table())
        .map(|t| t.len())
        .unwrap_or(0);
    let s = scan(repo);
    let data = json!({
        "status": "ok",
        "files": s.files,
        "lines": s.lines,
        "unsafe_blocks": s.unsafe_blocks,
        "unwrap_expect": s.unwrap_expect,
        "msrv": field("rust-version"),
        "edition": field("edition"),
        "features": features,
        "source": "source scan + Cargo.toml",
    });
    Ok(envelope("estate.metrics.code", data, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_scan_counts() {
        let repo = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/repo");
        let env = collect(repo, Some("2026-12-21T12:00:00Z")).unwrap();
        let d = &env["data"];
        assert_eq!(d["files"], 1);
        assert_eq!(d["lines"], 6);
        assert_eq!(d["unsafe_blocks"], 1);
        assert_eq!(d["unwrap_expect"], 2);
        assert_eq!(d["msrv"], "1.85");
        assert_eq!(d["edition"], "2021");
        assert_eq!(d["features"], 1);
    }
}
