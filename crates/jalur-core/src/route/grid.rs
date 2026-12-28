//! Spatial visibility-grid indexing, polyline simplification, port stubs, and jump-hop detection.

use crate::route::CROSS_COST;
use crate::types::{
    LayoutLane, LayoutNode, Point, PortSide, Rect, RoutedEdge, Segment, edges_share_endpoint,
};

/// Routing rules controlling obstacle avoidance and shared-endpoint trunk merging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutePolicy {
    pub allow_shared_merge: bool,
    pub avoid_obstacles: bool,
}

impl Default for RoutePolicy {
    fn default() -> Self {
        Self {
            allow_shared_merge: true,
            avoid_obstacles: true,
        }
    }
}

/// One already-routed segment tagged with its edge's endpoints for trunk-merging checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedSegment {
    pub seg: Segment,
    pub edge_start: Point,
    pub edge_end: Point,
}

/// Sorts and deduplicates coordinate lines in place.
pub(crate) fn sort_unique(mut vals: Vec<i64>) -> Vec<i64> {
    vals.sort_unstable();
    vals.dedup();
    vals
}

/// Binary searches for `target` in sorted `xs`.
pub(crate) fn find_coord(xs: &[i64], target: i64) -> Option<usize> {
    xs.binary_search(&target).ok()
}

/// Collapses consecutive duplicate points, 180-degree collinear spikes, and redundant
/// collinear middle points. Preserves exact endpoints and every point present in `keep`.
pub fn simplify_polyline(pts: &[Point], keep: &[Point]) -> Vec<Point> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut cur_pts = pts.to_vec();
    loop {
        let mut dedup: Vec<Point> = Vec::with_capacity(cur_pts.len());
        for &p in &cur_pts {
            if dedup.last().copied() != Some(p) {
                dedup.push(p);
            }
        }
        if dedup.len() <= 2 {
            return dedup;
        }

        let mut out = Vec::with_capacity(dedup.len());
        out.push(dedup[0]);
        for i in 1..(dedup.len() - 1) {
            let prev = out[out.len() - 1];
            let cur = dedup[i];
            let next = dedup[i + 1];
            let same_line =
                (prev.x == cur.x && cur.x == next.x) || (prev.y == cur.y && cur.y == next.y);
            if keep.contains(&cur) || !same_line {
                out.push(cur);
            }
        }
        let last_pt = dedup[dedup.len() - 1];
        if out.last().copied() != Some(last_pt) {
            out.push(last_pt);
        }
        if out.len() <= 1 {
            return dedup;
        }
        if out.len() == cur_pts.len() {
            return out;
        }
        cur_pts = out;
    }
}

/// Precomputed spatial grid-edge index for `O(1)` obstacle and collinear-overlap checks
/// during A* routing on `(xs, ys)`.
pub struct RouteGridIndex {
    pub w: usize,
    pub h: usize,
    pub h_blocked: Vec<bool>,
    pub v_blocked: Vec<bool>,
    pub h_occ_head: Vec<i64>,
    pub v_occ_head: Vec<i64>,
    pub occ_edge: Vec<usize>,
    pub occ_next: Vec<i64>,
    pub h_thru_head: Vec<i64>,
    pub v_thru_head: Vec<i64>,
    pub thru_edge: Vec<usize>,
    pub thru_next: Vec<i64>,
    pub edge_starts: Vec<Point>,
    pub edge_ends: Vec<Point>,
    pub offgrid_placed: Vec<PlacedSegment>,
}

fn lower_bound(vals: &[i64], target: i64) -> usize {
    vals.partition_point(|&v| v < target)
}

fn upper_bound(vals: &[i64], target: i64) -> usize {
    vals.partition_point(|&v| v <= target)
}

/// Index range `[lo, hi)` of unit intervals `(vals[i], vals[i+1])` intersecting `(v0, v1)`.
fn unit_span_range(vals: &[i64], v0: i64, v1: i64) -> (usize, usize) {
    let n = vals.len();
    if n < 2 {
        return (0, 0);
    }
    let after = upper_bound(vals, v0);
    let lo = after.saturating_sub(1);
    let hi_raw = lower_bound(vals, v1);
    let hi = hi_raw.min(n - 1);
    (lo, hi)
}

impl RouteGridIndex {
    /// Builds a `RouteGridIndex` from sorted visibility grid lines `(xs, ys)` and `obstacles`.
    pub fn new(xs: &[i64], ys: &[i64], obstacles: &[Rect]) -> Self {
        let w = xs.len();
        let h = ys.len();
        let total = w * h;
        let mut h_blocked = vec![false; total];
        let mut v_blocked = vec![false; total];

        for &r in obstacles {
            let rx0 = r.x;
            let rx1 = r.x + r.w;
            let ry0 = r.y;
            let ry1 = r.y + r.h;
            if rx1 <= rx0 || ry1 <= ry0 {
                continue;
            }

            if w >= 2 && h >= 1 {
                let y_lo = upper_bound(ys, ry0);
                let y_hi = lower_bound(ys, ry1);
                let (x_lo, x_hi) = unit_span_range(xs, rx0, rx1);
                for y in y_lo..y_hi {
                    let row_off = y * w;
                    for x in x_lo..x_hi {
                        if xs[x] < rx1 && xs[x + 1] > rx0 {
                            h_blocked[row_off + x] = true;
                        }
                    }
                }
            }
            if w >= 1 && h >= 2 {
                let x_lo = upper_bound(xs, rx0);
                let x_hi = lower_bound(xs, rx1);
                let (y_lo, y_hi) = unit_span_range(ys, ry0, ry1);
                for y in y_lo..y_hi {
                    if ys[y] < ry1 && ys[y + 1] > ry0 {
                        let row_off = y * w;
                        for x in x_lo..x_hi {
                            v_blocked[row_off + x] = true;
                        }
                    }
                }
            }
        }

        Self {
            w,
            h,
            h_blocked,
            v_blocked,
            h_occ_head: vec![-1; total],
            v_occ_head: vec![-1; total],
            occ_edge: Vec::with_capacity(512),
            occ_next: Vec::with_capacity(512),
            h_thru_head: vec![-1; total],
            v_thru_head: vec![-1; total],
            thru_edge: Vec::with_capacity(512),
            thru_next: Vec::with_capacity(512),
            edge_starts: Vec::with_capacity(128),
            edge_ends: Vec::with_capacity(128),
            offgrid_placed: Vec::new(),
        }
    }

    /// Clears all recorded edge occupancy while preserving static obstacle bitmaps across passes.
    pub(crate) fn clear_edges(&mut self) {
        self.h_occ_head.fill(-1);
        self.v_occ_head.fill(-1);
        self.h_thru_head.fill(-1);
        self.v_thru_head.fill(-1);
        self.occ_edge.clear();
        self.occ_next.clear();
        self.thru_edge.clear();
        self.thru_next.clear();
        self.edge_starts.clear();
        self.edge_ends.clear();
        self.offgrid_placed.clear();
    }

    /// Registers an edge's routed orthogonal segments into the spatial grid-edge occupancy index.
    pub fn record_edge(
        &mut self,
        xs: &[i64],
        ys: &[i64],
        pts: &[Point],
        edge_start: Point,
        edge_end: Point,
    ) {
        let eid = self.edge_starts.len();
        self.edge_starts.push(edge_start);
        self.edge_ends.push(edge_end);
        if pts.len() < 2 {
            return;
        }
        let w = self.w;
        let h = self.h;

        for pair in pts.windows(2) {
            let seg = Segment {
                a: pair[0],
                b: pair[1],
            };
            if seg.is_horizontal() {
                let Some(yi) = find_coord(ys, seg.a.y) else {
                    self.offgrid_placed.push(PlacedSegment {
                        seg,
                        edge_start,
                        edge_end,
                    });
                    continue;
                };
                if w < 2 {
                    continue;
                }
                let x0_v = seg.a.x.min(seg.b.x);
                let x1_v = seg.a.x.max(seg.b.x);
                let (x_lo, x_hi) = unit_span_range(xs, x0_v, x1_v);
                let row_off = yi * w;
                for x in x_lo..x_hi {
                    if xs[x] < x1_v && xs[x + 1] > x0_v {
                        let cell = row_off + x;
                        let node_idx = self.occ_edge.len() as i64;
                        self.occ_edge.push(eid);
                        self.occ_next.push(self.h_occ_head[cell]);
                        self.h_occ_head[cell] = node_idx;
                    }
                }
                for x in upper_bound(xs, x0_v)..lower_bound(xs, x1_v) {
                    let vtx = row_off + x;
                    let tidx = self.thru_edge.len() as i64;
                    self.thru_edge.push(eid);
                    self.thru_next.push(self.h_thru_head[vtx]);
                    self.h_thru_head[vtx] = tidx;
                }
            } else if seg.is_vertical() {
                let Some(xi) = find_coord(xs, seg.a.x) else {
                    self.offgrid_placed.push(PlacedSegment {
                        seg,
                        edge_start,
                        edge_end,
                    });
                    continue;
                };
                if h < 2 {
                    continue;
                }
                let y0_v = seg.a.y.min(seg.b.y);
                let y1_v = seg.a.y.max(seg.b.y);
                let (y_lo, y_hi) = unit_span_range(ys, y0_v, y1_v);
                for y in y_lo..y_hi {
                    if ys[y] < y1_v && ys[y + 1] > y0_v {
                        let cell = y * w + xi;
                        let node_idx = self.occ_edge.len() as i64;
                        self.occ_edge.push(eid);
                        self.occ_next.push(self.v_occ_head[cell]);
                        self.v_occ_head[cell] = node_idx;
                    }
                }
                for y in upper_bound(ys, y0_v)..lower_bound(ys, y1_v) {
                    let vtx = y * w + xi;
                    let tidx = self.thru_edge.len() as i64;
                    self.thru_edge.push(eid);
                    self.thru_next.push(self.v_thru_head[vtx]);
                    self.v_thru_head[vtx] = tidx;
                }
            }
        }
    }
}

pub(crate) fn occ_list_allows(
    grid: &RouteGridIndex,
    head: i64,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
) -> bool {
    let mut cur = head;
    while cur >= 0 {
        let idx = cur as usize;
        let oid = grid.occ_edge[idx];
        if !policy.allow_shared_merge
            || !edges_share_endpoint(
                edge_start,
                edge_end,
                grid.edge_starts[oid],
                grid.edge_ends[oid],
            )
        {
            return false;
        }
        cur = grid.occ_next[idx];
    }
    true
}

/// `O(1)` amortized step penalty for a single unit grid edge using `RouteGridIndex`.
pub(crate) fn indexed_unit_step_penalty(
    grid: &RouteGridIndex,
    is_horiz: bool,
    edge_cell: usize,
    cur_pt: Point,
    next_pt: Point,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
) -> Option<i64> {
    let blocked = if is_horiz {
        grid.h_blocked[edge_cell]
    } else {
        grid.v_blocked[edge_cell]
    };
    if policy.avoid_obstacles && blocked {
        return None;
    }
    let head = if is_horiz {
        grid.h_occ_head[edge_cell]
    } else {
        grid.v_occ_head[edge_cell]
    };
    if head >= 0 && !occ_list_allows(grid, head, edge_start, edge_end, policy) {
        return None;
    }
    if grid.offgrid_placed.is_empty() {
        return Some(0);
    }

    let seg = Segment {
        a: cur_pt,
        b: next_pt,
    };
    let mut extra = 0i64;
    for ps in &grid.offgrid_placed {
        let shared = policy.allow_shared_merge
            && edges_share_endpoint(edge_start, edge_end, ps.edge_start, ps.edge_end);
        if seg.collinear_overlap_strict(ps.seg) {
            if !shared {
                return None;
            }
        } else if !shared && seg.proper_cross_point(ps.seg).is_some() {
            extra += CROSS_COST;
        }
    }
    Some(extra)
}

/// Checks whether a grid-aligned orthogonal segment (such as a port stub) is allowed by `grid`.
pub(crate) fn indexed_segment_allowed(
    grid: &RouteGridIndex,
    xs: &[i64],
    ys: &[i64],
    seg: Segment,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
) -> bool {
    if seg.is_horizontal() {
        let Some(yi) = find_coord(ys, seg.a.y) else {
            return false;
        };
        let Some(x0) = find_coord(xs, seg.a.x.min(seg.b.x)) else {
            return false;
        };
        let Some(x1) = find_coord(xs, seg.a.x.max(seg.b.x)) else {
            return false;
        };
        let row_off = yi * grid.w;
        for x in x0..x1 {
            if indexed_unit_step_penalty(
                grid,
                true,
                row_off + x,
                Point {
                    x: xs[x],
                    y: ys[yi],
                },
                Point {
                    x: xs[x + 1],
                    y: ys[yi],
                },
                edge_start,
                edge_end,
                policy,
            )
            .is_none()
            {
                return false;
            }
        }
        true
    } else if seg.is_vertical() {
        let Some(xi) = find_coord(xs, seg.a.x) else {
            return false;
        };
        let Some(y0) = find_coord(ys, seg.a.y.min(seg.b.y)) else {
            return false;
        };
        let Some(y1) = find_coord(ys, seg.a.y.max(seg.b.y)) else {
            return false;
        };
        for y in y0..y1 {
            if indexed_unit_step_penalty(
                grid,
                false,
                y * grid.w + xi,
                Point {
                    x: xs[xi],
                    y: ys[y],
                },
                Point {
                    x: xs[xi],
                    y: ys[y + 1],
                },
                edge_start,
                edge_end,
                policy,
            )
            .is_none()
            {
                return false;
            }
        }
        true
    } else {
        false
    }
}

/// Counts unrelated perpendicular edges passing straight through grid vertex `vtx`.
pub(crate) fn vertex_cross_penalty(
    grid: &RouteGridIndex,
    is_horiz_move: bool,
    vtx: usize,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
) -> i64 {
    let head = if is_horiz_move {
        grid.v_thru_head[vtx]
    } else {
        grid.h_thru_head[vtx]
    };
    if head < 0 {
        return 0;
    }
    let mut extra = 0i64;
    let mut cur = head;
    while cur >= 0 {
        let idx = cur as usize;
        let oid = grid.thru_edge[idx];
        if !(policy.allow_shared_merge
            && edges_share_endpoint(
                edge_start,
                edge_end,
                grid.edge_starts[oid],
                grid.edge_ends[oid],
            ))
        {
            extra += CROSS_COST;
        }
        cur = grid.thru_next[idx];
    }
    extra
}

/// Builds the orthogonal routing grid coordinate lines from lanes, nodes, ports, and manual bends.
pub fn build_routing_grid(
    lanes: &[LayoutLane],
    nodes: &[LayoutNode],
    ports: &[Point],
    bends: &[Point],
    canvas_w: i64,
    canvas_h: i64,
    track_gap: i64,
) -> (Vec<i64>, Vec<i64>) {
    let mut raw_x = vec![track_gap, canvas_w - track_gap];
    let mut raw_y = vec![track_gap, canvas_h - track_gap];

    for l in lanes {
        raw_x.push(l.content.x);
        raw_x.push(l.content.x + track_gap);
        raw_x.push(l.content.x + l.content.w - track_gap);
        raw_x.push(l.content.x + l.content.w);
        raw_y.push(l.content.y);
        raw_y.push(l.content.y + track_gap);
        raw_y.push(l.content.y + l.content.h - track_gap);
        raw_y.push(l.content.y + l.content.h);
    }
    for nd in nodes {
        let r = nd.rect;
        raw_x.push(r.x - track_gap);
        raw_x.push(r.x);
        raw_x.push(r.x + r.w / 2);
        raw_x.push(r.x + r.w);
        raw_x.push(r.x + r.w + track_gap);
        raw_y.push(r.y - track_gap);
        raw_y.push(r.y);
        raw_y.push(r.y + r.h / 2);
        raw_y.push(r.y + r.h);
        raw_y.push(r.y + r.h + track_gap);
    }
    for &p in ports {
        raw_x.push(p.x);
        raw_y.push(p.y);
    }
    for &b in bends {
        raw_x.push(b.x);
        raw_y.push(b.y);
    }
    (sort_unique(raw_x), sort_unique(raw_y))
}

/// Computes the outward port stub point one `gap` outside `pt` along `side`.
pub const fn port_stub(pt: Point, side: PortSide, gap: i64) -> Point {
    match side {
        PortSide::Top => Point {
            x: pt.x,
            y: pt.y - gap,
        },
        PortSide::Right => Point {
            x: pt.x + gap,
            y: pt.y,
        },
        PortSide::Bottom => Point {
            x: pt.x,
            y: pt.y + gap,
        },
        PortSide::Left => Point {
            x: pt.x - gap,
            y: pt.y,
        },
    }
}

/// Computes interior perpendicular crossing points for each routed edge.
/// Only proper interior crossings are marked; shared-endpoint T-junctions never receive hops.
pub fn compute_jump_hops(edges: &mut [RoutedEdge]) {
    let n = edges.len();
    for edge in edges.iter_mut() {
        edge.hops.clear();
    }
    for i in 0..n {
        if edges[i].points.len() < 2 {
            continue;
        }
        for j in (i + 1)..n {
            if edges[j].points.len() < 2 {
                continue;
            }
            let len_i = edges[i].points.len();
            let len_j = edges[j].points.len();
            for si in 0..(len_i - 1) {
                let seg_i = Segment {
                    a: edges[i].points[si],
                    b: edges[i].points[si + 1],
                };
                for sj in 0..(len_j - 1) {
                    let seg_j = Segment {
                        a: edges[j].points[sj],
                        b: edges[j].points[sj + 1],
                    };
                    if let Some(pt) = seg_i.proper_cross_point(seg_j) {
                        if seg_i.is_horizontal() {
                            if !edges[i].hops.contains(&pt) {
                                edges[i].hops.push(pt);
                            }
                        } else if !edges[j].hops.contains(&pt) {
                            edges[j].hops.push(pt);
                        }
                    }
                }
            }
        }
    }
}
