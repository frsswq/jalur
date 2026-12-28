//! Indexed binary-heap orthogonal A* leg router with bend/crossing penalties and reusable scratch.

use crate::route::grid::{
    RouteGridIndex, RoutePolicy, find_coord, indexed_unit_step_penalty, occ_list_allows,
    vertex_cross_penalty,
};
use crate::types::{Point, PortSide};

/// Turn penalty in grid units so the router prefers clean minimal-bend paths.
pub const BEND_COST: i64 = 120;

/// Crossing penalty for crossing an unrelated routed connector perpendicularly.
pub const CROSS_COST: i64 = 320;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct HeapEntry {
    f: i64,
    g: i64,
    state: usize,
    cx: u32,
    cy: u32,
}

/// Reusable generation-stamped buffers for zero-reallocation A* searches across edges.
pub struct RouterScratch {
    g_cost: Vec<i64>,
    parent: Vec<usize>,
    seen_gen: Vec<u64>,
    cur_gen: u64,
    heap: Vec<HeapEntry>,
}

impl RouterScratch {
    /// Allocates a fresh scratch workspace sized for `num_states` search states.
    pub fn new(num_states: usize) -> Self {
        Self {
            g_cost: vec![0; num_states],
            parent: vec![0; num_states],
            seen_gen: vec![0; num_states],
            cur_gen: 0,
            heap: Vec::with_capacity(256),
        }
    }

    /// Advances the generation counter and clears the open heap without freeing storage.
    pub fn reset(&mut self, num_states: usize) {
        if self.g_cost.len() < num_states {
            self.g_cost = vec![0; num_states];
            self.parent = vec![0; num_states];
            self.seen_gen = vec![0; num_states];
            self.cur_gen = 1;
        } else {
            self.cur_gen = self.cur_gen.wrapping_add(1);
            if self.cur_gen == 0 {
                self.seen_gen.fill(0);
                self.cur_gen = 1;
            }
        }
        self.heap.clear();
    }
}

#[inline]
const fn heap_less(a: HeapEntry, b: HeapEntry) -> bool {
    a.f < b.f || (a.f == b.f && a.g < b.g)
}

fn heap_push(h: &mut Vec<HeapEntry>, item: HeapEntry) {
    let mut i = h.len();
    h.push(item);
    while i > 0 {
        let p = (i - 1) >> 1;
        if heap_less(item, h[p]) {
            h[i] = h[p];
            i = p;
        } else {
            break;
        }
    }
    h[i] = item;
}

fn heap_pop(h: &mut Vec<HeapEntry>) -> Option<HeapEntry> {
    if h.is_empty() {
        return None;
    }
    let top = h[0];
    let Some(tail) = h.pop() else {
        return Some(top);
    };
    let n = h.len();
    if n == 0 {
        return Some(top);
    }
    let mut i = 0usize;
    let half = n >> 1;
    while i < half {
        let left = (i << 1) + 1;
        let right = left + 1;
        let best = if right < n && heap_less(h[right], h[left]) {
            right
        } else {
            left
        };
        if !heap_less(h[best], tail) {
            break;
        }
        h[i] = h[best];
        i = best;
    }
    h[i] = tail;
    Some(top)
}

#[inline]
const fn opposite_dir(a: usize, b: usize) -> bool {
    (a ^ b) == 1
}

pub(crate) const fn port_outward_dir(side: PortSide) -> usize {
    match side {
        PortSide::Right => 0,
        PortSide::Left => 1,
        PortSide::Bottom => 2,
        PortSide::Top => 3,
    }
}

pub(crate) const fn port_inward_dir(side: PortSide) -> usize {
    match side {
        PortSide::Left => 0,
        PortSide::Right => 1,
        PortSide::Top => 2,
        PortSide::Bottom => 3,
    }
}

/// Exact admissible and consistent heuristic combining Manhattan distance with minimum remaining
/// bend cost from `(x, y)` moving in `dir` to `(dst_x, dst_y)` with optional arrival `goal_dir`.
fn astar_heuristic(x: i64, y: i64, dir: usize, dst_x: i64, dst_y: i64, goal_dir: usize) -> i64 {
    let dx = dst_x - x;
    let dy = dst_y - y;
    if dx == 0 && dy == 0 {
        return 0;
    }
    let manh = dx.abs() + dy.abs();
    let min_bends = if dx == 0 || dy == 0 {
        let need = match dx.cmp(&0) {
            std::cmp::Ordering::Equal => {
                if dy > 0 {
                    2
                } else {
                    3
                }
            }
            std::cmp::Ordering::Greater => 0,
            std::cmp::Ordering::Less => 1,
        };
        if dir == need {
            if goal_dir == 4 || goal_dir == need {
                0
            } else if opposite_dir(need, goal_dir) {
                2
            } else {
                1
            }
        } else if opposite_dir(dir, need) {
            2
        } else if goal_dir == 4 || goal_dir == need {
            1
        } else {
            2
        }
    } else {
        let hx = usize::from(dx <= 0);
        let vy = if dy > 0 { 2 } else { 3 };
        if dir == hx || dir == vy {
            if goal_dir == 4 || (goal_dir != dir && (goal_dir == hx || goal_dir == vy)) {
                1
            } else {
                2
            }
        } else {
            2
        }
    };
    manh + min_bends * BEND_COST
}

/// Verifies whether an axis-aligned 0-bend straight leg between `(sx, sy)` and `(tx, ty)` has
/// zero obstacles, zero disallowed overlaps, and zero crossings.
fn straight_leg_free(
    xs: &[i64],
    ys: &[i64],
    sx: usize,
    sy: usize,
    tx: usize,
    ty: usize,
    grid: &RouteGridIndex,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
    init_dir: usize,
    goal_dir: usize,
) -> bool {
    let w = grid.w;
    if sy == ty {
        let ndir = usize::from(tx <= sx);
        if (init_dir != 4 && init_dir != ndir) || (goal_dir != 4 && goal_dir != ndir) {
            return false;
        }
        let (x_lo, x_hi) = if sx < tx { (sx, tx) } else { (tx, sx) };
        let row_off = sy * w;
        let y_val = ys[sy];
        for x in x_lo..x_hi {
            let Some(ex) = indexed_unit_step_penalty(
                grid,
                true,
                row_off + x,
                Point { x: xs[x], y: y_val },
                Point {
                    x: xs[x + 1],
                    y: y_val,
                },
                edge_start,
                edge_end,
                policy,
            ) else {
                return false;
            };
            if ex != 0 {
                return false;
            }
        }
        let v_lo = if init_dir == ndir { x_lo } else { x_lo + 1 };
        let v_hi = if goal_dir == ndir { x_hi + 1 } else { x_hi };
        for x in v_lo..v_hi {
            if (x == sx && init_dir != ndir) || (x == tx && goal_dir != ndir) {
                continue;
            }
            if vertex_cross_penalty(grid, true, row_off + x, edge_start, edge_end, policy) != 0 {
                return false;
            }
        }
        true
    } else if sx == tx {
        let ndir = if ty > sy { 2 } else { 3 };
        if (init_dir != 4 && init_dir != ndir) || (goal_dir != 4 && goal_dir != ndir) {
            return false;
        }
        let (y_lo, y_hi) = if sy < ty { (sy, ty) } else { (ty, sy) };
        let x_val = xs[sx];
        for y in y_lo..y_hi {
            let Some(ex) = indexed_unit_step_penalty(
                grid,
                false,
                y * w + sx,
                Point { x: x_val, y: ys[y] },
                Point {
                    x: x_val,
                    y: ys[y + 1],
                },
                edge_start,
                edge_end,
                policy,
            ) else {
                return false;
            };
            if ex != 0 {
                return false;
            }
        }
        let v_lo = if init_dir == ndir { y_lo } else { y_lo + 1 };
        let v_hi = if goal_dir == ndir { y_hi + 1 } else { y_hi };
        for y in v_lo..v_hi {
            if (y == sy && init_dir != ndir) || (y == ty && goal_dir != ndir) {
                continue;
            }
            if vertex_cross_penalty(grid, false, y * w + sx, edge_start, edge_end, policy) != 0 {
                return false;
            }
        }
        true
    } else {
        false
    }
}

/// Internal directed A* leg router supporting exact stub entry/exit turn costs,
/// 4-direction bit-shifted state encoding, consistent bend-aware heuristic, and 0/1-bend fast paths.
pub(crate) fn route_leg_astar_directed(
    xs: &[i64],
    ys: &[i64],
    src: Point,
    dst: Point,
    grid: &RouteGridIndex,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
    init_dir: usize,
    goal_dir: usize,
    scratch: &mut RouterScratch,
) -> Option<Vec<Point>> {
    if src == dst {
        return Some(vec![src]);
    }
    let sx = find_coord(xs, src.x)?;
    let sy = find_coord(ys, src.y)?;
    let tx = find_coord(xs, dst.x)?;
    let ty = find_coord(ys, dst.y)?;

    if straight_leg_free(
        xs, ys, sx, sy, tx, ty, grid, edge_start, edge_end, policy, init_dir, goal_dir,
    ) {
        return Some(vec![src, dst]);
    }
    // Exact 1-bend L-path fast path: unobstructed 0-crossing L achieves the exact lower bound.
    if sx != tx && sy != ty {
        if straight_leg_free(
            xs, ys, sx, sy, tx, sy, grid, edge_start, edge_end, policy, init_dir, 4,
        ) && straight_leg_free(
            xs, ys, tx, sy, tx, ty, grid, edge_start, edge_end, policy, 4, goal_dir,
        ) {
            return Some(vec![src, Point { x: dst.x, y: src.y }, dst]);
        }
        if straight_leg_free(
            xs, ys, sx, sy, sx, ty, grid, edge_start, edge_end, policy, init_dir, 4,
        ) && straight_leg_free(
            xs, ys, sx, ty, tx, ty, grid, edge_start, edge_end, policy, 4, goal_dir,
        ) {
            return Some(vec![src, Point { x: src.x, y: dst.y }, dst]);
        }
    }

    let w = xs.len();
    let h = ys.len();
    let num_states = (w * h) << 2;
    let start_sentinel = num_states;
    scratch.reset(num_states);
    let cur_gen = scratch.cur_gen;
    let dst_x = dst.x;
    let dst_y = dst.y;
    let src_vtx = sy * w + sx;
    let no_offgrid = grid.offgrid_placed.is_empty();
    let avoid_obs = policy.avoid_obstacles;

    // Seed outgoing neighbors directly from `src` so direction 4 never enters the state table.
    for ndir in 0..4usize {
        let valid_nb = match ndir {
            0 => sx + 1 < w,
            1 => sx > 0,
            2 => sy + 1 < h,
            _ => sy > 0,
        };
        if !valid_nb {
            continue;
        }
        let nx = match ndir {
            0 => sx + 1,
            1 => sx - 1,
            _ => sx,
        };
        let ny = match ndir {
            2 => sy + 1,
            3 => sy - 1,
            _ => sy,
        };
        let is_horiz = ndir < 2;
        let edge_cell = if is_horiz {
            sy * w + sx.min(nx)
        } else {
            sy.min(ny) * w + sx
        };
        let next_x = xs[nx];
        let next_y = ys[ny];
        let Some(extra) = indexed_unit_step_penalty(
            grid,
            is_horiz,
            edge_cell,
            src,
            Point {
                x: next_x,
                y: next_y,
            },
            edge_start,
            edge_end,
            policy,
        ) else {
            continue;
        };
        let step_len = match ndir {
            0 => next_x - src.x,
            1 => src.x - next_x,
            2 => next_y - src.y,
            _ => src.y - next_y,
        };
        let turn = if init_dir == 4 || init_dir == ndir {
            0
        } else if opposite_dir(init_dir, ndir) {
            BEND_COST * 2
        } else {
            BEND_COST
        };
        let vtx_cross = if init_dir == ndir {
            vertex_cross_penalty(grid, is_horiz, src_vtx, edge_start, edge_end, policy)
        } else {
            0
        };
        let goal_extra = if nx == tx && ny == ty && goal_dir != 4 {
            if ndir == goal_dir {
                vertex_cross_penalty(grid, is_horiz, ny * w + nx, edge_start, edge_end, policy)
            } else if opposite_dir(ndir, goal_dir) {
                BEND_COST * 2
            } else {
                BEND_COST
            }
        } else {
            0
        };
        let ng = step_len + turn + extra + vtx_cross + goal_extra;
        let nstate = ((ny * w + nx) << 2) | ndir;
        scratch.seen_gen[nstate] = cur_gen;
        scratch.g_cost[nstate] = ng;
        scratch.parent[nstate] = start_sentinel;
        let h_est = astar_heuristic(next_x, next_y, ndir, dst_x, dst_y, goal_dir);
        heap_push(
            &mut scratch.heap,
            HeapEntry {
                f: ng + h_est,
                g: ng,
                state: nstate,
                cx: nx as u32,
                cy: ny as u32,
            },
        );
    }

    let mut goal_state = None;
    while let Some(cur) = heap_pop(&mut scratch.heap) {
        if cur.g > scratch.g_cost[cur.state] {
            continue;
        }
        let cx = cur.cx as usize;
        let cy = cur.cy as usize;
        if cx == tx && cy == ty {
            goal_state = Some(cur.state);
            break;
        }

        let dir = cur.state & 3;
        let cur_vtx = cur.state >> 2;
        let cur_x = xs[cx];
        let cur_y = ys[cy];
        let cur_pt = Point { x: cur_x, y: cur_y };

        for ndir in 0..4usize {
            if opposite_dir(dir, ndir) {
                continue;
            }
            let valid_nb = match ndir {
                0 => cx + 1 < w,
                1 => cx > 0,
                2 => cy + 1 < h,
                _ => cy > 0,
            };
            if !valid_nb {
                continue;
            }
            let nx = match ndir {
                0 => cx + 1,
                1 => cx - 1,
                _ => cx,
            };
            let ny = match ndir {
                2 => cy + 1,
                3 => cy - 1,
                _ => cy,
            };
            let is_horiz = ndir < 2;
            let edge_cell = if is_horiz {
                cy * w + cx.min(nx)
            } else {
                cy.min(ny) * w + cx
            };
            let next_x = xs[nx];
            let next_y = ys[ny];
            let extra = if no_offgrid {
                let blocked = if is_horiz {
                    grid.h_blocked[edge_cell]
                } else {
                    grid.v_blocked[edge_cell]
                };
                if avoid_obs && blocked {
                    continue;
                }
                let occ_h = if is_horiz {
                    grid.h_occ_head[edge_cell]
                } else {
                    grid.v_occ_head[edge_cell]
                };
                if occ_h >= 0 && !occ_list_allows(grid, occ_h, edge_start, edge_end, policy) {
                    continue;
                }
                0
            } else {
                let Some(ex) = indexed_unit_step_penalty(
                    grid,
                    is_horiz,
                    edge_cell,
                    cur_pt,
                    Point {
                        x: next_x,
                        y: next_y,
                    },
                    edge_start,
                    edge_end,
                    policy,
                ) else {
                    continue;
                };
                ex
            };

            let step_len = match ndir {
                0 => next_x - cur_x,
                1 => cur_x - next_x,
                2 => next_y - cur_y,
                _ => cur_y - next_y,
            };
            let turn = if dir == ndir { 0 } else { BEND_COST };
            let vtx_cross = if dir == ndir {
                vertex_cross_penalty(grid, is_horiz, cur_vtx, edge_start, edge_end, policy)
            } else {
                0
            };
            let goal_extra = if nx == tx && ny == ty && goal_dir != 4 {
                if ndir == goal_dir {
                    vertex_cross_penalty(grid, is_horiz, ny * w + nx, edge_start, edge_end, policy)
                } else if opposite_dir(ndir, goal_dir) {
                    BEND_COST * 2
                } else {
                    BEND_COST
                }
            } else {
                0
            };

            let ng = cur.g + step_len + turn + extra + vtx_cross + goal_extra;
            let nstate = ((ny * w + nx) << 2) | ndir;
            if scratch.seen_gen[nstate] != cur_gen || ng < scratch.g_cost[nstate] {
                scratch.seen_gen[nstate] = cur_gen;
                scratch.g_cost[nstate] = ng;
                scratch.parent[nstate] = cur.state;
                let h_est = astar_heuristic(next_x, next_y, ndir, dst_x, dst_y, goal_dir);
                heap_push(
                    &mut scratch.heap,
                    HeapEntry {
                        f: ng + h_est,
                        g: ng,
                        state: nstate,
                        cx: nx as u32,
                        cy: ny as u32,
                    },
                );
            }
        }
    }

    let gs = goal_state?;
    let mut rev = Vec::new();
    let mut cur = gs;
    while cur != start_sentinel {
        let cell = cur >> 2;
        rev.push(Point {
            x: xs[cell % w],
            y: ys[cell / w],
        });
        cur = scratch.parent[cur];
    }
    rev.push(src);
    rev.reverse();
    Some(rev)
}

/// Routes one leg from `src` to `dst` on `(xs, ys)` using A* with turn penalty and `RouteGridIndex`.
pub fn route_leg_astar(
    xs: &[i64],
    ys: &[i64],
    src: Point,
    dst: Point,
    grid: &RouteGridIndex,
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
    scratch: &mut RouterScratch,
) -> Option<Vec<Point>> {
    route_leg_astar_directed(
        xs, ys, src, dst, grid, edge_start, edge_end, policy, 4, 4, scratch,
    )
}
