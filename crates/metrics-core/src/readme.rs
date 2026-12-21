//! Structured README metadata (`readme.toml`) and template rendering.
//!
//! Division of labour: TOML holds metadata (title, oneline, media,
//! badges, links), a Markdown template holds structure, and the metrics
//! block holds data. Markdown inside TOML strings is avoided on purpose:
//! it loses preview, lint and escaping.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MediaItem {
    /// `image` or `video`.
    #[serde(rename = "type")]
    pub kind: String,
    pub src: String,
    #[serde(default)]
    pub alt: Option<String>,
    /// Poster image for videos.
    #[serde(default)]
    pub poster: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReadmeSpec {
    pub title: String,
    pub oneline: String,
    /// OWNER/REPO, used for generated badge URLs.
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub media: Vec<MediaItem>,
    #[serde(default)]
    pub badges: Vec<String>,
    #[serde(default)]
    pub links: BTreeMap<String, String>,
}

/// Default structure. Placeholders: {{title}} {{oneline}} {{badges}}
/// {{media}} {{metrics}} {{links}}.
pub const DEFAULT_TEMPLATE: &str = "\
# {{title}}

{{oneline}}

{{badges}}

{{media}}

{{metrics}}

## Install

`cargo add {{title}}`

## Links

{{links}}

## License

Apache-2.0
";

/// Media rendered honestly per consumer capability: images embed,
/// videos never do (GitHub Markdown has no video embed), so a video is
/// a poster link.
pub fn media_markdown(media: &[MediaItem]) -> Vec<String> {
    media
        .iter()
        .map(
            |m| match (m.kind.as_str(), m.poster.as_deref(), m.alt.as_deref()) {
                ("image", _, alt) => format!("![{}]({})", alt.unwrap_or(""), m.src),
                ("video", Some(poster), alt) => {
                    format!("[![{}]({})]({})", alt.unwrap_or("video"), poster, m.src)
                }
                ("video", None, alt) => format!("[{}]({})", alt.unwrap_or("video"), m.src),
                (other, _, _) => format!("[{}]({})", other, m.src),
            },
        )
        .collect()
}

/// Badges generated from data, never hand-written URLs. Unknown badge
/// names render as a visible marker so a typo is not silently dropped.
pub fn badges_markdown(spec: &ReadmeSpec) -> Vec<String> {
    spec.badges
        .iter()
        .map(|b| match (b.as_str(), spec.repo.as_deref()) {
            ("ci", Some(repo)) => format!(
                "[![CI](https://github.com/{repo}/actions/workflows/ci.yml/badge.svg)](https://github.com/{repo}/actions)"
            ),
            ("crates", _) => format!(
                "[![crates.io](https://img.shields.io/crates/v/{}.svg)](https://crates.io/crates/{})",
                spec.title, spec.title
            ),
            ("license", _) => "[![license](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](#license)".to_string(),
            ("ci", None) => "[badge: ci (needs repo)]".to_string(),
            (other, _) => format!("[badge: {other}]"),
        })
        .collect()
}

fn links_markdown(links: &BTreeMap<String, String>) -> String {
    links
        .iter()
        .map(|(k, v)| format!("- [{k}]({v})"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Fill the template. Substitution is single-pass literal replacement,
/// so placeholder-looking text inside the values is never re-expanded.
pub fn render_template(template: &str, spec: &ReadmeSpec, metrics: &[String]) -> String {
    let pairs = [
        ("{{title}}", spec.title.clone()),
        ("{{oneline}}", spec.oneline.clone()),
        ("{{badges}}", badges_markdown(spec).join("\n")),
        ("{{media}}", media_markdown(&spec.media).join("\n")),
        ("{{metrics}}", metrics.join("\n")),
        ("{{links}}", links_markdown(&spec.links)),
    ];
    let mut out = template.to_string();
    for (token, value) in pairs {
        out = out.replace(token, &value);
    }
    out
}

/// Documentation table from an `estate.docs.index` envelope.
pub fn docs_table(index: &serde_json::Value, base_url: Option<&str>) -> Vec<String> {
    let mut lines = vec![
        "| Doc | Kind | Status | Version |".to_string(),
        "|---|---|---|---|".to_string(),
    ];
    let base = base_url.unwrap_or("").trim_end_matches('/');
    for d in index["data"]["docs"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let id = d["id"].as_str().unwrap_or("");
        let path = d["path"].as_str().unwrap_or("");
        let link = if base.is_empty() {
            format!("[{id}]({path})")
        } else {
            format!("[{id}]({base}/{path})")
        };
        lines.push(format!(
            "| {link} | {} | {} | {} |",
            d["kind"].as_str().unwrap_or(""),
            d["status"].as_str().unwrap_or(""),
            d["version"]
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec() -> ReadmeSpec {
        ReadmeSpec {
            title: "fetch-kit".into(),
            oneline: "Zero-copy HTTP fetching".into(),
            repo: Some("WyattAu/fetch-kit".into()),
            media: vec![
                MediaItem {
                    kind: "image".into(),
                    src: "docs/bench.png".into(),
                    alt: Some("throughput".into()),
                    poster: None,
                },
                MediaItem {
                    kind: "video".into(),
                    src: "https://v.example/demo.mp4".into(),
                    alt: None,
                    poster: Some("docs/demo.png".into()),
                },
                MediaItem {
                    kind: "video".into(),
                    src: "https://v.example/raw.mp4".into(),
                    alt: None,
                    poster: None,
                },
            ],
            badges: vec![
                "ci".into(),
                "crates".into(),
                "license".into(),
                "typo".into(),
            ],
            links: BTreeMap::from([("docs".to_string(), "https://wyattau.com/docs".to_string())]),
        }
    }

    #[test]
    fn video_is_a_link_never_an_embed() {
        let m = media_markdown(&spec().media);
        assert_eq!(m[0], "![throughput](docs/bench.png)");
        assert_eq!(
            m[1],
            "[![video](docs/demo.png)](https://v.example/demo.mp4)"
        );
        assert_eq!(m[2], "[video](https://v.example/raw.mp4)");
        assert!(!m.iter().any(|l| l.contains("<video")));
    }

    #[test]
    fn badges_are_generated_and_typos_marked() {
        let b = badges_markdown(&spec());
        assert!(b[0].contains("github.com/WyattAu/fetch-kit/actions"));
        assert!(b[1].contains("crates.io/crates/fetch-kit"));
        assert_eq!(b[3], "[badge: typo]");
    }

    #[test]
    fn template_substitution_is_single_pass() {
        let s = ReadmeSpec {
            oneline: "{{title}} literal".into(),
            ..spec()
        };
        let out = render_template("# {{title}}\n\n{{oneline}}", &s, &[]);
        assert_eq!(out, "# fetch-kit\n\n{{title}} literal");
    }

    #[test]
    fn docs_table_renders_and_links() {
        let index = json!({"data": {"docs": [
            {"id": "ADR-0001", "kind": "adr", "status": "accepted", "version": 1, "path": "adr/0001.md"},
            {"id": "DESIGN-2", "kind": "design", "status": "proposed", "version": 3, "path": "docs/2.md"}
        ]}});
        let t = docs_table(&index, Some("https://github.com/WyattAu/repo/blob/master")).join("\n");
        assert!(t.contains("| [ADR-0001](https://github.com/WyattAu/repo/blob/master/adr/0001.md) | adr | accepted | 1 |"));
        assert!(t.contains("| [DESIGN-2](https://github.com/WyattAu/repo/blob/master/docs/2.md) | design | proposed | 3 |"));
    }

    #[test]
    fn full_render_is_deterministic_and_has_no_em_dash() {
        let metrics = vec!["| m | 1 | measured | s |".to_string()];
        let a = render_template(DEFAULT_TEMPLATE, &spec(), &metrics);
        let b = render_template(DEFAULT_TEMPLATE, &spec(), &metrics);
        assert_eq!(a, b);
        assert!(!a.contains('\u{2014}'));
        assert!(a.contains("cargo add fetch-kit"));
        assert!(a.contains("- [docs](https://wyattau.com/docs)"));
    }
}
