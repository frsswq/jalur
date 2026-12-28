//! Obstacle- and degree-aware port selection for orthogonal connector routing.

use crate::layout::choose_ports;
use crate::types::{Direction, LayoutNode, NodeKind, Point, PortSide, Rect, Segment, port_point};

fn ray_clears_obstacles(
    a: Point,
    b: Point,
    obstacles: &[Rect],
    skip_a: usize,
    skip_b: usize,
) -> bool {
    if a == b {
        return true;
    }
    let seg = Segment { a, b };
    for (i, &r) in obstacles.iter().enumerate() {
        if i == skip_a || i == skip_b {
            continue;
        }
        let padded = Rect {
            x: r.x - 1,
            y: r.y - 1,
            w: r.w + 2,
            h: r.h + 2,
        };
        if seg.pierces_rect_interior(padded) {
            return false;
        }
    }
    true
}

fn l_ports_clear(
    from_node: &LayoutNode,
    to_node: &LayoutNode,
    fp: PortSide,
    tp: PortSide,
    obstacles: &[Rect],
) -> bool {
    let sp = port_point(from_node.rect, fp);
    let ep = port_point(to_node.rect, tp);
    let fp_horiz = matches!(fp, PortSide::Left | PortSide::Right);
    if fp_horiz == matches!(tp, PortSide::Left | PortSide::Right) {
        return false;
    }
    let corner = if fp_horiz {
        Point { x: ep.x, y: sp.y }
    } else {
        Point { x: sp.x, y: ep.y }
    };

    let fp_ok = match fp {
        PortSide::Right => corner.x > sp.x,
        PortSide::Left => corner.x < sp.x,
        PortSide::Bottom => corner.y > sp.y,
        PortSide::Top => corner.y < sp.y,
    };
    let tp_ok = match tp {
        PortSide::Left => corner.x < ep.x,
        PortSide::Right => corner.x > ep.x,
        PortSide::Top => corner.y < ep.y,
        PortSide::Bottom => corner.y > ep.y,
    };
    let skip_a = from_node.index as usize;
    let skip_b = to_node.index as usize;
    fp_ok
        && tp_ok
        && ray_clears_obstacles(sp, corner, obstacles, skip_a, skip_b)
        && ray_clears_obstacles(corner, ep, obstacles, skip_a, skip_b)
}

const fn pick_first_clear(
    prefer_l1: bool,
    l1: (PortSide, PortSide),
    l2: (PortSide, PortSide),
    l1_ok: bool,
    l2_ok: bool,
) -> Option<(PortSide, PortSide)> {
    if prefer_l1 {
        if l1_ok {
            Some(l1)
        } else if l2_ok {
            Some(l2)
        } else {
            None
        }
    } else if l2_ok {
        Some(l2)
    } else if l1_ok {
        Some(l1)
    } else {
        None
    }
}

/// Obstacle- and degree-aware port selection that upgrades default quadrant ports to
/// unobstructed 1-bend L-paths on splits, merges, and cross-lane jumps, and routes
/// backward cycle arcs on the less congested side of their lane.
pub(crate) fn choose_smart_ports(
    direction: Direction,
    nodes: &[LayoutNode],
    obstacles: &[Rect],
    out_fwd: &[u64],
    in_fwd: &[u64],
    out_same_row: &[u64],
    in_same_row: &[u64],
    from_idx: usize,
    to_idx: usize,
    from_override: Option<PortSide>,
    to_override: Option<PortSide>,
) -> (PortSide, PortSide) {
    let u = &nodes[from_idx];
    let v = &nodes[to_idx];
    let base = choose_ports(direction, u, v, from_override, to_override);
    if from_override.is_some() || to_override.is_some() {
        return base;
    }

    let is_horiz = direction == Direction::Horizontal;
    let delta = if is_horiz {
        (v.rect.y + v.rect.h / 2) - (u.rect.y + u.rect.h / 2)
    } else {
        (v.rect.x + v.rect.w / 2) - (u.rect.x + u.rect.w / 2)
    };

    if v.col > u.col && delta.abs() > 2 {
        let (l1, l2, straight) = if is_horiz {
            if delta > 0 {
                (
                    (PortSide::Bottom, PortSide::Left),
                    (PortSide::Right, PortSide::Top),
                    (PortSide::Right, PortSide::Left),
                )
            } else {
                (
                    (PortSide::Top, PortSide::Left),
                    (PortSide::Right, PortSide::Bottom),
                    (PortSide::Right, PortSide::Left),
                )
            }
        } else if delta > 0 {
            (
                (PortSide::Right, PortSide::Top),
                (PortSide::Bottom, PortSide::Left),
                (PortSide::Bottom, PortSide::Top),
            )
        } else {
            (
                (PortSide::Left, PortSide::Top),
                (PortSide::Bottom, PortSide::Right),
                (PortSide::Bottom, PortSide::Top),
            )
        };
        let l1_ok = l_ports_clear(u, v, l1.0, l1.1, obstacles);
        let l2_ok = l_ports_clear(u, v, l2.0, l2.1, obstacles);

        if u.lane == v.lane {
            let u_split = out_fwd[from_idx] >= 2 || u.kind == NodeKind::Decision;
            let v_merge = in_fwd[to_idx] >= 2;
            let prefer_l1 = if u_split && !v_merge {
                true
            } else if (v_merge && !u_split) || in_same_row[to_idx] > 0 {
                false
            } else {
                out_fwd[from_idx] >= in_fwd[to_idx]
            };
            return pick_first_clear(prefer_l1, l1, l2, l1_ok, l2_ok).unwrap_or(straight);
        }
        if let Some(p) = pick_first_clear(in_same_row[to_idx] == 0, l1, l2, l1_ok, l2_ok) {
            return p;
        }
        return if out_same_row[from_idx] > 0 {
            l1
        } else {
            straight
        };
    }

    // Same-lane backward cycle arc: pick the less congested side of the lane.
    if u.lane == v.lane && v.col < u.col {
        let lo_edge = if is_horiz {
            u.rect.y.min(v.rect.y)
        } else {
            u.rect.x.min(v.rect.x)
        };
        let hi_edge = if is_horiz {
            (u.rect.y + u.rect.h).max(v.rect.y + v.rect.h)
        } else {
            (u.rect.x + u.rect.w).max(v.rect.x + v.rect.w)
        };
        let mut neg_cnt = 0u64;
        let mut pos_cnt = 0u64;
        for (i, nd) in nodes.iter().enumerate() {
            if i == from_idx || i == to_idx || nd.lane != u.lane || nd.col < v.col || nd.col > u.col
            {
                continue;
            }
            let nd_lo = if is_horiz { nd.rect.y } else { nd.rect.x };
            let nd_hi = if is_horiz {
                nd.rect.y + nd.rect.h
            } else {
                nd.rect.x + nd.rect.w
            };
            if nd_hi <= lo_edge {
                neg_cnt += 1;
            } else if nd_lo >= hi_edge {
                pos_cnt += 1;
            }
        }
        if is_horiz {
            return if neg_cnt < pos_cnt {
                (PortSide::Top, PortSide::Top)
            } else {
                (PortSide::Bottom, PortSide::Bottom)
            };
        }
        return if neg_cnt < pos_cnt {
            (PortSide::Left, PortSide::Left)
        } else {
            (PortSide::Right, PortSide::Right)
        };
    }
    base
}
