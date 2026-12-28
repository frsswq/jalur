//! Differential A* vs. exhaustive Dijkstra oracle verification, fail-first mutation gates,
//! and large 150-node 8-lane stress verification.

use jalur_core::{
    BEND_COST, CROSS_COST, CrossingStyle, DiagramSpec, Direction, EdgeSpec, LaneSpec, LayoutConfig,
    NodeKind, NodeSpec, PlacedSegment, Point, Rect, RouteGridIndex, RoutePolicy, RouterScratch,
    Segment, audit_layout_invariants, edges_share_endpoint, layout_diagram, manhattan, render_svg,
    route_leg_astar, simplify_polyline,
};

use crate::{Rng, check};

fn find_coord_oracle(xs: &[i64], target: i64) -> Option<usize> {
    xs.iter().position(|&v| v == target)
}

fn step_penalty_oracle(
    step: Segment,
    obstacles: &[Rect],
    placed: &[PlacedSegment],
    edge_start: Point,
    edge_end: Point,
    policy: RoutePolicy,
) -> Option<i64> {
    if policy.avoid_obstacles && obstacles.iter().any(|&r| step.pierces_rect_interior(r)) {
        return None;
    }

    let mut extra = 0i64;
    for ps in placed {
        let shared = policy.allow_shared_merge
            && edges_share_endpoint(edge_start, edge_end, ps.edge_start, ps.edge_end);
        if step.collinear_overlap_strict(ps.seg) {
            if !shared {
                return None;
            }
        } else if !shared && step.proper_cross_point(ps.seg).is_some() {
            extra += CROSS_COST;
        }
    }
    Some(extra)
}

fn route_leg_oracle_cost(
    xs: &[i64],
    ys: &[i64],
    src: Point,
    dst: Point,
    obstacles: &[Rect],
    placed: &[PlacedSegment],
    edge_start: Point,
    edge_end: Point,
) -> Option<i64> {
    if src == dst {
        return Some(0);
    }
    let sx = find_coord_oracle(xs, src.x)?;
    let sy = find_coord_oracle(ys, src.y)?;
    let tx = find_coord_oracle(xs, dst.x)?;
    let ty = find_coord_oracle(ys, dst.y)?;

    let w = xs.len();
    let h = ys.len();
    let stride = 5usize;
    let n = w * h * stride;
    let inf = 1_000_000_000_000i64;
    let mut dist = vec![inf; n];
    let mut done = vec![false; n];

    let start_idx = (sy * w + sx) * stride + 4;
    dist[start_idx] = 0;

    loop {
        let mut best_s = None;
        let mut best_d = inf;
        for s in 0..n {
            if !done[s] && dist[s] < best_d {
                best_d = dist[s];
                best_s = Some(s);
            }
        }
        let cur = best_s?;
        done[cur] = true;

        let cell = cur / stride;
        let dir = cur % stride;
        let cx = cell % w;
        let cy = cell / w;
        if cx == tx && cy == ty {
            return Some(best_d);
        }

        let cur_pt = Point {
            x: xs[cx],
            y: ys[cy],
        };
        for ndir in 0..4usize {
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
            let next_pt = Point {
                x: xs[nx],
                y: ys[ny],
            };
            let seg = Segment {
                a: cur_pt,
                b: next_pt,
            };
            let Some(extra) = step_penalty_oracle(
                seg,
                obstacles,
                placed,
                edge_start,
                edge_end,
                RoutePolicy::default(),
            ) else {
                continue;
            };
            let mut vtx_cross = 0i64;
            if dir == ndir {
                let horiz = ndir < 2;
                for ps in placed {
                    let shared =
                        edges_share_endpoint(edge_start, edge_end, ps.edge_start, ps.edge_end);
                    if !shared {
                        if horiz && ps.seg.is_vertical() && ps.seg.a.x == cur_pt.x {
                            let y0 = ps.seg.a.y.min(ps.seg.b.y);
                            let y1 = ps.seg.a.y.max(ps.seg.b.y);
                            if cur_pt.y > y0 && cur_pt.y < y1 {
                                vtx_cross += CROSS_COST;
                            }
                        } else if !horiz && ps.seg.is_horizontal() && ps.seg.a.y == cur_pt.y {
                            let x0 = ps.seg.a.x.min(ps.seg.b.x);
                            let x1 = ps.seg.a.x.max(ps.seg.b.x);
                            if cur_pt.x > x0 && cur_pt.x < x1 {
                                vtx_cross += CROSS_COST;
                            }
                        }
                    }
                }
            }
            let turn = if dir == 4 || dir == ndir {
                0
            } else {
                BEND_COST
            };
            let ng = best_d + manhattan(cur_pt, next_pt) + turn + extra + vtx_cross;
            let nstate = (ny * w + nx) * stride + ndir;
            if ng < dist[nstate] {
                dist[nstate] = ng;
            }
        }
    }
}

fn polyline_cost(
    pts: &[Point],
    placed: &[PlacedSegment],
    edge_start: Point,
    edge_end: Point,
) -> i64 {
    let clean = simplify_polyline(pts, &[]);
    if clean.len() < 2 {
        return 0;
    }
    let mut total = 0i64;
    let mut prev_dir = 4usize;
    for pair in clean.windows(2) {
        let a = pair[0];
        let b = pair[1];
        if a == b {
            continue;
        }
        let dir = if b.x > a.x {
            0
        } else if b.x < a.x {
            1
        } else if b.y > a.y {
            2
        } else {
            3
        };
        let turn = if prev_dir == 4 || prev_dir == dir {
            0
        } else {
            BEND_COST
        };
        let seg = Segment { a, b };
        let mut cross = 0i64;
        for ps in placed {
            let shared = edges_share_endpoint(edge_start, edge_end, ps.edge_start, ps.edge_end);
            if !shared && seg.proper_cross_point(ps.seg).is_some() {
                cross += CROSS_COST;
            }
        }
        total += manhattan(a, b) + turn + cross;
        prev_dir = dir;
    }
    total
}

/// Differential check: indexed `RouteGridIndex` + binary-heap A* matches exhaustive Dijkstra
/// across 64 randomized grids with obstacles and horizontal/vertical placed segments.
pub(crate) fn verify_differential_astar_oracle() -> Result<(), String> {
    let mut rng = Rng::new(108);
    for trial in 0..64usize {
        let w = rng.range(4, 6);
        let h = rng.range(4, 6);
        let sx = rng.pick(w);
        let sy = rng.pick(h);
        let tx = rng.pick(w);
        let ty = rng.pick(h);
        let obs = if rng.bool() {
            let ox = (rng.range(1, w - 2) * 20) as i64;
            let oy = (rng.range(1, h - 2) * 20) as i64;
            vec![Rect {
                x: ox,
                y: oy,
                w: 20,
                h: 20,
            }]
        } else {
            Vec::new()
        };
        let placed = if rng.bool() {
            let shared_ep = if rng.bool() {
                Point {
                    x: (tx * 20) as i64,
                    y: (ty * 20) as i64,
                }
            } else {
                Point { x: -200, y: -200 }
            };
            if rng.bool() {
                let by = (rng.pick(h) * 20) as i64;
                let span = if w >= 3 && rng.bool() { 2 } else { 1 };
                let bx0 = (rng.pick(w - span) * 20) as i64;
                let bx1 = bx0 + (span * 20) as i64;
                vec![PlacedSegment {
                    seg: Segment {
                        a: Point { x: bx0, y: by },
                        b: Point { x: bx1, y: by },
                    },
                    edge_start: Point { x: -100, y: -100 },
                    edge_end: shared_ep,
                }]
            } else {
                let bx = (rng.pick(w) * 20) as i64;
                let span = if h >= 3 && rng.bool() { 2 } else { 1 };
                let by0 = (rng.pick(h - span) * 20) as i64;
                let by1 = by0 + (span * 20) as i64;
                vec![PlacedSegment {
                    seg: Segment {
                        a: Point { x: bx, y: by0 },
                        b: Point { x: bx, y: by1 },
                    },
                    edge_start: Point { x: -100, y: -100 },
                    edge_end: shared_ep,
                }]
            }
        } else {
            Vec::new()
        };

        let xs: Vec<i64> = (0..w).map(|x| (x * 20) as i64).collect();
        let ys: Vec<i64> = (0..h).map(|y| (y * 20) as i64).collect();
        let src = Point {
            x: xs[sx],
            y: ys[sy],
        };
        let dst = Point {
            x: xs[tx],
            y: ys[ty],
        };
        let mut grid = RouteGridIndex::new(&xs, &ys, &obs);
        for p in &placed {
            grid.record_edge(&xs, &ys, &[p.seg.a, p.seg.b], p.edge_start, p.edge_end);
        }
        let mut scratch = RouterScratch::new(w * h * 4);
        let astar_cost = route_leg_astar(
            &xs,
            &ys,
            src,
            dst,
            &grid,
            src,
            dst,
            RoutePolicy::default(),
            &mut scratch,
        )
        .map(|pts| polyline_cost(&pts, &placed, src, dst));
        let oracle_cost = route_leg_oracle_cost(&xs, &ys, src, dst, &obs, &placed, src, dst);
        check(
            astar_cost == oracle_cost,
            format!("differential trial {trial}: astar={astar_cost:?} oracle={oracle_cost:?}"),
        )?;
    }
    Ok(())
}

/// Fail-first mutation gates proving router invariants catch planted obstacle and trunk bugs.
pub(crate) fn verify_mutation_gates() -> Result<(), String> {
    let xs = [0i64, 20, 40, 60, 80];
    let ys = [0i64, 20, 40];
    let obs = [Rect {
        x: 20,
        y: 10,
        w: 40,
        h: 20,
    }];
    let src = Point { x: 0, y: 20 };
    let dst = Point { x: 80, y: 20 };

    // Mutant 1: disabling obstacle avoidance must trigger interior piercing detection.
    let grid1 = RouteGridIndex::new(&xs, &ys, &obs);
    let mut sc1 = RouterScratch::new(xs.len() * ys.len() * 4);
    let pts1 = route_leg_astar(
        &xs,
        &ys,
        src,
        dst,
        &grid1,
        src,
        dst,
        RoutePolicy {
            allow_shared_merge: true,
            avoid_obstacles: false,
        },
        &mut sc1,
    )
    .ok_or_else(|| "mutant 1 failed to route".to_owned())?;
    let pierced = pts1
        .windows(2)
        .any(|p| Segment { a: p[0], b: p[1] }.pierces_rect_interior(obs[0]));
    check(
        pierced,
        "mutation gate 1: disabled obstacle avoidance did not trigger piercing failure",
    )?;

    // Mutant 2: disabling shared-endpoint trunk merging must prevent entering along x=40.
    let mut grid2 = RouteGridIndex::new(&xs, &ys, &[]);
    grid2.record_edge(
        &xs,
        &ys,
        &[Point { x: 40, y: 0 }, Point { x: 40, y: 40 }],
        Point { x: 40, y: 0 },
        Point { x: 40, y: 40 },
    );
    let mut sc2 = RouterScratch::new(xs.len() * ys.len() * 4);
    let s2 = Point { x: 20, y: 20 };
    let d2 = Point { x: 40, y: 40 };
    let pts2 = route_leg_astar(
        &xs,
        &ys,
        s2,
        d2,
        &grid2,
        s2,
        d2,
        RoutePolicy {
            allow_shared_merge: false,
            avoid_obstacles: true,
        },
        &mut sc2,
    )
    .ok_or_else(|| "mutant 2 failed to route".to_owned())?;
    check(
        pts2.len() >= 2 && pts2[pts2.len() - 2].x != 40,
        "mutation gate 2: disabled trunk merging unexpectedly used shared trunk",
    )?;

    // Indexed A* perpendicular-crossing avoidance check.
    let cxs = [0i64, 20, 40, 60];
    let cys = [0i64, 20, 40, 60];
    let mut cgrid = RouteGridIndex::new(&cxs, &cys, &[]);
    cgrid.record_edge(
        &cxs,
        &cys,
        &[Point { x: 20, y: 0 }, Point { x: 20, y: 60 }],
        Point { x: 20, y: 0 },
        Point { x: 20, y: 60 },
    );
    let mut csc = RouterScratch::new(cxs.len() * cys.len() * 4);
    let csrc = Point { x: 0, y: 20 };
    let cdst = Point { x: 40, y: 20 };
    let cpts = route_leg_astar(
        &cxs,
        &cys,
        csrc,
        cdst,
        &cgrid,
        csrc,
        cdst,
        RoutePolicy::default(),
        &mut csc,
    )
    .ok_or_else(|| "crossing detour check failed to route".to_owned())?;
    let vseg = Segment {
        a: Point { x: 20, y: 0 },
        b: Point { x: 20, y: 60 },
    };
    for pair in cpts.windows(2) {
        let seg = Segment {
            a: pair[0],
            b: pair[1],
        };
        check(
            seg.proper_cross_point(vseg).is_none(),
            "indexed A* failed to detour around vertical edge crossing",
        )?;
    }
    Ok(())
}

/// Large-scale 150-node 8-lane unpinned cyclic stress test in both orientations.
pub(crate) fn verify_large_150_node_stress() -> Result<(), String> {
    let lane_count = 8u64;
    let lanes: Vec<LaneSpec> = (0..lane_count)
        .map(|l| LaneSpec {
            id: format!("lane_{l}"),
            title: format!("Division {l}"),
        })
        .collect();
    let mut nodes = vec![NodeSpec {
        id: "start".to_owned(),
        lane: 0,
        kind: NodeKind::Start,
        label: "Intake".to_owned(),
        col: None,
    }];
    let mut edges = Vec::new();
    let mut prev = 0u64;
    let mut eid = 0u64;

    for st in 0..37u64 {
        let la = st % lane_count;
        let lb = (st + 1) % lane_count;
        let lc = (st + 2) % lane_count;

        let prep = nodes.len() as u64;
        nodes.push(NodeSpec {
            id: format!("p_{st}"),
            lane: la,
            kind: NodeKind::Process,
            label: format!("Prepare {st}"),
            col: None,
        });
        edges.push(EdgeSpec {
            id: format!("e_{eid}"),
            from: prev,
            to: prep,
            label: String::new(),
            from_port: None,
            to_port: None,
            manual_bends: Vec::new(),
        });
        eid += 1;

        let dec = nodes.len() as u64;
        nodes.push(NodeSpec {
            id: format!("d_{st}"),
            lane: lb,
            kind: NodeKind::Decision,
            label: format!("Approve {st}?"),
            col: None,
        });
        edges.push(EdgeSpec {
            id: format!("e_{eid}"),
            from: prep,
            to: dec,
            label: String::new(),
            from_port: None,
            to_port: None,
            manual_bends: Vec::new(),
        });
        eid += 1;

        let fix = nodes.len() as u64;
        nodes.push(NodeSpec {
            id: format!("f_{st}"),
            lane: la,
            kind: NodeKind::ManualOperation,
            label: format!("Rework {st}"),
            col: None,
        });
        edges.push(EdgeSpec {
            id: format!("e_{eid}"),
            from: dec,
            to: fix,
            label: "No".to_owned(),
            from_port: None,
            to_port: None,
            manual_bends: Vec::new(),
        });
        eid += 1;
        edges.push(EdgeSpec {
            id: format!("e_{eid}"),
            from: fix,
            to: dec,
            label: "Retry".to_owned(),
            from_port: None,
            to_port: None,
            manual_bends: Vec::new(),
        });
        eid += 1;

        let ok = nodes.len() as u64;
        nodes.push(NodeSpec {
            id: format!("o_{st}"),
            lane: lc,
            kind: NodeKind::Document,
            label: format!("Record {st}"),
            col: None,
        });
        edges.push(EdgeSpec {
            id: format!("e_{eid}"),
            from: dec,
            to: ok,
            label: "Yes".to_owned(),
            from_port: None,
            to_port: None,
            manual_bends: Vec::new(),
        });
        eid += 1;

        if st > 0 && st % 4 == 0 {
            edges.push(EdgeSpec {
                id: format!("e_{eid}"),
                from: prep,
                to: ok,
                label: "Fast".to_owned(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            });
            eid += 1;
        }
        prev = ok;
    }

    let end_idx = nodes.len() as u64;
    nodes.push(NodeSpec {
        id: "end".to_owned(),
        lane: lane_count - 1,
        kind: NodeKind::End,
        label: "Closed".to_owned(),
        col: None,
    });
    edges.push(EdgeSpec {
        id: format!("e_{eid}"),
        from: prev,
        to: end_idx,
        label: String::new(),
        from_port: None,
        to_port: None,
        manual_bends: Vec::new(),
    });
    check(nodes.len() == 150, "expected 150 stress nodes")?;

    for (title, dir) in [
        (
            "Enterprise 150-Node SOP (Horizontal)",
            Direction::Horizontal,
        ),
        ("Enterprise 150-Node SOP (Vertical)", Direction::Vertical),
    ] {
        let spec = DiagramSpec {
            schema_version: "1.0".to_owned(),
            title: title.to_owned(),
            direction: dir,
            crossing_style: CrossingStyle::IsoStraight,
            config: None,
            theme: None,
            metadata: None,
            lanes: lanes.clone(),
            nodes: nodes.clone(),
            edges: edges.clone(),
        };
        let layout = layout_diagram(&spec, LayoutConfig::default());
        let violations = audit_layout_invariants(&layout);
        check(
            violations.is_empty(),
            format!("150-node {dir:?} violations: {violations:?}"),
        )?;
        for re in &layout.edges {
            check(
                !re.used_fallback,
                format!("150-node {dir:?} edge {} fell back", re.id),
            )?;
        }
        let svg = render_svg(&layout);
        check(
            svg.starts_with("<svg ") && svg.ends_with("</svg>\n"),
            format!("150-node {dir:?} SVG malformed"),
        )?;
    }
    Ok(())
}
