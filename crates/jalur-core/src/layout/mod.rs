//! Deterministic swimlane band sizing, node placement, and port selection.

mod order;
mod rank;

pub use rank::assign_columns;

use crate::layout::order::optimize_cell_slots;
use crate::route::route_all_edges;
use crate::types::{
    DiagramSpec, Direction, LayoutConfig, LayoutLane, LayoutNode, LayoutResult, NodeKind, PortSide,
    Rect, wrap_label_lines,
};

/// Chooses natural attachment ports for an edge when not explicitly pinned.
pub fn choose_ports(
    direction: Direction,
    from_node: &LayoutNode,
    to_node: &LayoutNode,
    from_override: Option<PortSide>,
    to_override: Option<PortSide>,
) -> (PortSide, PortSide) {
    let (fwd_out, fwd_in, pos_side, neg_side, same_col_pos) = match direction {
        Direction::Horizontal => (
            PortSide::Right,
            PortSide::Left,
            PortSide::Bottom,
            PortSide::Top,
            to_node.rect.y >= from_node.rect.y,
        ),
        Direction::Vertical => (
            PortSide::Bottom,
            PortSide::Top,
            PortSide::Right,
            PortSide::Left,
            to_node.rect.x >= from_node.rect.x,
        ),
    };

    let default_pair = if from_node.lane == to_node.lane {
        if to_node.col > from_node.col {
            (fwd_out, fwd_in)
        } else if to_node.col < from_node.col {
            (pos_side, pos_side)
        } else if same_col_pos {
            (pos_side, neg_side)
        } else {
            (neg_side, pos_side)
        }
    } else if to_node.lane > from_node.lane {
        if to_node.col > from_node.col {
            (pos_side, fwd_in)
        } else {
            (pos_side, neg_side)
        }
    } else if to_node.col > from_node.col {
        (neg_side, fwd_in)
    } else {
        (neg_side, pos_side)
    };

    (
        from_override.unwrap_or(default_pair.0),
        to_override.unwrap_or(default_pair.1),
    )
}

/// Returns the maximum characters per wrapped label line for `kind`.
pub const fn label_wrap_cols(kind: NodeKind) -> usize {
    match kind {
        NodeKind::Connector | NodeKind::OffPageConnector => 6,
        NodeKind::Decision => 14,
        NodeKind::Data | NodeKind::Subprocess | NodeKind::ManualOperation => 15,
        _ => 18,
    }
}

fn node_dimensions(kind: NodeKind, label: &str, cfg: LayoutConfig) -> (i64, i64) {
    let base = match kind {
        NodeKind::Connector => (44, 44),
        NodeKind::OffPageConnector => (48, 48),
        NodeKind::Decision => (cfg.node_w, cfg.node_h + 8),
        _ => (cfg.node_w, cfg.node_h),
    };
    if matches!(kind, NodeKind::Connector | NodeKind::OffPageConnector) {
        return base;
    }
    let line_count = wrap_label_lines(label, label_wrap_cols(kind)).len();
    if line_count <= 2 {
        return base;
    }
    let clamped = line_count.min(6);
    let extra_h = (clamped - 2) as i64 * 16;
    let extra_w = if kind == NodeKind::Decision {
        extra_h
    } else {
        0
    };
    (base.0 + extra_w, base.1 + extra_h)
}

/// Computes deterministic swimlane bounds, collision-free node rectangles, and routed edges.
pub fn layout_diagram(spec: &DiagramSpec, cfg: LayoutConfig) -> LayoutResult {
    let lane_count = spec.lanes.len();
    let node_count = spec.nodes.len();
    let cols = assign_columns(spec);

    let max_col = cols.iter().copied().max().unwrap_or(0);
    let col_count = if node_count == 0 {
        1
    } else {
        (max_col as usize) + 1
    };

    let mut cell_counts = vec![0u64; lane_count * col_count];
    let mut node_slots = vec![0u64; node_count];
    let mut lane_max_slots = vec![1u64; lane_count];
    let mut node_ws = vec![cfg.node_w; node_count];
    let mut node_hs = vec![cfg.node_h; node_count];
    let mut lane_cell_h = vec![cfg.cell_h; lane_count];
    let mut lane_cell_w = vec![cfg.cell_w; lane_count];
    let mut max_cell_w = cfg.cell_w;
    let mut max_cell_h = cfg.cell_h;

    for i in 0..node_count {
        let (nw, nh) = node_dimensions(spec.nodes[i].kind, &spec.nodes[i].label, cfg);
        node_ws[i] = nw;
        node_hs[i] = nh;
        let req_h = nh + 56;
        let req_w = nw + 76;
        max_cell_w = max_cell_w.max(req_w);
        max_cell_h = max_cell_h.max(req_h);

        if lane_count > 0 {
            let lane_idx = (spec.nodes[i].lane as usize).min(lane_count - 1);
            let cell_idx = lane_idx * col_count + cols[i] as usize;
            let slot = cell_counts[cell_idx];
            node_slots[i] = slot;
            cell_counts[cell_idx] = slot + 1;
            lane_max_slots[lane_idx] = lane_max_slots[lane_idx].max(slot + 1);
            lane_cell_h[lane_idx] = lane_cell_h[lane_idx].max(req_h);
            lane_cell_w[lane_idx] = lane_cell_w[lane_idx].max(req_w);
        }
    }

    if lane_count > 0 && node_count > 1 && !spec.edges.is_empty() {
        optimize_cell_slots(
            spec,
            &cols,
            lane_count,
            col_count,
            &lane_max_slots,
            &mut node_slots,
        );
    }

    let meta_h = match &spec.metadata {
        Some(m) if m.has_content() => 34,
        _ => 0,
    };

    let mut layout_lanes = Vec::with_capacity(lane_count);
    let is_horiz = spec.direction == Direction::Horizontal;
    let content_x = cfg.margin + cfg.header_w;
    let content_y = cfg.margin + cfg.title_h + meta_h + cfg.header_h;
    let (canvas_w, canvas_h) = if is_horiz {
        let content_w = cfg.lane_pad_x * 2 + (col_count as i64) * max_cell_w;
        let mut cur_y = cfg.margin + cfg.title_h + meta_h;
        for (l, lane_spec) in spec.lanes.iter().enumerate() {
            let lane_h = cfg.lane_pad_y * 2 + (lane_max_slots[l] as i64) * lane_cell_h[l];
            layout_lanes.push(LayoutLane {
                index: l as u64,
                id: lane_spec.id.clone(),
                title: lane_spec.title.clone(),
                header: Rect {
                    x: cfg.margin,
                    y: cur_y,
                    w: cfg.header_w,
                    h: lane_h,
                },
                content: Rect {
                    x: content_x,
                    y: cur_y,
                    w: content_w,
                    h: lane_h,
                },
            });
            cur_y += lane_h;
        }
        (
            cfg.margin * 2 + cfg.header_w + content_w,
            cur_y + cfg.margin,
        )
    } else {
        let content_h = cfg.lane_pad_y * 2 + (col_count as i64) * max_cell_h;
        let header_y = cfg.margin + cfg.title_h + meta_h;
        let mut cur_x = cfg.margin;
        for (l, lane_spec) in spec.lanes.iter().enumerate() {
            let lane_w = cfg.lane_pad_x * 2 + (lane_max_slots[l] as i64) * lane_cell_w[l];
            layout_lanes.push(LayoutLane {
                index: l as u64,
                id: lane_spec.id.clone(),
                title: lane_spec.title.clone(),
                header: Rect {
                    x: cur_x,
                    y: header_y,
                    w: lane_w,
                    h: cfg.header_h,
                },
                content: Rect {
                    x: cur_x,
                    y: content_y,
                    w: lane_w,
                    h: content_h,
                },
            });
            cur_x += lane_w;
        }
        let w = if lane_count == 0 {
            cfg.margin * 2 + cfg.lane_pad_x * 2 + max_cell_w
        } else {
            cur_x + cfg.margin
        };
        (w, content_y + content_h + cfg.margin)
    };

    let mut layout_nodes = Vec::with_capacity(node_count);
    for i in 0..node_count {
        let lane_idx = if lane_count == 0 {
            0
        } else {
            (spec.nodes[i].lane as usize).min(lane_count - 1)
        };
        let col_idx = cols[i];
        let slot_idx = node_slots[i];
        let nw = node_ws[i];
        let nh = node_hs[i];
        let (nx, ny) = if is_horiz {
            let row_h = if lane_count > 0 {
                lane_cell_h[lane_idx]
            } else {
                max_cell_h
            };
            let lane_top = if lane_count > 0 {
                layout_lanes[lane_idx].content.y
            } else {
                cfg.margin + cfg.title_h + meta_h
            };
            let cell_x = content_x + cfg.lane_pad_x + (col_idx as i64) * max_cell_w;
            let cell_y = lane_top + cfg.lane_pad_y + (slot_idx as i64) * row_h;
            (cell_x + (max_cell_w - nw) / 2, cell_y + (row_h - nh) / 2)
        } else {
            let col_w = if lane_count > 0 {
                lane_cell_w[lane_idx]
            } else {
                max_cell_w
            };
            let lane_left = if lane_count > 0 {
                layout_lanes[lane_idx].content.x
            } else {
                cfg.margin
            };
            let cell_x = lane_left + cfg.lane_pad_x + (slot_idx as i64) * col_w;
            let cell_y = content_y + cfg.lane_pad_y + (col_idx as i64) * max_cell_h;
            (cell_x + (col_w - nw) / 2, cell_y + (max_cell_h - nh) / 2)
        };
        layout_nodes.push(LayoutNode {
            index: i as u64,
            id: spec.nodes[i].id.clone(),
            lane: lane_idx as u64,
            col: col_idx,
            kind: spec.nodes[i].kind,
            label: spec.nodes[i].label.clone(),
            rect: Rect {
                x: nx,
                y: ny,
                w: nw,
                h: nh,
            },
        });
    }

    let routed_edges = route_all_edges(
        spec.direction,
        &layout_lanes,
        &layout_nodes,
        &spec.edges,
        canvas_w,
        canvas_h,
        cfg,
    );
    LayoutResult {
        schema_version: spec.schema_version.clone(),
        title: spec.title.clone(),
        crossing_style: spec.crossing_style,
        theme: spec.theme.clone().unwrap_or_default(),
        metadata: spec.metadata.clone(),
        width: canvas_w,
        height: canvas_h,
        lanes: layout_lanes,
        nodes: layout_nodes,
        edges: routed_edges,
    }
}
