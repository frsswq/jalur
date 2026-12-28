//! Property suites for layout invariants, cyclic bounds, polyline simplification,
//! edge-permutation invariance, orientation parity, and random interactive editor sequences.

use jalur_core::{
    CrossingStyle, DiagramEditor, DiagramSpec, Direction, EdgeSpec, EditAction, LaneSpec,
    LayoutConfig, NodeKind, NodeSpec, Point, Segment, assign_columns, audit_layout_invariants,
    edge_bit, layout_diagram, render_svg, simplify_polyline, view_node_lane,
};

use crate::{Rng, check};

fn make_edge(id: String, from: u64, to: u64, label: String) -> EdgeSpec {
    EdgeSpec {
        id,
        from,
        to,
        label,
        from_port: None,
        to_port: None,
        manual_bends: Vec::new(),
    }
}

fn make_spec(
    title: String,
    direction: Direction,
    crossing_style: CrossingStyle,
    lanes: Vec<LaneSpec>,
    nodes: Vec<NodeSpec>,
    edges: Vec<EdgeSpec>,
) -> DiagramSpec {
    DiagramSpec {
        schema_version: "1.0".to_owned(),
        title,
        direction,
        crossing_style,
        config: None,
        theme: None,
        metadata: None,
        lanes,
        nodes,
        edges,
    }
}

pub(crate) fn verify_layout_properties() -> Result<(), String> {
    prop_swimlane_invariants()?;
    prop_large_workflow_invariants()?;
    prop_cyclic_column_bounds()?;
    prop_simplify_polyline_laws()?;
    prop_edge_permutation_invariance()?;
    prop_orientation_metamorphic_parity()?;
    prop_editor_random_sequences()?;
    Ok(())
}

fn prop_swimlane_invariants() -> Result<(), String> {
    let mut rng = Rng::new(42);
    for trial in 0..16usize {
        let direction = if rng.bool() {
            Direction::Vertical
        } else {
            Direction::Horizontal
        };
        let crossing_style = if rng.bool() {
            CrossingStyle::JumpHop
        } else {
            CrossingStyle::IsoStraight
        };
        let lane_count = rng.range(1, 3);
        let node_count = rng.range(3, 6);
        let edge_target = rng.range(3, 8);
        let lanes: Vec<LaneSpec> = (0..lane_count)
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("Lane {l}"),
            })
            .collect();
        let mut nodes = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let lane = rng.pick(lane_count) as u64;
            let kind = if i == 0 {
                NodeKind::Start
            } else if i + 1 == node_count {
                NodeKind::End
            } else {
                match rng.pick(6) {
                    0 => NodeKind::Decision,
                    1 => NodeKind::Document,
                    2 => NodeKind::Database,
                    3 => NodeKind::Annotation,
                    _ => NodeKind::Process,
                }
            };
            let col = (rng.pick(5) == 0).then(|| rng.pick(5) as u64);
            nodes.push(NodeSpec {
                id: format!("N{i}"),
                lane,
                kind,
                label: format!("Node {i}"),
                col,
            });
        }
        let mut edges: Vec<EdgeSpec> = Vec::new();
        for e in 0..edge_target {
            let from = rng.pick(node_count) as u64;
            let to = rng.pick(node_count) as u64;
            if from == to || edges.iter().any(|x| x.from == from && x.to == to) {
                continue;
            }
            let lbl = if nodes[from as usize].kind == NodeKind::Decision {
                format!("B{e}")
            } else {
                String::new()
            };
            edges.push(make_edge(format!("E{e}"), from, to, lbl));
        }

        let spec = make_spec(
            "Prop".to_owned(),
            direction,
            crossing_style,
            lanes.clone(),
            nodes.clone(),
            edges.clone(),
        );
        let l1 = layout_diagram(&spec, LayoutConfig::default());
        let l2 = layout_diagram(&spec, LayoutConfig::default());
        check(
            audit_layout_invariants(&l1).is_empty() && l1 == l2,
            format!("swimlane_invariants trial {trial}"),
        )?;
        check(
            l1.edges.iter().all(|e| !e.used_fallback),
            format!("swimlane_invariants fallback trial {trial}"),
        )?;
        let svg = render_svg(&l1);
        check(
            svg.starts_with("<svg ") && svg.ends_with("</svg>\n"),
            format!("swimlane_invariants svg trial {trial}"),
        )?;

        let mut rev_edges = edges;
        rev_edges.reverse();
        let rev_spec = make_spec(
            "Prop".to_owned(),
            direction,
            crossing_style,
            lanes,
            nodes,
            rev_edges,
        );
        let l_rev = layout_diagram(&rev_spec, LayoutConfig::default());
        check(
            audit_layout_invariants(&l_rev).is_empty()
                && l_rev.edges.iter().all(|e| !e.used_fallback),
            format!("swimlane_invariants rev trial {trial}"),
        )?;
        let hops1: usize = l1.edges.iter().map(|e| e.hops.len()).sum();
        let hops2: usize = l_rev.edges.iter().map(|e| e.hops.len()).sum();
        let bends1: usize = l1
            .edges
            .iter()
            .map(|e| e.points.len().saturating_sub(2))
            .sum();
        let bends2: usize = l_rev
            .edges
            .iter()
            .map(|e| e.points.len().saturating_sub(2))
            .sum();
        check(
            hops1 == hops2 && bends1 == bends2,
            format!("swimlane_invariants rev parity trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_large_workflow_invariants() -> Result<(), String> {
    let mut rng = Rng::new(2026);
    for trial in 0..32usize {
        let direction = if rng.bool() {
            Direction::Vertical
        } else {
            Direction::Horizontal
        };
        let crossing_style = if rng.bool() {
            CrossingStyle::JumpHop
        } else {
            CrossingStyle::IsoStraight
        };
        let lane_count = rng.range(2, 8);
        let node_count = rng.range(16, 60);
        let lanes: Vec<LaneSpec> = (0..lane_count)
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("Dept {l}"),
            })
            .collect();
        let mut nodes = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let lane = rng.pick(lane_count) as u64;
            let kind = if i == 0 {
                NodeKind::Start
            } else if i + 1 == node_count {
                NodeKind::End
            } else {
                match rng.pick(7) {
                    0 => NodeKind::Decision,
                    1 => NodeKind::Subprocess,
                    2 => NodeKind::Document,
                    3 => NodeKind::Database,
                    4 => NodeKind::Annotation,
                    _ => NodeKind::Process,
                }
            };
            nodes.push(NodeSpec {
                id: format!("N{i}"),
                lane,
                kind,
                label: format!("Step {i}"),
                col: None,
            });
        }
        let mut edges: Vec<EdgeSpec> = Vec::new();
        for i in 1..node_count {
            let lookback = i.min(3);
            let src = i - 1 - rng.pick(lookback);
            let lbl = if nodes[src].kind == NodeKind::Decision {
                format!("Go {i}")
            } else {
                String::new()
            };
            edges.push(make_edge(format!("S{i}"), src as u64, i as u64, lbl));
        }
        let extra = rng.range(4, node_count / 2);
        for j in 0..extra {
            let u = rng.pick(node_count) as u64;
            let v = rng.pick(node_count) as u64;
            if u == v || edges.iter().any(|x| x.from == u && x.to == v) {
                continue;
            }
            let lbl = if u > v {
                "Retry".to_owned()
            } else if nodes[u as usize].kind == NodeKind::Decision {
                "Alt".to_owned()
            } else {
                String::new()
            };
            edges.push(make_edge(format!("X{j}"), u, v, lbl));
        }

        let spec = make_spec(
            "Large Prop Workflow".to_owned(),
            direction,
            crossing_style,
            lanes,
            nodes,
            edges,
        );
        let l1 = layout_diagram(&spec, LayoutConfig::default());
        let l2 = layout_diagram(&spec, LayoutConfig::default());
        check(
            audit_layout_invariants(&l1).is_empty()
                && l1.edges.iter().all(|e| !e.used_fallback)
                && l1 == l2,
            format!("large_workflow_invariants trial {trial}"),
        )?;
        let svg = render_svg(&l1);
        check(
            svg.starts_with("<svg ") && svg.ends_with("</svg>\n"),
            format!("large_workflow_invariants svg trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_cyclic_column_bounds() -> Result<(), String> {
    let mut rng = Rng::new(3641);
    for trial in 0..16usize {
        let lane_count = rng.range(1, 3);
        let node_count = rng.range(3, 7);
        let edge_count = rng.range(node_count, node_count * 2);
        let lanes = (0..lane_count)
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("L{l}"),
            })
            .collect();
        let nodes = (0..node_count)
            .map(|i| NodeSpec {
                id: format!("N{i}"),
                lane: rng.pick(lane_count) as u64,
                kind: if i == 0 && rng.bool() {
                    NodeKind::Start
                } else {
                    NodeKind::Process
                },
                label: format!("N{i}"),
                col: None,
            })
            .collect();
        let mut edges = Vec::new();
        for e in 0..edge_count {
            let u = rng.pick(node_count) as u64;
            let v = rng.pick(node_count) as u64;
            if u != v {
                edges.push(make_edge(format!("E{e}"), u, v, String::new()));
            }
        }
        let spec = make_spec(
            "Cyclic".to_owned(),
            Direction::Horizontal,
            CrossingStyle::IsoStraight,
            lanes,
            nodes,
            edges,
        );
        let cols = assign_columns(&spec);
        check(
            cols.len() == node_count && cols.iter().all(|&c| (c as usize) < node_count),
            format!("cyclic_column_bounds cols trial {trial}"),
        )?;
        let layout = layout_diagram(&spec, LayoutConfig::default());
        check(
            audit_layout_invariants(&layout).is_empty(),
            format!("cyclic_column_bounds invariants trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_simplify_polyline_laws() -> Result<(), String> {
    let mut rng = Rng::new(3642);
    for trial in 0..64usize {
        let steps = rng.range(2, 14);
        let mut pts = vec![Point { x: 0, y: 0 }];
        let mut cur = Point { x: 0, y: 0 };
        for _ in 0..steps {
            let act = rng.pick(6);
            if act == 0 {
                pts.push(cur);
            } else if act == 1 && pts.len() >= 2 {
                cur = pts[pts.len() - 2];
                pts.push(cur);
            } else {
                let d = (rng.range(1, 4) * 10) as i64;
                cur = match rng.pick(4) {
                    0 => Point {
                        x: cur.x + d,
                        y: cur.y,
                    },
                    1 => Point {
                        x: cur.x - d,
                        y: cur.y,
                    },
                    2 => Point {
                        x: cur.x,
                        y: cur.y + d,
                    },
                    _ => Point {
                        x: cur.x,
                        y: cur.y - d,
                    },
                };
                pts.push(cur);
            }
        }
        let mut keep = Vec::new();
        if pts.len() > 2 && rng.bool() {
            keep.push(pts[rng.range(1, pts.len() - 2)]);
        }
        let clean = simplify_polyline(&pts, &keep);
        let twice = simplify_polyline(&clean, &keep);
        check(
            clean == twice && !clean.is_empty(),
            format!("simplify_polyline idempotent trial {trial}"),
        )?;
        check(
            clean[0] == pts[0] && clean[clean.len() - 1] == pts[pts.len() - 1],
            format!("simplify_polyline endpoints trial {trial}"),
        )?;
        for &kp in &keep {
            check(
                clean.contains(&kp),
                format!("simplify_polyline lost keep pin trial {trial}"),
            )?;
        }
        for pair in clean.windows(2) {
            check(
                pair[0] != pair[1]
                    && Segment {
                        a: pair[0],
                        b: pair[1],
                    }
                    .is_orthogonal(),
                format!("simplify_polyline segment orthogonal trial {trial}"),
            )?;
        }
    }
    Ok(())
}

fn prop_edge_permutation_invariance() -> Result<(), String> {
    let mut rng = Rng::new(3643);
    for trial in 0..20usize {
        let lane_count = rng.range(1, 3);
        let node_count = rng.range(4, 8);
        let lanes: Vec<LaneSpec> = (0..lane_count)
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("L{l}"),
            })
            .collect();
        let nodes: Vec<NodeSpec> = (0..node_count)
            .map(|i| {
                let kind = if i == 0 {
                    NodeKind::Start
                } else if i + 1 == node_count {
                    NodeKind::End
                } else if rng.pick(4) == 0 {
                    NodeKind::Annotation
                } else {
                    NodeKind::Process
                };
                NodeSpec {
                    id: format!("N{i}"),
                    lane: rng.pick(lane_count) as u64,
                    kind,
                    label: format!("Step {i}"),
                    col: None,
                }
            })
            .collect();
        let mut edges: Vec<EdgeSpec> = Vec::new();
        let target_e = rng.range(4, 10);
        for e in 0..target_e {
            let u = rng.pick(node_count) as u64;
            let v = rng.pick(node_count) as u64;
            if u != v && !edges.iter().any(|x| x.from == u && x.to == v) {
                edges.push(make_edge(format!("E{e}"), u, v, String::new()));
            }
        }
        let mut shuffled = edges.clone();
        let mut k = shuffled.len();
        while k > 1 {
            k -= 1;
            let j = rng.pick(k + 1);
            shuffled.swap(k, j);
        }

        let s1 = make_spec(
            "Perm".to_owned(),
            Direction::Horizontal,
            CrossingStyle::IsoStraight,
            lanes.clone(),
            nodes.clone(),
            edges,
        );
        let s2 = make_spec(
            "Perm".to_owned(),
            Direction::Horizontal,
            CrossingStyle::IsoStraight,
            lanes,
            nodes,
            shuffled,
        );
        let l1 = layout_diagram(&s1, LayoutConfig::default());
        let l2 = layout_diagram(&s2, LayoutConfig::default());
        check(
            l1.nodes == l2.nodes
                && audit_layout_invariants(&l1).is_empty()
                && audit_layout_invariants(&l2).is_empty(),
            format!("edge_permutation_invariance nodes/inv trial {trial}"),
        )?;
        let b1: usize = l1
            .edges
            .iter()
            .map(|e| e.points.len().saturating_sub(2))
            .sum();
        let b2: usize = l2
            .edges
            .iter()
            .map(|e| e.points.len().saturating_sub(2))
            .sum();
        let h1: usize = l1.edges.iter().map(|e| e.hops.len()).sum();
        let h2: usize = l2.edges.iter().map(|e| e.hops.len()).sum();
        check(
            b1 == b2 && h1 == h2,
            format!("edge_permutation_invariance bends/hops trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_orientation_metamorphic_parity() -> Result<(), String> {
    let mut rng = Rng::new(9221);
    for trial in 0..12usize {
        let lane_count = rng.range(2, 3);
        let node_count = rng.range(3, 6);
        let lanes: Vec<LaneSpec> = (0..lane_count)
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("Lane {l}"),
            })
            .collect();
        let nodes: Vec<NodeSpec> = (0..node_count)
            .map(|i| {
                let kind = if i == 0 {
                    NodeKind::Start
                } else if i + 1 == node_count {
                    NodeKind::End
                } else if rng.pick(3) == 0 {
                    NodeKind::Decision
                } else {
                    NodeKind::Process
                };
                NodeSpec {
                    id: format!("N{i}"),
                    lane: rng.pick(lane_count) as u64,
                    kind,
                    label: format!("Task {i}"),
                    col: None,
                }
            })
            .collect();
        let mut edges = Vec::new();
        for i in 1..node_count {
            edges.push(make_edge(
                format!("E{i}"),
                rng.pick(i) as u64,
                i as u64,
                String::new(),
            ));
        }
        if node_count >= 4 {
            edges.push(make_edge(
                "Back".to_owned(),
                (node_count - 2) as u64,
                1,
                String::new(),
            ));
        }
        let h_lay = layout_diagram(
            &make_spec(
                "Orient".to_owned(),
                Direction::Horizontal,
                CrossingStyle::IsoStraight,
                lanes.clone(),
                nodes.clone(),
                edges.clone(),
            ),
            LayoutConfig::default(),
        );
        let v_lay = layout_diagram(
            &make_spec(
                "Orient".to_owned(),
                Direction::Vertical,
                CrossingStyle::IsoStraight,
                lanes,
                nodes,
                edges,
            ),
            LayoutConfig::default(),
        );
        check(
            audit_layout_invariants(&h_lay).is_empty()
                && audit_layout_invariants(&v_lay).is_empty(),
            format!("orientation_parity invariants trial {trial}"),
        )?;
        for l in 1..lane_count {
            check(
                h_lay.lanes[l].content.y
                    == h_lay.lanes[l - 1].content.y + h_lay.lanes[l - 1].content.h
                    && v_lay.lanes[l].content.x
                        == v_lay.lanes[l - 1].content.x + v_lay.lanes[l - 1].content.w,
                format!("orientation_parity flush bands trial {trial}"),
            )?;
        }
        for i in 0..node_count {
            check(
                h_lay.nodes[i].col == v_lay.nodes[i].col,
                format!("orientation_parity col mismatch trial {trial}"),
            )?;
            for j in 0..node_count {
                if h_lay.nodes[i].col < h_lay.nodes[j].col {
                    check(
                        h_lay.nodes[i].rect.x < h_lay.nodes[j].rect.x
                            && v_lay.nodes[i].rect.y < v_lay.nodes[j].rect.y,
                        format!("orientation_parity monotone axis trial {trial}"),
                    )?;
                }
            }
        }
        check(
            h_lay.edges.iter().all(|e| !e.used_fallback)
                && v_lay.edges.iter().all(|e| !e.used_fallback),
            format!("orientation_parity fallback trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_editor_random_sequences() -> Result<(), String> {
    let mut rng = Rng::new(7007);
    for trial in 0..40usize {
        let raw_lanes = rng.range(1, 6) as u8;
        let raw_nodes = rng.range(1, 6) as u8;
        let max_undo = rng.pick(6) as u8;
        let mut ed = DiagramEditor::new(raw_lanes, raw_nodes, max_undo);
        check(
            ed.lane_count <= 4 && ed.max_nodes <= 4,
            format!("editor clamp trial {trial}"),
        )?;
        let steps = rng.range(8, 24);
        for _ in 0..steps {
            let act = match rng.pick(7) {
                0 => EditAction::AddNode {
                    lane: rng.pick(5) as u8,
                },
                1 => EditAction::MoveNode {
                    node: rng.pick(5) as u8,
                    to_lane: rng.pick(5) as u8,
                },
                2 => EditAction::Connect {
                    from: rng.pick(5) as u8,
                    to: rng.pick(5) as u8,
                },
                3 => EditAction::Disconnect {
                    from: rng.pick(5) as u8,
                    to: rng.pick(5) as u8,
                },
                4 => EditAction::PinBend {
                    from: rng.pick(5) as u8,
                    to: rng.pick(5) as u8,
                },
                5 => EditAction::ClearBend {
                    from: rng.pick(5) as u8,
                    to: rng.pick(5) as u8,
                },
                _ => EditAction::Undo,
            };
            let prev_snap = ed.history.last().cloned();
            let accepted = ed.apply_edit(act).is_ok();
            if accepted
                && act == EditAction::Undo
                && let Some(ps) = prev_snap
            {
                check(
                    ed.node_lanes == ps.node_lanes
                        && ed.edges == ps.edges
                        && ed.pinned_bends == ps.pinned_bends,
                    format!("editor undo restore mismatch trial {trial}"),
                )?;
            }
            ed.check_invariants()?;
            let v = ed.to_view();
            check(
                usize::from(v.node_count) == ed.node_lanes.len()
                    && usize::from(v.undo_depth) == ed.history.len()
                    && (v.bend_mask & !v.edge_mask) == 0,
                format!("editor view mismatch trial {trial}"),
            )?;
            for (i, &l) in ed.node_lanes.iter().enumerate() {
                check(
                    view_node_lane(v, i as u8) == l,
                    format!("editor packed lane mismatch trial {trial}"),
                )?;
            }
        }
        check(
            edge_bit(4, 0) == 0 && edge_bit(0, 4) == 0 && view_node_lane(ed.to_view(), 20) == 0,
            format!("editor shift-safe query trial {trial}"),
        )?;
        let lay = layout_diagram(&ed.to_diagram(), LayoutConfig::default());
        check(
            audit_layout_invariants(&lay).is_empty(),
            format!("editor layout invariants trial {trial}"),
        )?;
    }
    Ok(())
}
