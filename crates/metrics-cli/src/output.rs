//! Output helper: stdout or an atomic file write (tmp + rename).

use std::io::Write;
use std::path::Path;

use serde_json::Value;

pub fn emit(env: &Value, out: Option<&Path>) {
    let text = metrics_core::envelope::to_pretty(env);
    match out {
        None => print!("{text}"),
        Some(path) => {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = path.with_extension("tmp");
            let written = std::fs::File::create(&tmp)
                .and_then(|mut fh| fh.write_all(text.as_bytes()))
                .and_then(|()| std::fs::rename(&tmp, path));
            if let Err(e) = written {
                eprintln!("estate-metrics: {}: {e}", path.display());
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_file() {
        let dir = std::env::temp_dir().join(format!("em-out-{}", std::process::id()));
        let path = dir.join("env.json");
        emit(&serde_json::json!({"fmt": "estate.data"}), Some(&path));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("estate.data"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
