//! Live core verification runner for `jalur-core`.
//!
//! Exercises ISO 5807 conformance, deterministic layout & orthogonal A* routing regressions,
//! safe slice ABI buffer sizing, property-based fuzzing, differential A* vs. Dijkstra oracle,
//! fail-first mutation gates, 150-node stress tests, and `everystate` TLA+ trace generation.

mod conformance;
mod oracle;
mod prop_layout;
mod prop_safety;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use jalur_core::{
    CrossingStyle, DiagramEditor, DiagramSpec, Direction, DocumentMetadata, EdgeSpec, EditAction,
    LaneSpec, LayoutConfig, LayoutResult, NodeKind, NodeSpec, Point, PortSide, Rect, Segment,
    SvgTheme, ThemePreset, ValidationReport, abi_version, assign_columns, audit_layout_invariants,
    check_diagram, check_json_into, demo_sop_diagram, layout_diagram, layout_json_into, render_svg,
    render_svg_into, simplify_polyline, validate_diagram,
};

pub(crate) fn check(cond: bool, msg: impl Into<String>) -> Result<(), String> {
    if cond { Ok(()) } else { Err(msg.into()) }
}

/// Deterministic xorshift64* PRNG for reproducible property and differential verification.
pub(crate) struct Rng {
    state: u64,
}

impl Rng {
    pub(crate) const fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn pick(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % bound
    }

    pub(crate) fn range(&mut self, lo: usize, hi: usize) -> usize {
        if hi <= lo {
            return lo;
        }
        lo + self.pick(hi - lo + 1)
    }

    pub(crate) fn bool(&mut self) -> bool {
        (self.next_u64() & 1) == 1
    }
}

fn edge(id: &str, from: u64, to: u64, label: &str) -> EdgeSpec {
    EdgeSpec {
        id: id.to_owned(),
        from,
        to,
        label: label.to_owned(),
        from_port: None,
        to_port: None,
        manual_bends: Vec::new(),
    }
}

fn edge_ports(id: &str, from: u64, to: u64, fp: PortSide, tp: PortSide) -> EdgeSpec {
    EdgeSpec {
        id: id.to_owned(),
        from,
        to,
        label: String::new(),
        from_port: Some(fp),
        to_port: Some(tp),
        manual_bends: Vec::new(),
    }
}

fn node(id: &str, lane: u64, kind: NodeKind, label: &str, col: Option<u64>) -> NodeSpec {
    NodeSpec {
        id: id.to_owned(),
        lane,
        kind,
        label: label.to_owned(),
        col,
    }
}

fn lane(id: &str, title: &str) -> LaneSpec {
    LaneSpec {
        id: id.to_owned(),
        title: title.to_owned(),
    }
}

fn base_spec(
    title: &str,
    direction: Direction,
    lanes: Vec<LaneSpec>,
    nodes: Vec<NodeSpec>,
    edges: Vec<EdgeSpec>,
) -> DiagramSpec {
    DiagramSpec {
        schema_version: "1.0".to_owned(),
        title: title.to_owned(),
        direction,
        crossing_style: CrossingStyle::IsoStraight,
        config: None,
        theme: None,
        metadata: None,
        lanes,
        nodes,
        edges,
    }
}

fn verify_iso5807_and_svg() -> Result<(), String> {
    let demo = demo_sop_diagram();
    let rep = validate_diagram(&demo);
    check(rep.valid && rep.issues.is_empty(), "demo SOP invalid")?;
    let lay = layout_diagram(&demo, LayoutConfig::default());
    check(
        audit_layout_invariants(&lay).is_empty() && lay.edges.iter().all(|e| !e.used_fallback),
        "demo SOP layout invariant or fallback failure",
    )?;
    let svg = render_svg(&lay);
    check(
        svg.starts_with("<svg ")
            && svg.contains("Expense Approval SOP")
            && svg.contains("marker-end=\"url(#jalur-arrow)\"")
            && svg.ends_with("</svg>\n"),
        "demo SOP SVG check failed",
    )?;

    // Reject missing terminators, single-branch decisions, unlabeled branches, unpaired connectors.
    let bad1 = base_spec(
        "Invalid ISO",
        Direction::Horizontal,
        vec![lane("l0", "Ops")],
        vec![
            node("d1", 0, NodeKind::Decision, "Check?", None),
            node("c1", 0, NodeKind::Connector, "A", None),
        ],
        vec![edge("e1", 0, 1, "")],
    );
    let r1 = validate_diagram(&bad1);
    let c1: Vec<&str> = r1.issues.iter().map(|i| i.code.as_str()).collect();
    for code in [
        "iso5807_missing_start",
        "iso5807_missing_end",
        "iso5807_decision_branching",
        "iso5807_decision_unlabeled_branch",
        "iso5807_unpaired_connector",
    ] {
        check(!r1.valid && c1.contains(&code), format!("missing {code}"))?;
    }

    // Reject terminator degree violations, dead ends, self-loops, misdirected connectors.
    let bad2 = base_spec(
        "Strict ISO Violations",
        Direction::Horizontal,
        vec![lane("l0", "Ops")],
        vec![
            node("s", 0, NodeKind::Start, "Start", None),
            node("p_dead", 0, NodeKind::Process, "Dead End", None),
            node("c_a1", 0, NodeKind::Connector, "X", None),
            node("c_a2", 0, NodeKind::Connector, "X", None),
            node("e", 0, NodeKind::End, "End", None),
            node("orphan", 0, NodeKind::Process, "Orphan", None),
        ],
        vec![
            edge("e0", 0, 1, ""),
            edge("e1", 1, 0, ""),
            edge("e2", 1, 1, ""),
            edge("e3", 1, 2, ""),
            edge("e4", 1, 3, ""),
            edge("e5", 4, 5, ""),
        ],
    );
    let r2 = validate_diagram(&bad2);
    let c2: Vec<&str> = r2.issues.iter().map(|i| i.code.as_str()).collect();
    for code in [
        "iso5807_start_incoming",
        "iso5807_end_outgoing",
        "iso5807_end_no_incoming",
        "iso5807_self_loop",
        "iso5807_connector_direction",
        "iso5807_unreachable_node",
        "iso5807_dead_end_node",
    ] {
        check(!r2.valid && c2.contains(&code), format!("missing {code}"))?;
    }

    // Multi-line wrapping + Dark theme + QMS metadata strip.
    let mut themed = base_spec(
        "Enterprise Vendor Onboarding",
        Direction::Horizontal,
        vec![
            lane("proc", "Procurement Operations"),
            lane("risk", "Compliance & Risk"),
        ],
        vec![
            node(
                "s",
                0,
                NodeKind::Start,
                "Receive Vendor Application",
                Some(0),
            ),
            node(
                "screen",
                1,
                NodeKind::Process,
                "Verify Vendor Tax ID and Run Global Sanctions Screening Against OFAC Watchlist",
                Some(1),
            ),
            node("e", 1, NodeKind::End, "Approve Vendor", Some(2)),
        ],
        vec![
            edge("e0", 0, 1, "Submit Dossier"),
            edge("e1", 1, 2, "Cleared"),
        ],
    );
    themed.theme = Some(SvgTheme {
        preset: ThemePreset::Dark,
        ..SvgTheme::default()
    });
    themed.metadata = Some(DocumentMetadata {
        document_id: "SOP-FIN-042".to_owned(),
        revision: "3.2".to_owned(),
        effective_date: "2026-01-15".to_owned(),
        owner: "Procurement".to_owned(),
        approver: "CFO".to_owned(),
        classification: "Internal".to_owned(),
    });
    check(
        check_diagram(&themed, LayoutConfig::default()).valid,
        "themed SOP invalid",
    )?;
    let t_lay = layout_diagram(&themed, LayoutConfig::default());
    check(t_lay.nodes[1].rect.h > 56, "long label did not expand node")?;
    let t_svg = render_svg(&t_lay);
    check(
        t_svg.contains("role=\"img\"")
            && t_svg.contains("data-qms-metadata=\"true\"")
            && t_svg.contains("SOP-FIN-042")
            && t_svg.contains("<tspan ")
            && t_svg.contains("fill=\"#0f172a\""),
        "themed SVG missing expected metadata/theme elements",
    )?;
    Ok(())
}

fn verify_routing_regressions() -> Result<(), String> {
    // 1. Shared endpoint trunk merging without false hops.
    let trunk = base_spec(
        "Converging Trunk",
        Direction::Horizontal,
        vec![lane("l0", "Lane 0"), lane("l1", "Lane 1")],
        vec![
            node("a", 0, NodeKind::Process, "Source A", Some(0)),
            node("b", 1, NodeKind::Process, "Source B", Some(0)),
            node("target", 0, NodeKind::Process, "Merge Target", Some(1)),
        ],
        vec![
            edge_ports("e_a", 0, 2, PortSide::Right, PortSide::Bottom),
            edge_ports("e_b", 1, 2, PortSide::Right, PortSide::Bottom),
        ],
    );
    let t_lay = layout_diagram(&trunk, LayoutConfig::default());
    check(
        audit_layout_invariants(&t_lay).is_empty()
            && t_lay.edges.len() == 2
            && t_lay
                .edges
                .iter()
                .all(|e| !e.used_fallback && e.hops.is_empty()),
        "shared endpoint trunk failed",
    )?;
    let target_x = t_lay.edges[0].end.x;
    check(
        t_lay.edges[0].points[t_lay.edges[0].points.len() - 2].x == target_x
            && t_lay.edges[1].points[t_lay.edges[1].points.len() - 2].x == target_x,
        "shared trunk did not approach vertically along target x",
    )?;

    // 2. Obstacle avoidance detour.
    let obs = base_spec(
        "Obstacle Detour",
        Direction::Horizontal,
        vec![lane("l0", "Lane 0")],
        vec![
            node("left", 0, NodeKind::Start, "Left", Some(0)),
            node("blocker", 0, NodeKind::Process, "Blocker", Some(1)),
            node("right", 0, NodeKind::End, "Right", Some(2)),
        ],
        vec![edge_ports("jump", 0, 2, PortSide::Right, PortSide::Left)],
    );
    let o_lay = layout_diagram(&obs, LayoutConfig::default());
    check(
        audit_layout_invariants(&o_lay).is_empty()
            && !o_lay.edges[0].used_fallback
            && o_lay.edges[0].points.len() >= 4,
        "obstacle detour check failed",
    )?;

    // 3. Crossing hops (IsoStraight vs JumpHop).
    let mut cross = base_spec(
        "Crossing Hops",
        Direction::Horizontal,
        vec![lane("l0", "Top"), lane("l1", "Bottom")],
        vec![
            node("a", 0, NodeKind::Start, "A", Some(0)),
            node("b", 0, NodeKind::Process, "B", Some(1)),
            node("c", 1, NodeKind::Process, "C", Some(0)),
            node("d", 1, NodeKind::End, "D", Some(1)),
        ],
        vec![
            edge_ports("diag1", 0, 3, PortSide::Right, PortSide::Left),
            edge_ports("diag2", 2, 1, PortSide::Top, PortSide::Bottom),
        ],
    );
    let c_lay = layout_diagram(&cross, LayoutConfig::default());
    check(
        audit_layout_invariants(&c_lay).is_empty()
            && (c_lay.edges[0].hops.len() + c_lay.edges[1].hops.len()) >= 1
            && !render_svg(&c_lay).contains(" A 6 6 "),
        "IsoStraight crossing check failed",
    )?;
    cross.crossing_style = CrossingStyle::JumpHop;
    check(
        render_svg(&layout_diagram(&cross, LayoutConfig::default())).contains(" A 6 6 "),
        "JumpHop arc missing in SVG",
    )?;

    // 4. Manual bend preservation.
    let manual = base_spec(
        "Manual Bend",
        Direction::Horizontal,
        vec![lane("l0", "Lane 0")],
        vec![
            node("a", 0, NodeKind::Start, "A", Some(0)),
            node("b", 0, NodeKind::End, "B", Some(1)),
        ],
        vec![EdgeSpec {
            id: "e0".to_owned(),
            from: 0,
            to: 1,
            label: String::new(),
            from_port: Some(PortSide::Right),
            to_port: Some(PortSide::Left),
            manual_bends: vec![Point { x: 400, y: 120 }],
        }],
    );
    let m_lay = layout_diagram(&manual, LayoutConfig::default());
    check(
        audit_layout_invariants(&m_lay).is_empty()
            && m_lay.edges[0].points.contains(&Point { x: 400, y: 120 }),
        "manual bend did not survive routing",
    )?;

    // 5. 180-degree collinear spike simplification + self-loop orthogonal polyline.
    let spike = simplify_polyline(
        &[
            Point { x: 1278, y: 180 },
            Point { x: 1292, y: 180 },
            Point { x: 1292, y: 152 },
            Point { x: 1354, y: 152 },
            Point { x: 1354, y: 324 },
            Point { x: 1340, y: 324 },
            Point { x: 1354, y: 324 },
        ],
        &[],
    );
    check(
        spike.len() == 5
            && spike
                .windows(2)
                .all(|p| Segment { a: p[0], b: p[1] }.is_orthogonal()),
        "180-degree spike simplification failed",
    )?;

    let self_loop = base_spec(
        "SelfLoop",
        Direction::Horizontal,
        vec![lane("l0", "L0")],
        vec![node("n0", 0, NodeKind::Process, "P", None)],
        vec![edge_ports("e0", 0, 0, PortSide::Right, PortSide::Right)],
    );
    let sl_lay = layout_diagram(&self_loop, LayoutConfig::default());
    check(
        audit_layout_invariants(&sl_lay).is_empty()
            && sl_lay.edges[0].points.len() >= 2
            && !validate_diagram(&self_loop).valid,
        "self-loop polyline/validation check failed",
    )?;

    // 6. Unpinned cyclic rank compactness & barycenter untangling.
    let cyclic = base_spec(
        "Unpinned Cyclic Process",
        Direction::Horizontal,
        vec![lane("ops", "Operations"), lane("qa", "Quality")],
        vec![
            node("start", 0, NodeKind::Start, "Start", None),
            node("intake", 0, NodeKind::Process, "Intake", None),
            node("check", 1, NodeKind::Decision, "Valid?", None),
            node("rework", 0, NodeKind::Process, "Rework", None),
            node("approve", 1, NodeKind::Decision, "Approved?", None),
            node("escalate", 0, NodeKind::Process, "Escalate", None),
            node("fulfill", 0, NodeKind::Process, "Fulfill", None),
            node("done", 1, NodeKind::End, "Done", None),
        ],
        vec![
            edge("e0", 0, 1, ""),
            edge("e1", 1, 2, ""),
            edge("e2", 2, 3, "No"),
            edge("e3", 3, 1, "Retry"),
            edge("e4", 2, 4, "Yes"),
            edge("e5", 4, 5, "Hold"),
            edge("e6", 5, 2, "Recheck"),
            edge("e7", 4, 6, "Pass"),
            edge("e8", 6, 7, ""),
        ],
    );
    let cols = assign_columns(&cyclic);
    check(
        cols.iter().copied().max().unwrap_or(99) <= 5 && cols[0] == 0 && cols[7] > cols[6],
        "unpinned cyclic column bounds failed",
    )?;

    let untangle = base_spec(
        "Barycenter Untangle",
        Direction::Horizontal,
        vec![lane("l0", "Top"), lane("l1", "Bottom")],
        vec![
            node("start", 0, NodeKind::Start, "Start", Some(0)),
            node("to_bottom", 0, NodeKind::Process, "Down", Some(1)),
            node("to_top", 0, NodeKind::Process, "Straight", Some(1)),
            node("end_top", 0, NodeKind::End, "Top End", Some(2)),
            node("end_bot", 1, NodeKind::End, "Bot End", Some(2)),
        ],
        vec![
            edge("e0", 0, 1, ""),
            edge("e1", 0, 2, ""),
            edge("e2", 1, 4, ""),
            edge("e3", 2, 3, ""),
        ],
    );
    let u_lay = layout_diagram(&untangle, LayoutConfig::default());
    check(
        audit_layout_invariants(&u_lay).is_empty()
            && u_lay.nodes[2].rect.y < u_lay.nodes[1].rect.y
            && u_lay
                .edges
                .iter()
                .all(|e| e.hops.is_empty() && !e.used_fallback),
        "barycenter untangle check failed",
    )?;

    // 7. Hot geometry stack-only predicate sanity check.
    let r = Rect {
        x: 100,
        y: 50,
        w: 140,
        h: 60,
    };
    let s1 = Segment {
        a: Point { x: 0, y: 80 },
        b: Point { x: 300, y: 80 },
    };
    let s2 = Segment {
        a: Point { x: 150, y: 0 },
        b: Point { x: 150, y: 200 },
    };
    let s3 = Segment {
        a: Point { x: 0, y: 20 },
        b: Point { x: 300, y: 20 },
    };
    check(
        s1.pierces_rect_interior(r)
            && !s3.pierces_rect_interior(r)
            && s1.proper_cross_point(s2) == Some(Point { x: 150, y: 80 })
            && !s1.collinear_overlap_strict(s3),
        "hot geometry predicate check failed",
    )?;
    Ok(())
}

fn verify_abi_and_editor() -> Result<(), String> {
    check(abi_version() == 1, "ABI version must be 1")?;
    let raw = serde_json::to_vec(&demo_sop_diagram()).map_err(|e| e.to_string())?;
    let mut tiny = [0u8; 8];
    let needed = render_svg_into(&raw, &mut tiny);
    check(needed < -8, "ABI tiny buffer probe failed")?;

    let cap = (-needed) as usize;
    let mut buf = vec![0u8; cap];
    let written = render_svg_into(&raw, &mut buf);
    check(written == -needed, "ABI retry size mismatch")?;
    let svg = std::str::from_utf8(&buf).map_err(|e| e.to_string())?;
    check(
        svg.starts_with("<svg ") && svg.contains("Expense Approval SOP"),
        "ABI SVG output check failed",
    )?;

    let mut lbuf = vec![0u8; 65_536];
    let lw = layout_json_into(&raw, &mut lbuf);
    check(lw > 0, "ABI layout_json_into failed")?;
    let decoded: LayoutResult =
        serde_json::from_slice(&lbuf[..(lw as usize)]).map_err(|e| e.to_string())?;
    check(
        decoded.nodes.len() == 7 && decoded.edges.len() == 7,
        "ABI layout round-trip mismatch",
    )?;

    let mut cbuf = vec![0u8; 4096];
    let cw = check_json_into(&raw, &mut cbuf);
    check(cw > 0, "ABI check_json_into failed")?;
    let crep: ValidationReport =
        serde_json::from_slice(&cbuf[..(cw as usize)]).map_err(|e| e.to_string())?;
    check(crep.valid && crep.issues.is_empty(), "ABI check failed")?;

    // Concrete editor undo + bend clearing on move.
    let mut ed = DiagramEditor::new(2, 4, 8);
    ed.apply_edit(EditAction::AddNode { lane: 0 })
        .map_err(|e| e.to_string())?;
    ed.apply_edit(EditAction::AddNode { lane: 1 })
        .map_err(|e| e.to_string())?;
    ed.apply_edit(EditAction::Connect { from: 0, to: 1 })
        .map_err(|e| e.to_string())?;
    ed.apply_edit(EditAction::PinBend { from: 0, to: 1 })
        .map_err(|e| e.to_string())?;
    let before_move = ed.to_view();
    check(before_move.bend_mask != 0, "expected pinned bend")?;
    ed.apply_edit(EditAction::MoveNode {
        node: 1,
        to_lane: 0,
    })
    .map_err(|e| e.to_string())?;
    check(ed.to_view().bend_mask == 0, "move did not clear bend")?;
    ed.apply_edit(EditAction::Undo).map_err(|e| e.to_string())?;
    check(
        ed.to_view().node_lanes == before_move.node_lanes
            && ed.to_view().bend_mask == before_move.bend_mask,
        "undo did not restore state",
    )?;
    check(
        audit_layout_invariants(&layout_diagram(&ed.to_diagram(), LayoutConfig::default()))
            .is_empty(),
        "editor diagram layout failed invariants",
    )?;
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut traces_dir: Option<PathBuf> = None;
    let mut idx = 0usize;
    while idx < args.len() {
        if args[idx] == "--traces" {
            let dir = args
                .get(idx + 1)
                .ok_or_else(|| "missing directory argument after --traces".to_owned())?;
            traces_dir = Some(PathBuf::from(dir));
            idx += 2;
        } else {
            return Err(format!("unknown verify_core argument: {}", args[idx]));
        }
    }

    verify_iso5807_and_svg()?;
    verify_routing_regressions()?;
    verify_abi_and_editor()?;
    prop_safety::verify_safety_properties()?;
    prop_layout::verify_layout_properties()?;
    oracle::verify_differential_astar_oracle()?;
    oracle::verify_mutation_gates()?;
    oracle::verify_large_150_node_stress()?;

    if let Some(dir) = traces_dir {
        conformance::write_core_traces(&dir)?;
    }

    println!(
        "ok: verify_core passed ISO 5807, routing, ABI, 12 property suites, 64-grid Dijkstra oracle, mutation gates, and 150-node stress checks"
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("verify_core failed: {msg}");
            ExitCode::FAILURE
        }
    }
}
