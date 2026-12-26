//! SVG chart generation for estate-metrics README blocks.
//! GitHub strips inline SVG from Markdown, but renders committed SVG
//! files referenced via `<img>` tags.

const W: f64 = 700.0;
const H: f64 = 350.0;
const ML: f64 = 80.0;
const MR: f64 = 20.0;
const MT: f64 = 30.0;
const MB: f64 = 50.0;

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn svg_open(w: f64, h: f64) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        w, h, w, h
    )
}

/// Horizontal bar chart from (label, value) pairs.
pub fn hbar(title: &str, bars: &[(String, f64)], unit: &str) -> String {
    if bars.is_empty() {
        return String::new();
    }
    let max = bars.iter().map(|b| b.1).fold(0.0f64, |a, b| a.max(b));
    let bh: f64 = 24.0;
    let gap: f64 = 8.0;
    let n: f64 = bars.len() as f64;
    let h: f64 = n * (bh + gap) + MT + MB;
    let mut s = svg_open(W, h);
    s.push_str(&format!(
        "<text x=\"{}\" y=\"16\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"bold\" fill=\"#333\">{}</text>",
        W / 2.0, esc(title)
    ));
    for (i, (name, val)) in bars.iter().enumerate() {
        let y = MT + i as f64 * (bh + gap);
        let w = if max > 0.0 {
            val / max * (W - ML - MR)
        } else {
            0.0
        };
        let ly = y + bh / 2.0 + 4.0;
        let nm = esc(name);
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"11\" fill=\"#333\">{}</text>",
            ML - 6.0, ly, nm
        ));
        s.push_str(&format!(
            "<rect x=\"{}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#3498db\" fill-opacity=\"0.7\" rx=\"3\"/>",
            ML, y, w, bh
        ));
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{:.1}\" font-size=\"11\" fill=\"#333\">{:.0} {}</text>",
            ML + w + 6.0,
            ly,
            val,
            unit
        ));
    }
    s.push_str("</svg>");
    s
}

/// Scatter plot from (x, y, label) triples.
pub fn scatter(title: &str, points: &[(f64, f64, &str)], x_label: &str, _y_label: &str) -> String {
    if points.is_empty() {
        return String::new();
    }
    let x_vals: Vec<f64> = points.iter().map(|p| p.0).collect();
    let y_vals: Vec<f64> = points.iter().map(|p| p.1).collect();
    let x_min = x_vals.iter().cloned().fold(f64::MAX, f64::min);
    let x_max = x_vals.iter().cloned().fold(0.0f64, f64::max);
    let y_min = y_vals.iter().cloned().fold(f64::MAX, f64::min);
    let y_max = y_vals.iter().cloned().fold(0.0f64, f64::max);

    let mut s = svg_open(W, H);
    s.push_str(&format!(
        "<text x=\"{}\" y=\"16\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"bold\" fill=\"#333\">{}</text>",
        W / 2.0, esc(title)
    ));

    for i in 0..=5 {
        let frac = i as f64 / 5.0;
        let v = y_min + (y_max - y_min) * frac;
        let y = MB + (1.0 - frac) * (H - MT - MB);
        s.push_str(&format!(
            "<line x1=\"{}\" y1=\"{:.1}\" x2=\"{}\" y2=\"{:.1}\" stroke=\"#ddd\" stroke-width=\"1\"/>",
            ML, y, W - MR, y
        ));
        s.push_str(&format!(
            "<text x=\"{}\" y=\"{:.1}\" text-anchor=\"end\" font-size=\"10\" fill=\"#666\">{:.0}</text>",
            ML - 6.0, v, v
        ));
    }

    for p in points {
        let x = (p.0 - x_min) / (x_max - x_min).max(1.0) * (W - ML - MR) + ML;
        let y = MB + (1.0 - (p.1 - y_min) / (y_max - y_min).max(1.0)) * (H - MT - MB);
        s.push_str(&format!(
            "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"5\" fill=\"#3498db\" fill-opacity=\"0.8\"/>",
            x, y
        ));
        s.push_str(&format!(
            "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#333\">{}</text>",
            x, y, esc(p.2)
        ));
    }

    s.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-size=\"12\" fill=\"#666\">{}</text>",
        (ML + W - MR) / 2.0,
        H - MB + 14.0,
        esc(x_label)
    ));
    s.push_str("</svg>");
    s
}

/// Grouped bar chart: one group per series, bars within each group.
pub fn grouped(title: &str, groups: &[(&str, Vec<(&str, f64)>)], _y_label: &str) -> String {
    if groups.is_empty() {
        return String::new();
    }
    let colors = ["#3498db", "#2ecc71", "#f39c12", "#e74c3c", "#9b59b6"];
    let bar_w: f64 = 24.0;
    let n_groups = groups.len() as f64;
    let gw = (W - ML - MR) / n_groups;
    let max_val = groups
        .iter()
        .flat_map(|(_, bars)| bars.iter())
        .map(|b| b.1)
        .fold(0.0f64, f64::max);

    let mut s = svg_open(W, H);
    s.push_str(&format!(
        "<text x=\"{}\" y=\"16\" text-anchor=\"middle\" font-size=\"14\" font-weight=\"bold\" fill=\"#333\">{}</text>",
        W / 2.0, esc(title)
    ));

    for (gi, (gname, bars)) in groups.iter().enumerate() {
        let gx = ML + gi as f64 * gw;
        for (bi, (label, val)) in bars.iter().enumerate() {
            let bx = gx + bi as f64 * bar_w;
            let bh = if max_val > 0.0 {
                val / max_val * (H - MT - MB)
            } else {
                0.0
            };
            let color = colors[bi % colors.len()];
            let _ = label;
            out_push_bar(&mut s, bx, H - MB - bh, bar_w, bh, color);
            out_push_label(
                &mut s,
                bx + bar_w / 2.0,
                H - MB - bh - 6.0,
                &format!("{:.0}", val),
            );
        }
        out_push_group_label(
            &mut s,
            gx + bars.len() as f64 * bar_w / 2.0,
            H - MB + 14.0,
            gname,
        );
    }

    s.push_str("</svg>");
    s
}

fn out_push_bar(s: &mut String, x: f64, y: f64, w: f64, h: f64, color: &str) {
    s.push_str(&format!(
        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"{}\" fill-opacity=\"0.7\" rx=\"2\"/>",
        x, y, w, h, color
    ));
}

fn out_push_label(s: &mut String, x: f64, y: f64, text: &str) {
    s.push_str(&format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#333\">{}</text>",
        x, y, esc(text)
    ));
}

fn out_push_group_label(s: &mut String, x: f64, y: f64, text: &str) {
    s.push_str(&format!(
        "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" font-size=\"10\" fill=\"#666\">{}</text>",
        x, y, esc(text)
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hbar_renders_bars() {
        let bars = vec![
            ("fetch-kit".to_string(), 2558.0),
            ("reqwest".to_string(), 1076689702.0),
        ];
        let svg = hbar("Downloads", &bars, "downloads");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("fetch-kit"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn empty_bars_renders_nothing() {
        assert_eq!(hbar("t", &[], "u"), "");
    }

    #[test]
    fn scatter_renders_points() {
        let pts = vec![(100.0, 5.0, "a"), (500.0, 20.0, "b")];
        let svg = scatter("test", &pts, "throughput", "memory");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("a"));
        assert!(svg.contains("b"));
    }

    #[test]
    fn empty_scatter_renders_nothing() {
        assert_eq!(scatter("t", &[], "x", "y"), "");
    }

    #[test]
    fn grouped_renders_bars() {
        let groups = vec![
            ("fetch-kit", vec![("dl", 2558.0), ("stars", 0.0)]),
            ("reqwest", vec![("dl", 1076689702.0), ("stars", 12047.0)]),
        ];
        let svg = grouped("test", &groups, "count");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn no_script_tags_in_svg() {
        let pts = vec![(1.0, 1.0, "test")];
        let svg = scatter("test", &pts, "x", "y");
        assert!(!svg.contains("<script"));
        assert!(!svg.contains("onclick"));
    }
}
