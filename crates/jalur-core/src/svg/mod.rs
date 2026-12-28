//! Accessible, themed ISO 5807:1985 standalone SVG 1.1 renderer.

mod palette;

pub use palette::escape_xml;

use std::fmt::Write as _;

use crate::layout::label_wrap_cols;
use crate::svg::palette::{ResolvedPalette, resolve_palette};
use crate::types::{
    CrossingStyle, DocumentMetadata, EdgeKind, LayoutNode, LayoutResult, NodeKind, Point, Rect,
    RoutedEdge, Segment, wrap_label_lines,
};

/// Builds an SVG path string for a routed orthogonal polyline.
fn build_edge_path(e: &RoutedEdge, crossing_style: CrossingStyle) -> String {
    if e.points.len() < 2 {
        return String::new();
    }
    let p0 = e.points[0];
    let mut out = format!("M {} {}", p0.x, p0.y);
    let hop_r = 6i64;
    let draw_hops = crossing_style == CrossingStyle::JumpHop;

    for pair in e.points.windows(2) {
        let a = pair[0];
        let c = pair[1];
        let seg = Segment { a, b: c };

        if draw_hops && seg.is_horizontal() && !e.hops.is_empty() {
            let going_right = c.x > a.x;
            let x_lo = a.x.min(c.x);
            let x_hi = a.x.max(c.x);
            let mut seg_hops: Vec<i64> = e
                .hops
                .iter()
                .filter_map(|h| {
                    (h.y == a.y && h.x > x_lo + hop_r && h.x < x_hi - hop_r).then_some(h.x)
                })
                .collect();
            seg_hops.sort_unstable();
            if !going_right {
                seg_hops.reverse();
            }
            for hx in seg_hops {
                let before_x = if going_right { hx - hop_r } else { hx + hop_r };
                let after_x = if going_right { hx + hop_r } else { hx - hop_r };
                let sweep = if going_right { "1" } else { "0" };
                let _ = write!(
                    out,
                    " L {before_x} {} A {hop_r} {hop_r} 0 0 {sweep} {after_x} {}",
                    a.y, a.y
                );
            }
        }

        let _ = write!(out, " L {} {}", c.x, c.y);
    }
    out
}

/// Computes the primary label anchor point for an edge.
fn edge_label_position(e: &RoutedEdge) -> Point {
    if e.from_kind == NodeKind::Decision {
        let a = e.points[0];
        let b = e.points[1];
        let seg = Segment { a, b };
        if seg.length() >= 36 || e.points.len() == 2 {
            let lx = if seg.is_horizontal() {
                if b.x > a.x { a.x + 26 } else { a.x - 26 }
            } else {
                a.x + 18
            };
            let ly = if seg.is_horizontal() {
                a.y - 10
            } else if b.y > a.y {
                a.y + 18
            } else {
                a.y - 14
            };
            return Point { x: lx, y: ly };
        }
        let c = e.points[2];
        return Point {
            x: i64::midpoint(b.x, c.x),
            y: i64::midpoint(b.y, c.y) - 8,
        };
    }
    let mid_idx = (e.points.len() - 1) / 2;
    let a = e.points[mid_idx];
    let b = e.points[mid_idx + 1];
    Point {
        x: i64::midpoint(a.x, b.x),
        y: i64::midpoint(a.y, b.y) - 8,
    }
}

const fn label_box_for(pos: Point, est_w: i64) -> Rect {
    Rect {
        x: pos.x - est_w / 2,
        y: pos.y - 11,
        w: est_w,
        h: 15,
    }
}

fn label_box_clear(box_r: Rect, nodes: &[LayoutNode], placed_boxes: &[Rect]) -> bool {
    !nodes.iter().any(|nd| box_r.overlaps_rect(nd.rect))
        && !placed_boxes.iter().any(|&pb| box_r.overlaps_rect(pb))
}

fn choose_edge_label_pos(
    e: &RoutedEdge,
    est_w: i64,
    nodes: &[LayoutNode],
    placed_boxes: &[Rect],
) -> Point {
    let base = edge_label_position(e);
    if label_box_clear(label_box_for(base, est_w), nodes, placed_boxes) {
        return base;
    }
    let mut candidates = vec![
        Point {
            x: base.x,
            y: base.y + 20,
        },
        Point {
            x: base.x,
            y: base.y - 18,
        },
        Point {
            x: base.x + 24,
            y: base.y,
        },
        Point {
            x: base.x - 24,
            y: base.y,
        },
        Point {
            x: base.x + 24,
            y: base.y + 20,
        },
        Point {
            x: base.x - 24,
            y: base.y - 18,
        },
        Point {
            x: base.x,
            y: base.y + 34,
        },
        Point {
            x: base.x,
            y: base.y - 32,
        },
    ];
    let half_w = est_w / 2 + 6;
    for pair in e.points.windows(2) {
        let a = pair[0];
        let b = pair[1];
        let mx = i64::midpoint(a.x, b.x);
        let my = i64::midpoint(a.y, b.y);
        let q1x = (a.x * 3 + b.x) / 4;
        let q1y = (a.y * 3 + b.y) / 4;
        let q3x = (a.x + b.x * 3) / 4;
        let q3y = (a.y + b.y * 3) / 4;
        if a.y == b.y {
            candidates.push(Point { x: mx, y: my - 10 });
            candidates.push(Point { x: mx, y: my + 18 });
            candidates.push(Point {
                x: q1x,
                y: q1y - 10,
            });
            candidates.push(Point {
                x: q1x,
                y: q1y + 18,
            });
            candidates.push(Point {
                x: q3x,
                y: q3y - 10,
            });
            candidates.push(Point {
                x: q3x,
                y: q3y + 18,
            });
            candidates.push(Point { x: mx, y: my - 26 });
            candidates.push(Point { x: mx, y: my + 32 });
        } else {
            candidates.push(Point {
                x: mx + half_w,
                y: my,
            });
            candidates.push(Point {
                x: mx - half_w,
                y: my,
            });
            candidates.push(Point {
                x: q1x + half_w,
                y: q1y,
            });
            candidates.push(Point {
                x: q1x - half_w,
                y: q1y,
            });
            candidates.push(Point {
                x: q3x + half_w,
                y: q3y,
            });
            candidates.push(Point {
                x: q3x - half_w,
                y: q3y,
            });
            candidates.push(Point { x: mx, y: my - 10 });
            candidates.push(Point { x: mx, y: my + 18 });
        }
    }
    for cand in candidates {
        if label_box_clear(label_box_for(cand, est_w), nodes, placed_boxes) {
            return cand;
        }
    }
    let offsets = [36i64, -36, 54, -54, 72, -72];
    for dy in offsets {
        let p = Point {
            x: base.x,
            y: base.y + dy,
        };
        if label_box_clear(label_box_for(p, est_w), nodes, placed_boxes) {
            return p;
        }
    }
    for dx in offsets {
        let p = Point {
            x: base.x + dx,
            y: base.y,
        };
        if label_box_clear(label_box_for(p, est_w), nodes, placed_boxes) {
            return p;
        }
    }
    base
}

const fn iso5807_kind_name(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Start => "Start",
        NodeKind::End => "End",
        NodeKind::Process => "Process",
        NodeKind::Decision => "Decision",
        NodeKind::Document => "Document",
        NodeKind::Data => "Data",
        NodeKind::Subprocess => "Subprocess",
        NodeKind::ManualOperation => "ManualOperation",
        NodeKind::Database => "Database",
        NodeKind::Connector => "Connector",
        NodeKind::OffPageConnector => "OffPageConnector",
        NodeKind::Annotation => "Annotation",
    }
}

fn render_wrapped_text(
    label: &str,
    max_cols: usize,
    cx: i64,
    cy: i64,
    font_size: i64,
    font_weight: &str,
    fill: &str,
    escaped_font: &str,
    out: &mut String,
) {
    let lines = wrap_label_lines(label, max_cols);
    if lines.len() <= 1 {
        let single = lines.first().map_or_else(String::new, |s| escape_xml(s));
        let _ = writeln!(
            out,
            "    <text x=\"{cx}\" y=\"{cy}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"{escaped_font}\" font-size=\"{font_size}\" font-weight=\"{font_weight}\" fill=\"{fill}\">{single}</text>"
        );
        return;
    }
    let line_h = font_size + 4;
    let shown = lines.len().min(6);
    let total_h = (shown - 1) as i64 * line_h;
    let first_y = cy - total_h / 2;
    let _ = writeln!(
        out,
        "    <text x=\"{cx}\" y=\"{first_y}\" text-anchor=\"middle\" dominant-baseline=\"central\" font-family=\"{escaped_font}\" font-size=\"{font_size}\" font-weight=\"{font_weight}\" fill=\"{fill}\">"
    );
    for (idx, line) in lines.iter().take(shown).enumerate() {
        let y = first_y + (idx as i64) * line_h;
        let esc = escape_xml(line);
        if idx + 1 == shown && lines.len() > shown {
            let _ = writeln!(out, "      <tspan x=\"{cx}\" y=\"{y}\">{esc}...</tspan>");
        } else {
            let _ = writeln!(out, "      <tspan x=\"{cx}\" y=\"{y}\">{esc}</tspan>");
        }
    }
    out.push_str("    </text>\n");
}

fn render_metadata_strip(
    meta: &DocumentMetadata,
    width: i64,
    pal: &ResolvedPalette,
    out: &mut String,
) {
    let mut parts = Vec::new();
    if !meta.document_id.trim().is_empty() {
        parts.push(format!("Doc ID: {}", meta.document_id.trim()));
    }
    if !meta.revision.trim().is_empty() {
        parts.push(format!("Rev: {}", meta.revision.trim()));
    }
    if !meta.effective_date.trim().is_empty() {
        parts.push(format!("Effective: {}", meta.effective_date.trim()));
    }
    if !meta.owner.trim().is_empty() {
        parts.push(format!("Owner: {}", meta.owner.trim()));
    }
    if !meta.approver.trim().is_empty() {
        parts.push(format!("Approver: {}", meta.approver.trim()));
    }
    if !meta.classification.trim().is_empty() {
        parts.push(format!("Classification: {}", meta.classification.trim()));
    }
    if parts.is_empty() {
        return;
    }

    let summary = parts.join("  |  ");
    let box_w = if width > 56 { width - 56 } else { width };
    out.push_str("  <g data-qms-metadata=\"true\">\n");
    let _ = writeln!(
        out,
        "    <rect x=\"28\" y=\"46\" width=\"{box_w}\" height=\"24\" rx=\"3\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1\"/>",
        pal.meta_bg, pal.meta_border
    );
    let _ = writeln!(
        out,
        "    <text x=\"38\" y=\"58\" dominant-baseline=\"central\" font-family=\"{}\" font-size=\"11\" font-weight=\"500\" fill=\"{}\">{}</text>",
        pal.font,
        pal.meta_text,
        escape_xml(&summary)
    );
    out.push_str("  </g>\n");
}

fn render_node_svg(nd: &LayoutNode, pal: &ResolvedPalette, out: &mut String) {
    let r = nd.rect;
    let cx = r.x + r.w / 2;
    let cy = r.y + r.h / 2;
    let x_r = r.x + r.w;
    let y_b = r.y + r.h;
    let kind_name = iso5807_kind_name(nd.kind);

    let _ = writeln!(
        out,
        "  <g data-node-id=\"{}\" data-iso5807-kind=\"{kind_name}\">",
        escape_xml(&nd.id)
    );
    let _ = writeln!(
        out,
        "    <title>{} ({kind_name})</title>",
        escape_xml(&nd.label)
    );

    match nd.kind {
        NodeKind::Start => {
            let rx = r.h / 2;
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{rx}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                r.x, r.y, r.w, r.h, pal.start_fill, pal.start_stroke
            );
        }
        NodeKind::End => {
            let rx = r.h / 2;
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{rx}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                r.x, r.y, r.w, r.h, pal.end_fill, pal.end_stroke
            );
        }
        NodeKind::Process => {
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, r.y, r.w, r.h, pal.process_fill, pal.process_stroke
            );
        }
        NodeKind::Decision => {
            let _ = writeln!(
                out,
                "    <polygon points=\"{cx},{} {x_r},{cy} {cx},{y_b} {},{cy}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.y, r.x, pal.decision_fill, pal.decision_stroke
            );
        }
        NodeKind::Document => {
            let y_wave = y_b - 8;
            let q3 = r.x + (r.w * 3) / 4;
            let y_lo = y_b - 14;
            let _ = writeln!(
                out,
                "    <path d=\"M {} {} H {x_r} V {y_wave} Q {q3} {y_lo} {cx} {y_wave} T {} {y_wave} Z\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, r.y, r.x, pal.doc_fill, pal.doc_stroke
            );
        }
        NodeKind::Data => {
            let skew = 12;
            let tl_x = r.x + skew;
            let br_x = x_r - skew;
            let _ = writeln!(
                out,
                "    <polygon points=\"{tl_x},{} {x_r},{} {br_x},{y_b} {},{y_b}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.y, r.y, r.x, pal.data_fill, pal.data_stroke
            );
        }
        NodeKind::Subprocess => {
            let bar_l = r.x + 12;
            let bar_r = x_r - 12;
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, r.y, r.w, r.h, pal.sub_fill, pal.sub_stroke
            );
            let _ = writeln!(
                out,
                "    <line x1=\"{bar_l}\" y1=\"{}\" x2=\"{bar_l}\" y2=\"{y_b}\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                r.y, pal.sub_stroke
            );
            let _ = writeln!(
                out,
                "    <line x1=\"{bar_r}\" y1=\"{}\" x2=\"{bar_r}\" y2=\"{y_b}\" stroke=\"{}\" stroke-width=\"1.5\"/>",
                r.y, pal.sub_stroke
            );
        }
        NodeKind::ManualOperation => {
            let inset = 12;
            let bl_x = r.x + inset;
            let br_x = x_r - inset;
            let _ = writeln!(
                out,
                "    <polygon points=\"{},{} {x_r},{} {br_x},{y_b} {bl_x},{y_b}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, r.y, r.y, pal.manual_fill, pal.manual_stroke
            );
        }
        NodeKind::Database => {
            let rx = r.w / 2;
            let ry = 8;
            let top_y = r.y + ry;
            let bot_y = y_b - ry;
            let _ = writeln!(
                out,
                "    <path d=\"M {} {top_y} V {bot_y} A {rx} {ry} 0 0 0 {x_r} {bot_y} V {top_y} Z\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, pal.db_fill, pal.db_stroke
            );
            let _ = writeln!(
                out,
                "    <ellipse cx=\"{cx}\" cy=\"{top_y}\" rx=\"{rx}\" ry=\"{ry}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                pal.db_cap_fill, pal.db_stroke
            );
        }
        NodeKind::Connector => {
            let rad = r.w.min(r.h) / 2;
            let _ = writeln!(
                out,
                "    <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{rad}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"2\"/>",
                pal.conn_fill, pal.conn_stroke
            );
        }
        NodeKind::OffPageConnector => {
            let shoulder_y = r.y + (r.h * 3) / 5;
            let _ = writeln!(
                out,
                "    <polygon points=\"{},{} {x_r},{} {x_r},{shoulder_y} {cx},{y_b} {},{shoulder_y}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.x, r.y, r.y, r.x, pal.offpage_fill, pal.offpage_stroke
            );
        }
        NodeKind::Annotation => {
            let cap_x = r.x + 14;
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" fill-opacity=\"0.85\" stroke=\"none\"/>",
                r.x, r.y, r.w, r.h, pal.ann_fill
            );
            let _ = writeln!(
                out,
                "    <path d=\"M {cap_x} {} H {} V {y_b} H {cap_x}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.75\"/>",
                r.y, r.x, pal.ann_stroke
            );
        }
    }

    let text_y = if nd.kind == NodeKind::Database {
        cy + 4
    } else {
        cy
    };
    render_wrapped_text(
        &nd.label,
        label_wrap_cols(nd.kind),
        cx,
        text_y,
        12,
        "500",
        &pal.node_text,
        &pal.font,
        out,
    );
    out.push_str("  </g>\n");
}

/// Renders a complete `LayoutResult` into an accessible standalone ISO 5807:1985 SVG 1.1 document.
pub fn render_svg(layout: &LayoutResult) -> String {
    let pal = resolve_palette(&layout.theme);
    let title = escape_xml(&layout.title);
    let mut out = String::with_capacity(4096);
    let _ = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" role=\"img\" aria-label=\"{title}\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">",
        layout.width, layout.height, layout.width, layout.height
    );
    let _ = writeln!(out, "  <title>{title}</title>");
    let _ = writeln!(
        out,
        "  <desc>ISO 5807:1985 swimlane flowchart with {} lanes, {} nodes, and {} connectors.</desc>",
        layout.lanes.len(),
        layout.nodes.len(),
        layout.edges.len()
    );
    out.push_str("  <defs>\n");
    out.push_str("    <marker id=\"jalur-arrow\" viewBox=\"0 0 10 10\" refX=\"9\" refY=\"5\" markerWidth=\"7\" markerHeight=\"7\" orient=\"auto-start-reverse\">\n");
    let _ = writeln!(
        out,
        "      <path d=\"M 0 1 L 10 5 L 0 9 z\" fill=\"{}\"/>",
        pal.edge_stroke
    );
    out.push_str("    </marker>\n");
    out.push_str("  </defs>\n");
    let _ = writeln!(
        out,
        "  <rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"{}\"/>",
        layout.width, layout.height, pal.bg
    );
    let _ = writeln!(
        out,
        "  <text x=\"28\" y=\"34\" font-family=\"{}\" font-size=\"18\" font-weight=\"700\" fill=\"{}\">{title}</text>",
        pal.font, pal.title_text
    );

    if let Some(meta) = &layout.metadata
        && meta.has_content()
    {
        render_metadata_strip(meta, layout.width, &pal, &mut out);
    }

    for l in &layout.lanes {
        let hdr = l.header;
        let cnt = l.content;
        let fill = if l.index % 2 == 0 {
            &pal.lane_even_fill
        } else {
            &pal.lane_odd_fill
        };
        let _ = writeln!(out, "  <g data-lane-id=\"{}\">", escape_xml(&l.id));
        let _ = writeln!(
            out,
            "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.25\"/>",
            hdr.x, hdr.y, hdr.w, hdr.h, pal.lane_hdr_fill, pal.lane_stroke
        );
        let _ = writeln!(
            out,
            "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{fill}\" stroke=\"{}\" stroke-width=\"1.25\"/>",
            cnt.x, cnt.y, cnt.w, cnt.h, pal.lane_stroke
        );
        render_wrapped_text(
            &l.title,
            16,
            hdr.x + hdr.w / 2,
            hdr.y + hdr.h / 2,
            13,
            "600",
            &pal.lane_text,
            &pal.font,
            &mut out,
        );
        out.push_str("  </g>\n");
    }

    let mut placed_label_boxes = Vec::new();
    for e in &layout.edges {
        let d = build_edge_path(e, layout.crossing_style);
        let _ = writeln!(out, "  <g data-edge-id=\"{}\">", escape_xml(&e.id));
        match e.kind {
            EdgeKind::Flow => {
                let _ = writeln!(
                    out,
                    "    <path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.75\" stroke-linejoin=\"round\" marker-end=\"url(#jalur-arrow)\"/>",
                    pal.edge_stroke
                );
            }
            EdgeKind::Annotation => {
                let _ = writeln!(
                    out,
                    "    <path d=\"{d}\" fill=\"none\" stroke=\"{}\" stroke-width=\"1.5\" stroke-dasharray=\"5,4\" stroke-linejoin=\"round\"/>",
                    pal.ann_stroke
                );
            }
        }
        if !e.label.is_empty() && e.points.len() >= 2 {
            let esc_lbl = escape_xml(&e.label);
            let est_w = (e.label.len() as i64 * 7) + 10;
            let pos = choose_edge_label_pos(e, est_w, &layout.nodes, &placed_label_boxes);
            let box_r = label_box_for(pos, est_w);
            placed_label_boxes.push(box_r);
            let _ = writeln!(
                out,
                "    <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"3\" fill=\"{}\" fill-opacity=\"0.92\"/>",
                box_r.x, box_r.y, box_r.w, box_r.h, pal.edge_label_bg
            );
            let _ = writeln!(
                out,
                "    <text x=\"{}\" y=\"{}\" text-anchor=\"middle\" font-family=\"{}\" font-size=\"11\" font-weight=\"600\" fill=\"{}\">{esc_lbl}</text>",
                pos.x, pos.y, pal.font, pal.edge_label_text
            );
        }
        out.push_str("  </g>\n");
    }

    for nd in &layout.nodes {
        render_node_svg(nd, &pal, &mut out);
    }

    out.push_str("</svg>\n");
    out
}
