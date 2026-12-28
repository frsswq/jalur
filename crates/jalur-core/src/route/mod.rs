//! Deterministic multi-pass orthogonal connector router with shared-endpoint trunk merging
//! and crossing-aware rip-up-and-reroute.

mod astar;
mod grid;
mod ports;

pub use astar::{BEND_COST, CROSS_COST, RouterScratch, route_leg_astar};
pub use grid::{
    PlacedSegment, RouteGridIndex, RoutePolicy, build_routing_grid, compute_jump_hops, port_stub,
    simplify_polyline,
};

use std::cmp::Ordering;

use crate::route::astar::{port_inward_dir, port_outward_dir, route_leg_astar_directed};
use crate::route::grid::indexed_segment_allowed;
use crate::route::ports::choose_smart_ports;
use crate::types::{
    Direction, EdgeKind, EdgeSpec, LayoutConfig, LayoutLane, LayoutNode, NodeKind, Point, PortSide,
    Rect, ResourceLimits, RoutedEdge, Segment, manhattan, port_point,
};

/// Attempts to route one edge with optional perpendicular port stubs.
/// Returns `(points, used_fallback)`.
fn attempt_route_edge(
    xs: &[i64],
    ys: &[i64],
    grid_idx: &RouteGridIndex,
    scratch: &mut RouterScratch,
    within_grid_budget: bool,
    start_pt: Point,
    end_pt: Point,
    fp: PortSide,
    tp: PortSide,
    s_stub: Point,
    e_stub: Point,
    manual_bends: &[Point],
    use_s_stub: bool,
    use_e_stub: bool,
) -> (Vec<Point>, bool) {
    let default_policy = RoutePolicy::default();
    let mut inner_waypoints = Vec::with_capacity(manual_bends.len() + 2);
    inner_waypoints.push(if use_s_stub { s_stub } else { start_pt });
    inner_waypoints.extend_from_slice(manual_bends);
    inner_waypoints.push(if use_e_stub { e_stub } else { end_pt });

    let mut full_pts = Vec::new();
    if use_s_stub {
        full_pts.push(start_pt);
    }
    let mut used_fallback = false;
    let leg_count = inner_waypoints.len() - 1;

    for w_idx in 0..leg_count {
        let leg_src = inner_waypoints[w_idx];
        let leg_dst = inner_waypoints[w_idx + 1];
        let leg_init_dir = if w_idx == 0 && use_s_stub {
            port_outward_dir(fp)
        } else {
            4
        };
        let leg_goal_dir = if w_idx + 1 == leg_count && use_e_stub {
            port_inward_dir(tp)
        } else {
            4
        };
        let leg_opt = if within_grid_budget {
            if leg_init_dir == 4 && leg_goal_dir == 4 {
                route_leg_astar(
                    xs,
                    ys,
                    leg_src,
                    leg_dst,
                    grid_idx,
                    start_pt,
                    end_pt,
                    default_policy,
                    scratch,
                )
            } else {
                route_leg_astar_directed(
                    xs,
                    ys,
                    leg_src,
                    leg_dst,
                    grid_idx,
                    start_pt,
                    end_pt,
                    default_policy,
                    leg_init_dir,
                    leg_goal_dir,
                    scratch,
                )
            }
        } else {
            None
        };
        let leg = if let Some(p) = leg_opt {
            p
        } else {
            used_fallback = true;
            if leg_src.x == leg_dst.x || leg_src.y == leg_dst.y {
                vec![leg_src, leg_dst]
            } else {
                vec![
                    leg_src,
                    Point {
                        x: leg_dst.x,
                        y: leg_src.y,
                    },
                    leg_dst,
                ]
            }
        };
        for pt in leg {
            if full_pts.last().copied() != Some(pt) {
                full_pts.push(pt);
            }
        }
    }
    if use_e_stub && full_pts.last().copied() != Some(end_pt) {
        full_pts.push(end_pt);
    }

    let clean = simplify_polyline(&full_pts, manual_bends);
    // Degenerate self-loop with identical ports (`start_pt == end_pt`): preserve orthogonal stub loop.
    if clean.len() < 2 && start_pt == end_pt && s_stub != start_pt {
        return (vec![start_pt, s_stub, end_pt], used_fallback);
    }
    (clean, used_fallback)
}

fn route_order_cmp(
    a_idx: usize,
    b_idx: usize,
    dists: &[i64],
    starts: &[Point],
    ends: &[Point],
    edges: &[EdgeSpec],
) -> Ordering {
    dists[a_idx]
        .cmp(&dists[b_idx])
        .then_with(|| starts[a_idx].x.cmp(&starts[b_idx].x))
        .then_with(|| starts[a_idx].y.cmp(&starts[b_idx].y))
        .then_with(|| ends[a_idx].x.cmp(&ends[b_idx].x))
        .then_with(|| ends[a_idx].y.cmp(&ends[b_idx].y))
        .then_with(|| edges[a_idx].from.cmp(&edges[b_idx].from))
        .then_with(|| edges[a_idx].to.cmp(&edges[b_idx].to))
        .then_with(|| a_idx.cmp(&b_idx))
}

/// Executes one full routing pass in `order`, reusing `grid_idx`'s static obstacle bitmap,
/// and returns routed edges in input order with the total fallback edge count.
fn run_routing_pass(
    order: &[usize],
    nodes: &[LayoutNode],
    edges: &[EdgeSpec],
    chosen_ports: &[(PortSide, PortSide)],
    starts: &[Point],
    ends: &[Point],
    xs: &[i64],
    ys: &[i64],
    within_grid_budget: bool,
    grid_idx: &mut RouteGridIndex,
    scratch: &mut RouterScratch,
    cfg: LayoutConfig,
) -> (Vec<RoutedEdge>, u64) {
    if within_grid_budget {
        grid_idx.clear_edges();
    }
    let n_edges = edges.len();
    let mut by_orig: Vec<Option<RoutedEdge>> = vec![None; n_edges];
    let mut fallback_count = 0u64;
    let default_policy = RoutePolicy::default();

    for &i in order {
        let e = &edges[i];
        let (fp, tp) = chosen_ports[i];
        let start_pt = starts[i];
        let end_pt = ends[i];
        let s_stub = port_stub(start_pt, fp, cfg.track_gap);
        let e_stub = port_stub(end_pt, tp, cfg.track_gap);

        let use_s_stub = within_grid_budget
            && indexed_segment_allowed(
                grid_idx,
                xs,
                ys,
                Segment {
                    a: start_pt,
                    b: s_stub,
                },
                start_pt,
                end_pt,
                default_policy,
            );
        let use_e_stub = within_grid_budget
            && indexed_segment_allowed(
                grid_idx,
                xs,
                ys,
                Segment {
                    a: e_stub,
                    b: end_pt,
                },
                start_pt,
                end_pt,
                default_policy,
            );

        let (mut clean_pts, mut used_fallback) = attempt_route_edge(
            xs,
            ys,
            grid_idx,
            scratch,
            within_grid_budget,
            start_pt,
            end_pt,
            fp,
            tp,
            s_stub,
            e_stub,
            &e.manual_bends,
            use_s_stub,
            use_e_stub,
        );

        if used_fallback && within_grid_budget && (use_s_stub || use_e_stub) {
            let (direct_pts, direct_fb) = attempt_route_edge(
                xs,
                ys,
                grid_idx,
                scratch,
                within_grid_budget,
                start_pt,
                end_pt,
                fp,
                tp,
                s_stub,
                e_stub,
                &e.manual_bends,
                false,
                false,
            );
            if !direct_fb {
                clean_pts = direct_pts;
                used_fallback = false;
            }
        }
        if used_fallback {
            fallback_count += 1;
        }
        grid_idx.record_edge(xs, ys, &clean_pts, start_pt, end_pt);

        let from_kind = nodes[e.from as usize].kind;
        let to_kind = nodes[e.to as usize].kind;
        let edge_kind = if from_kind == NodeKind::Annotation || to_kind == NodeKind::Annotation {
            EdgeKind::Annotation
        } else {
            EdgeKind::Flow
        };
        by_orig[i] = Some(RoutedEdge {
            index: i as u64,
            id: e.id.clone(),
            from: e.from,
            to: e.to,
            label: e.label.clone(),
            kind: edge_kind,
            from_kind,
            from_port: fp,
            to_port: tp,
            start: start_pt,
            end: end_pt,
            points: clean_pts,
            hops: Vec::new(),
            used_fallback,
        });
    }

    let routed = by_orig.into_iter().flatten().collect();
    (routed, fallback_count)
}

/// Counts exact `(total_crossings, total_bends)` and records per-edge crossing involvement.
fn audit_crossing_stats(routed: &[RoutedEdge], edge_count: usize) -> (u64, u64, Vec<u64>) {
    let n = routed.len();
    let mut per_edge = vec![0u64; edge_count];
    let mut total_cross = 0u64;
    let mut total_bends = 0u64;
    for i in 0..n {
        let len_i = routed[i].points.len();
        if len_i > 2 {
            total_bends += (len_i - 2) as u64;
        }
        if len_i < 2 {
            continue;
        }
        for j in (i + 1)..n {
            if routed[j].points.len() < 2 {
                continue;
            }
            for pair_i in routed[i].points.windows(2) {
                let seg_i = Segment {
                    a: pair_i[0],
                    b: pair_i[1],
                };
                for pair_j in routed[j].points.windows(2) {
                    let seg_j = Segment {
                        a: pair_j[0],
                        b: pair_j[1],
                    };
                    if seg_i.proper_cross_point(seg_j).is_some() {
                        total_cross += 1;
                        per_edge[routed[i].index as usize] += 1;
                        per_edge[routed[j].index as usize] += 1;
                    }
                }
            }
        }
    }
    (total_cross, total_bends, per_edge)
}

fn prioritize_indices(order: &[usize], priority_counts: &[u64]) -> Vec<usize> {
    let mut out = Vec::with_capacity(order.len());
    for &idx in order {
        if priority_counts[idx] > 0 {
            out.push(idx);
        }
    }
    for &idx in order {
        if priority_counts[idx] == 0 {
            out.push(idx);
        }
    }
    out
}

/// Routes all connectors in `edges` around `nodes` with shared-endpoint trunk merging,
/// parallel track separation, manual bend preservation, and jump-hop calculation.
pub fn route_all_edges(
    direction: Direction,
    lanes: &[LayoutLane],
    nodes: &[LayoutNode],
    edges: &[EdgeSpec],
    canvas_w: i64,
    canvas_h: i64,
    cfg: LayoutConfig,
) -> Vec<RoutedEdge> {
    let n_nodes = nodes.len();
    let obstacles: Vec<Rect> = nodes.iter().map(|nd| nd.rect).collect();

    let mut out_fwd = vec![0u64; n_nodes];
    let mut in_fwd = vec![0u64; n_nodes];
    let mut out_same_row = vec![0u64; n_nodes];
    let mut in_same_row = vec![0u64; n_nodes];
    for e in edges {
        let from = e.from as usize;
        let to = e.to as usize;
        if from < n_nodes && to < n_nodes && from != to {
            let u = &nodes[from];
            let v = &nodes[to];
            if v.col > u.col {
                out_fwd[from] += 1;
                in_fwd[to] += 1;
                if u.lane == v.lane {
                    let aligned = match direction {
                        Direction::Horizontal => {
                            ((u.rect.y + u.rect.h / 2) - (v.rect.y + v.rect.h / 2)).abs() <= 2
                        }
                        Direction::Vertical => {
                            ((u.rect.x + u.rect.w / 2) - (v.rect.x + v.rect.w / 2)).abs() <= 2
                        }
                    };
                    if aligned {
                        out_same_row[from] += 1;
                        in_same_row[to] += 1;
                    }
                }
            }
        }
    }

    let mut chosen_ports = Vec::with_capacity(edges.len());
    let mut starts = Vec::with_capacity(edges.len());
    let mut ends = Vec::with_capacity(edges.len());
    let mut dists = Vec::with_capacity(edges.len());
    let mut valid_order = Vec::with_capacity(edges.len());
    let mut port_pts = Vec::with_capacity(edges.len() * 2);
    let mut all_bends = Vec::new();

    for (i, e) in edges.iter().enumerate() {
        let from = e.from as usize;
        let to = e.to as usize;
        if from < n_nodes && to < n_nodes {
            let pair = choose_smart_ports(
                direction,
                nodes,
                &obstacles,
                &out_fwd,
                &in_fwd,
                &out_same_row,
                &in_same_row,
                from,
                to,
                e.from_port,
                e.to_port,
            );
            let sp = port_point(nodes[from].rect, pair.0);
            let ep = port_point(nodes[to].rect, pair.1);
            chosen_ports.push(pair);
            starts.push(sp);
            ends.push(ep);
            dists.push(manhattan(sp, ep));
            valid_order.push(i);
            port_pts.push(sp);
            port_pts.push(ep);
            all_bends.extend_from_slice(&e.manual_bends);
        } else {
            let zero = Point { x: 0, y: 0 };
            chosen_ports.push((PortSide::Right, PortSide::Left));
            starts.push(zero);
            ends.push(zero);
            dists.push(0);
        }
    }

    valid_order.sort_by(|&a, &b| route_order_cmp(a, b, &dists, &starts, &ends, edges));

    let (xs, ys) = build_routing_grid(
        lanes,
        nodes,
        &port_pts,
        &all_bends,
        canvas_w,
        canvas_h,
        cfg.track_gap,
    );
    let num_states = (xs.len() as u64)
        .saturating_mul(ys.len() as u64)
        .saturating_mul(4);
    let within_grid_budget = num_states <= ResourceLimits::default().max_grid_states;
    let mut grid_idx = if within_grid_budget {
        RouteGridIndex::new(&xs, &ys, &obstacles)
    } else {
        RouteGridIndex::new(&[], &[], &[])
    };
    let mut scratch = RouterScratch::new(if within_grid_budget {
        num_states as usize
    } else {
        0
    });

    let (mut routed, mut cur_fb) = run_routing_pass(
        &valid_order,
        nodes,
        edges,
        &chosen_ports,
        &starts,
        &ends,
        &xs,
        &ys,
        within_grid_budget,
        &mut grid_idx,
        &mut scratch,
        cfg,
    );

    if cur_fb > 0 && within_grid_budget {
        let mut failed_cnt = vec![0u64; edges.len()];
        for re in &routed {
            if re.used_fallback {
                failed_cnt[re.index as usize] = 1;
            }
        }
        let retry_order = prioritize_indices(&valid_order, &failed_cnt);
        let (r2, fb2) = run_routing_pass(
            &retry_order,
            nodes,
            edges,
            &chosen_ports,
            &starts,
            &ends,
            &xs,
            &ys,
            within_grid_budget,
            &mut grid_idx,
            &mut scratch,
            cfg,
        );
        if fb2 < cur_fb {
            routed = r2;
            cur_fb = fb2;
        }
    }

    if within_grid_budget && edges.len() > 1 && edges.len() <= 250 {
        let (cur_cr, cur_bends, per_edge) = audit_crossing_stats(&routed, edges.len());
        if cur_cr > 0 {
            let cr_order = prioritize_indices(&valid_order, &per_edge);
            let (r_cr, fb_cr) = run_routing_pass(
                &cr_order,
                nodes,
                edges,
                &chosen_ports,
                &starts,
                &ends,
                &xs,
                &ys,
                within_grid_budget,
                &mut grid_idx,
                &mut scratch,
                cfg,
            );
            if fb_cr <= cur_fb {
                let (cr2, bends2, _) = audit_crossing_stats(&r_cr, edges.len());
                if fb_cr < cur_fb || cr2 < cur_cr || (cr2 == cur_cr && bends2 < cur_bends) {
                    routed = r_cr;
                }
            }
        }
    }

    compute_jump_hops(&mut routed);
    routed
}
