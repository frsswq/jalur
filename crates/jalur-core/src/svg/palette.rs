//! SVG theme color palette resolution and XML escaping.

use crate::types::{SvgTheme, ThemePreset};

pub(crate) struct ResolvedPalette {
    pub(crate) font: String,
    pub(crate) bg: String,
    pub(crate) title_text: String,
    pub(crate) meta_bg: String,
    pub(crate) meta_border: String,
    pub(crate) meta_text: String,
    pub(crate) lane_hdr_fill: String,
    pub(crate) lane_even_fill: String,
    pub(crate) lane_odd_fill: String,
    pub(crate) lane_stroke: String,
    pub(crate) lane_text: String,
    pub(crate) edge_stroke: String,
    pub(crate) ann_stroke: String,
    pub(crate) edge_label_bg: String,
    pub(crate) edge_label_text: String,
    pub(crate) node_text: String,
    pub(crate) start_fill: String,
    pub(crate) start_stroke: String,
    pub(crate) end_fill: String,
    pub(crate) end_stroke: String,
    pub(crate) process_fill: String,
    pub(crate) process_stroke: String,
    pub(crate) decision_fill: String,
    pub(crate) decision_stroke: String,
    pub(crate) doc_fill: String,
    pub(crate) doc_stroke: String,
    pub(crate) data_fill: String,
    pub(crate) data_stroke: String,
    pub(crate) sub_fill: String,
    pub(crate) sub_stroke: String,
    pub(crate) manual_fill: String,
    pub(crate) manual_stroke: String,
    pub(crate) db_fill: String,
    pub(crate) db_cap_fill: String,
    pub(crate) db_stroke: String,
    pub(crate) conn_fill: String,
    pub(crate) conn_stroke: String,
    pub(crate) offpage_fill: String,
    pub(crate) offpage_stroke: String,
    pub(crate) ann_fill: String,
}

fn mono_palette(font: String, fill: &str, stroke: &str) -> ResolvedPalette {
    ResolvedPalette {
        font,
        bg: fill.to_owned(),
        title_text: stroke.to_owned(),
        meta_bg: fill.to_owned(),
        meta_border: stroke.to_owned(),
        meta_text: "#111111".to_owned(),
        lane_hdr_fill: "#eeeeee".to_owned(),
        lane_even_fill: fill.to_owned(),
        lane_odd_fill: "#fafafa".to_owned(),
        lane_stroke: "#333333".to_owned(),
        lane_text: stroke.to_owned(),
        edge_stroke: stroke.to_owned(),
        ann_stroke: "#333333".to_owned(),
        edge_label_bg: fill.to_owned(),
        edge_label_text: stroke.to_owned(),
        node_text: stroke.to_owned(),
        start_fill: fill.to_owned(),
        start_stroke: stroke.to_owned(),
        end_fill: fill.to_owned(),
        end_stroke: stroke.to_owned(),
        process_fill: fill.to_owned(),
        process_stroke: stroke.to_owned(),
        decision_fill: fill.to_owned(),
        decision_stroke: stroke.to_owned(),
        doc_fill: fill.to_owned(),
        doc_stroke: stroke.to_owned(),
        data_fill: fill.to_owned(),
        data_stroke: stroke.to_owned(),
        sub_fill: fill.to_owned(),
        sub_stroke: stroke.to_owned(),
        manual_fill: fill.to_owned(),
        manual_stroke: stroke.to_owned(),
        db_fill: fill.to_owned(),
        db_cap_fill: "#f5f5f5".to_owned(),
        db_stroke: stroke.to_owned(),
        conn_fill: fill.to_owned(),
        conn_stroke: stroke.to_owned(),
        offpage_fill: fill.to_owned(),
        offpage_stroke: stroke.to_owned(),
        ann_fill: fill.to_owned(),
    }
}

pub(crate) fn resolve_palette(theme: &SvgTheme) -> ResolvedPalette {
    let font = escape_xml(&theme.font_family);
    let mut base = match theme.preset {
        ThemePreset::Print => mono_palette(font, "#ffffff", "#000000"),
        ThemePreset::Light => ResolvedPalette {
            font,
            bg: "#f8fafc".to_owned(),
            title_text: "#0f172a".to_owned(),
            meta_bg: "#f1f5f9".to_owned(),
            meta_border: "#cbd5e1".to_owned(),
            meta_text: "#334155".to_owned(),
            lane_hdr_fill: "#e2e8f0".to_owned(),
            lane_even_fill: "#ffffff".to_owned(),
            lane_odd_fill: "#f1f5f9".to_owned(),
            lane_stroke: "#94a3b8".to_owned(),
            lane_text: "#1e293b".to_owned(),
            edge_stroke: "#334155".to_owned(),
            ann_stroke: "#64748b".to_owned(),
            edge_label_bg: "#ffffff".to_owned(),
            edge_label_text: "#475569".to_owned(),
            node_text: "#0f172a".to_owned(),
            start_fill: "#ecfdf5".to_owned(),
            start_stroke: "#047857".to_owned(),
            end_fill: "#fef2f2".to_owned(),
            end_stroke: "#b91c1c".to_owned(),
            process_fill: "#ffffff".to_owned(),
            process_stroke: "#1e293b".to_owned(),
            decision_fill: "#fffbeb".to_owned(),
            decision_stroke: "#b45309".to_owned(),
            doc_fill: "#eff6ff".to_owned(),
            doc_stroke: "#1d4ed8".to_owned(),
            data_fill: "#f0f9ff".to_owned(),
            data_stroke: "#0369a1".to_owned(),
            sub_fill: "#f8fafc".to_owned(),
            sub_stroke: "#1e293b".to_owned(),
            manual_fill: "#fff7ed".to_owned(),
            manual_stroke: "#c2410c".to_owned(),
            db_fill: "#f0fdf4".to_owned(),
            db_cap_fill: "#dcfce7".to_owned(),
            db_stroke: "#15803d".to_owned(),
            conn_fill: "#f5f3ff".to_owned(),
            conn_stroke: "#6d28d9".to_owned(),
            offpage_fill: "#fdf4ff".to_owned(),
            offpage_stroke: "#a21caf".to_owned(),
            ann_fill: "#f8fafc".to_owned(),
        },
        ThemePreset::Dark => ResolvedPalette {
            font,
            bg: "#0f172a".to_owned(),
            title_text: "#f8fafc".to_owned(),
            meta_bg: "#1e293b".to_owned(),
            meta_border: "#334155".to_owned(),
            meta_text: "#cbd5e1".to_owned(),
            lane_hdr_fill: "#1e293b".to_owned(),
            lane_even_fill: "#0f172a".to_owned(),
            lane_odd_fill: "#172033".to_owned(),
            lane_stroke: "#475569".to_owned(),
            lane_text: "#e2e8f0".to_owned(),
            edge_stroke: "#cbd5e1".to_owned(),
            ann_stroke: "#94a3b8".to_owned(),
            edge_label_bg: "#1e293b".to_owned(),
            edge_label_text: "#e2e8f0".to_owned(),
            node_text: "#f8fafc".to_owned(),
            start_fill: "#064e3b".to_owned(),
            start_stroke: "#34d399".to_owned(),
            end_fill: "#7f1d1d".to_owned(),
            end_stroke: "#f87171".to_owned(),
            process_fill: "#1e293b".to_owned(),
            process_stroke: "#cbd5e1".to_owned(),
            decision_fill: "#78350f".to_owned(),
            decision_stroke: "#fbbf24".to_owned(),
            doc_fill: "#1e3a8a".to_owned(),
            doc_stroke: "#60a5fa".to_owned(),
            data_fill: "#0c4a6e".to_owned(),
            data_stroke: "#38bdf8".to_owned(),
            sub_fill: "#1e293b".to_owned(),
            sub_stroke: "#94a3b8".to_owned(),
            manual_fill: "#7c2d12".to_owned(),
            manual_stroke: "#fb923c".to_owned(),
            db_fill: "#14532d".to_owned(),
            db_cap_fill: "#166534".to_owned(),
            db_stroke: "#4ade80".to_owned(),
            conn_fill: "#4c1d95".to_owned(),
            conn_stroke: "#c084fc".to_owned(),
            offpage_fill: "#701a75".to_owned(),
            offpage_stroke: "#e879f9".to_owned(),
            ann_fill: "#1e293b".to_owned(),
        },
    };

    if let Some(v) = &theme.background {
        base.bg = escape_xml(v);
    }
    if let Some(v) = &theme.stroke {
        let esc = escape_xml(v);
        base.edge_stroke.clone_from(&esc);
        base.process_stroke = esc;
    }
    if let Some(v) = &theme.text {
        let esc = escape_xml(v);
        base.title_text.clone_from(&esc);
        base.node_text.clone_from(&esc);
        base.lane_text = esc;
    }
    if let Some(v) = &theme.lane_header_fill {
        base.lane_hdr_fill = escape_xml(v);
    }
    if let Some(v) = &theme.lane_even_fill {
        base.lane_even_fill = escape_xml(v);
    }
    if let Some(v) = &theme.lane_odd_fill {
        base.lane_odd_fill = escape_xml(v);
    }
    base
}

/// Escapes XML special characters for safe SVG text and attributes.
pub fn escape_xml(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'&' => Some("&amp;"),
            b'<' => Some("&lt;"),
            b'>' => Some("&gt;"),
            b'"' => Some("&quot;"),
            b'\'' => Some("&#39;"),
            _ => None,
        };
        if let Some(rep) = esc {
            if out.is_empty() {
                out.reserve(s.len() + 16);
            }
            if i > start {
                out.push_str(&s[start..i]);
            }
            out.push_str(rep);
            start = i + 1;
        }
    }
    if start == 0 {
        return s.to_owned();
    }
    if start < bytes.len() {
        out.push_str(&s[start..]);
    }
    out
}
