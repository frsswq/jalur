//! Property suites for input safety, resource bounds, XML escaping, ABI sizing, and UTF-8 wrapping.

use jalur_core::{
    CrossingStyle, DiagramSpec, Direction, DocumentMetadata, EdgeSpec, LaneSpec, LayoutConfig,
    NodeKind, NodeSpec, Point, ResourceLimits, SvgTheme, ThemePreset, ValidationReport,
    check_diagram, check_json_into, layout_diagram, layout_json_into, render_svg, render_svg_into,
    validate_resource_limits, wrap_label_lines,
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
    lanes: Vec<LaneSpec>,
    nodes: Vec<NodeSpec>,
    edges: Vec<EdgeSpec>,
) -> DiagramSpec {
    DiagramSpec {
        schema_version: "1.0".to_owned(),
        title,
        direction: Direction::Horizontal,
        crossing_style: CrossingStyle::IsoStraight,
        config: None,
        theme: None,
        metadata: None,
        lanes,
        nodes,
        edges,
    }
}

pub(crate) fn verify_safety_properties() -> Result<(), String> {
    prop_input_safety_fuzz()?;
    prop_svg_xml_escaping()?;
    prop_config_and_string_limits()?;
    prop_ffi_sizing_and_check_parity()?;
    prop_wrap_label_utf8_safety()?;
    Ok(())
}

fn prop_input_safety_fuzz() -> Result<(), String> {
    let mut rng = Rng::new(777);
    for trial in 0..24usize {
        let kind = rng.pick(7);
        if kind == 6 {
            let tight = ResourceLimits {
                max_nodes: 3,
                max_edges: 2,
                ..ResourceLimits::default()
            };
            let check_nodes = rng.bool();
            let nodes = if check_nodes {
                vec![
                    NodeSpec {
                        id: "n0".to_owned(),
                        lane: 0,
                        kind: NodeKind::Start,
                        label: "0".to_owned(),
                        col: None,
                    },
                    NodeSpec {
                        id: "n1".to_owned(),
                        lane: 0,
                        kind: NodeKind::Process,
                        label: "1".to_owned(),
                        col: None,
                    },
                    NodeSpec {
                        id: "n2".to_owned(),
                        lane: 0,
                        kind: NodeKind::Process,
                        label: "2".to_owned(),
                        col: None,
                    },
                    NodeSpec {
                        id: "n3".to_owned(),
                        lane: 0,
                        kind: NodeKind::End,
                        label: "3".to_owned(),
                        col: None,
                    },
                ]
            } else {
                vec![
                    NodeSpec {
                        id: "n0".to_owned(),
                        lane: 0,
                        kind: NodeKind::Start,
                        label: "0".to_owned(),
                        col: None,
                    },
                    NodeSpec {
                        id: "n1".to_owned(),
                        lane: 0,
                        kind: NodeKind::End,
                        label: "1".to_owned(),
                        col: None,
                    },
                ]
            };
            let edges = if check_nodes {
                Vec::new()
            } else {
                vec![
                    make_edge("e0".to_owned(), 0, 1, String::new()),
                    make_edge("e1".to_owned(), 0, 1, String::new()),
                    make_edge("e2".to_owned(), 0, 1, String::new()),
                ]
            };
            let spec = make_spec(
                "Tight Limits".to_owned(),
                vec![LaneSpec {
                    id: "l0".to_owned(),
                    title: "Ops".to_owned(),
                }],
                nodes,
                edges,
            );
            let issues = validate_resource_limits(&spec, tight);
            let want = if check_nodes {
                "limit_nodes"
            } else {
                "limit_edges"
            };
            check(
                issues.first().is_some_and(|i| i.code == want),
                format!("input_safety_fuzz trial {trial} expected {want}"),
            )?;
            continue;
        }

        let (raw, want_code): (Vec<u8>, &str) = match kind {
            0 => (
                vec![0xff, 0xfe, 0x80, rng.pick(256) as u8, 0xc0],
                "invalid_utf8",
            ),
            1 => {
                let n_junk = rng.range(1, 16);
                let mut s = "{".to_owned();
                for _ in 0..n_junk {
                    s.push_str(if rng.bool() { "\"x\":" } else { "][" });
                }
                (s.into_bytes(), "invalid_json")
            }
            2 => {
                let extra = rng.range(1, 6);
                let lanes = (0..(64 + extra))
                    .map(|l| LaneSpec {
                        id: format!("l{l}"),
                        title: format!("L{l}"),
                    })
                    .collect();
                let spec = make_spec(
                    "Too Many Lanes".to_owned(),
                    lanes,
                    vec![NodeSpec {
                        id: "s".to_owned(),
                        lane: 0,
                        kind: NodeKind::Start,
                        label: "S".to_owned(),
                        col: None,
                    }],
                    Vec::new(),
                );
                let bytes = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
                (bytes, "limit_lanes")
            }
            3 => {
                let bad_col = 513 + rng.pick(5000) as u64;
                let spec = make_spec(
                    "Col Bomb".to_owned(),
                    vec![LaneSpec {
                        id: "l0".to_owned(),
                        title: "Ops".to_owned(),
                    }],
                    vec![NodeSpec {
                        id: "s".to_owned(),
                        lane: 0,
                        kind: NodeKind::Start,
                        label: "S".to_owned(),
                        col: Some(bad_col),
                    }],
                    Vec::new(),
                );
                let bytes = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
                (bytes, "limit_col")
            }
            4 => {
                let n_bends = 33 + rng.pick(8);
                let bends = (0..n_bends)
                    .map(|b| Point {
                        x: (b * 10) as i64,
                        y: 100,
                    })
                    .collect();
                let spec = make_spec(
                    "Bend Bomb".to_owned(),
                    vec![LaneSpec {
                        id: "l0".to_owned(),
                        title: "Ops".to_owned(),
                    }],
                    vec![
                        NodeSpec {
                            id: "s".to_owned(),
                            lane: 0,
                            kind: NodeKind::Start,
                            label: "S".to_owned(),
                            col: None,
                        },
                        NodeSpec {
                            id: "e".to_owned(),
                            lane: 0,
                            kind: NodeKind::End,
                            label: "E".to_owned(),
                            col: None,
                        },
                    ],
                    vec![EdgeSpec {
                        id: "e0".to_owned(),
                        from: 0,
                        to: 1,
                        label: String::new(),
                        from_port: None,
                        to_port: None,
                        manual_bends: bends,
                    }],
                );
                let bytes = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
                (bytes, "limit_bends")
            }
            _ => {
                let big = "abcdefgh".repeat(130);
                let over_title = rng.bool();
                let spec = make_spec(
                    if over_title {
                        big.clone()
                    } else {
                        "Ok Title".to_owned()
                    },
                    vec![LaneSpec {
                        id: "l0".to_owned(),
                        title: "Ops".to_owned(),
                    }],
                    vec![NodeSpec {
                        id: "s".to_owned(),
                        lane: 0,
                        kind: NodeKind::Start,
                        label: if over_title { "S".to_owned() } else { big },
                        col: None,
                    }],
                    Vec::new(),
                );
                let bytes = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
                (
                    bytes,
                    if over_title {
                        "limit_title_bytes"
                    } else {
                        "limit_label_bytes"
                    },
                )
            }
        };

        let mut out = vec![0u8; 8192];
        let lr = layout_json_into(&raw, &mut out[..64]);
        let sr = render_svg_into(&raw, &mut out[..64]);
        let cn = check_json_into(&raw, &mut out);
        check(
            lr == -1 && sr == -1 && cn > 0,
            format!("input_safety_fuzz trial {trial}: lr={lr} sr={sr} cn={cn}"),
        )?;
        let txt = std::str::from_utf8(&out[..(cn as usize)]).map_err(|e| e.to_string())?;
        let rep: ValidationReport = serde_json::from_str(txt).map_err(|e| e.to_string())?;
        check(
            !rep.valid && rep.issues.first().is_some_and(|i| i.code == want_code),
            format!("input_safety_fuzz trial {trial}: expected {want_code}, got {rep:?}"),
        )?;
    }
    Ok(())
}

fn prop_svg_xml_escaping() -> Result<(), String> {
    let mut rng = Rng::new(8001);
    let payloads = [
        "\"/><script>alert(1)</script><rect fill=\"",
        "A & B < C > D 'quoted' \"double\"",
        "font\" onload=\"evil()",
        "<img src=x onerror=1>",
    ];
    for trial in 0..32usize {
        let p0 = payloads[rng.pick(payloads.len())].to_owned();
        let p1 = payloads[rng.pick(payloads.len())].to_owned();
        let p2 = payloads[rng.pick(payloads.len())].to_owned();
        let preset = match rng.pick(3) {
            0 => ThemePreset::Light,
            1 => ThemePreset::Dark,
            _ => ThemePreset::Print,
        };
        let mut spec = make_spec(
            p0.clone(),
            vec![LaneSpec {
                id: p0.clone(),
                title: p1.clone(),
            }],
            vec![
                NodeSpec {
                    id: p0.clone(),
                    lane: 0,
                    kind: NodeKind::Start,
                    label: p1.clone(),
                    col: None,
                },
                NodeSpec {
                    id: format!("end_{}", rng.pick(99)),
                    lane: 0,
                    kind: NodeKind::End,
                    label: p2.clone(),
                    col: None,
                },
            ],
            vec![make_edge(p2.clone(), 0, 1, p0.clone())],
        );
        spec.theme = Some(SvgTheme {
            preset,
            font_family: p1.clone(),
            background: Some(p0.clone()),
            stroke: Some(p2.clone()),
            text: Some(p1.clone()),
            lane_header_fill: Some(p0.clone()),
            lane_even_fill: Some(p2.clone()),
            lane_odd_fill: Some(p1.clone()),
        });
        spec.metadata = Some(DocumentMetadata {
            document_id: p0,
            revision: p1,
            owner: p2,
            ..DocumentMetadata::default()
        });
        let svg = render_svg(&layout_diagram(&spec, LayoutConfig::default()));
        check(
            svg.starts_with("<svg ")
                && svg.ends_with("</svg>\n")
                && !svg.contains("<script>")
                && !svg.contains("<img ")
                && !svg.contains("onload=\"evil()"),
            format!("svg_xml_escaping failed on trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_config_and_string_limits() -> Result<(), String> {
    let mut rng = Rng::new(8002);
    let big = "abcdefgh".repeat(130);
    for trial in 0..36usize {
        let mode = rng.pick(9);
        let mut spec = make_spec(
            "LimitTest".to_owned(),
            vec![LaneSpec {
                id: "l0".to_owned(),
                title: "Ops".to_owned(),
            }],
            vec![
                NodeSpec {
                    id: "s".to_owned(),
                    lane: 0,
                    kind: NodeKind::Start,
                    label: "S".to_owned(),
                    col: None,
                },
                NodeSpec {
                    id: "e".to_owned(),
                    lane: 0,
                    kind: NodeKind::End,
                    label: "E".to_owned(),
                    col: None,
                },
            ],
            vec![make_edge("e0".to_owned(), 0, 1, String::new())],
        );
        let mut want_code = "limit_config";
        match mode {
            0 => {
                spec.config = Some(LayoutConfig {
                    node_w: -(rng.pick(50) as i64),
                    ..LayoutConfig::default()
                });
            }
            1 => {
                spec.config = Some(LayoutConfig {
                    node_h: -(rng.pick(50) as i64),
                    ..LayoutConfig::default()
                });
            }
            2 => {
                spec.config = Some(LayoutConfig {
                    track_gap: -(rng.pick(20) as i64),
                    ..LayoutConfig::default()
                });
            }
            3 => {
                spec.config = Some(LayoutConfig {
                    lane_pad_x: -(1 + rng.pick(100) as i64),
                    ..LayoutConfig::default()
                });
            }
            4 => {
                spec.config = Some(LayoutConfig {
                    cell_w: 10_001 + rng.pick(50_000) as i64,
                    ..LayoutConfig::default()
                });
            }
            5 => {
                spec.lanes[0].title.clone_from(&big);
                want_code = "limit_label_bytes";
            }
            6 => {
                spec.nodes[0].id.clone_from(&big);
                want_code = "limit_label_bytes";
            }
            7 => {
                spec.edges[0].id.clone_from(&big);
                want_code = "limit_label_bytes";
            }
            _ => {
                spec.theme = Some(SvgTheme {
                    background: Some(big.clone()),
                    ..SvgTheme::default()
                });
                want_code = "limit_label_bytes";
            }
        }

        let rep = check_diagram(&spec, LayoutConfig::default());
        check(
            !rep.valid && rep.issues.first().is_some_and(|i| i.code == want_code),
            format!("config_and_string_limits check trial {trial}"),
        )?;
        let raw = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
        let mut out = vec![0u8; 8192];
        let lr = layout_json_into(&raw, &mut out[..64]);
        let cn = check_json_into(&raw, &mut out);
        check(
            lr == -1 && cn > 0,
            format!("config_and_string_limits abi trial {trial}"),
        )?;
        let txt = std::str::from_utf8(&out[..(cn as usize)]).map_err(|e| e.to_string())?;
        let ffi_rep: ValidationReport = serde_json::from_str(txt).map_err(|e| e.to_string())?;
        check(
            !ffi_rep.valid && ffi_rep.issues.first().is_some_and(|i| i.code == want_code),
            format!("config_and_string_limits ffi report trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_ffi_sizing_and_check_parity() -> Result<(), String> {
    let mut rng = Rng::new(8003);
    for trial in 0..20usize {
        let valid_graph = rng.bool();
        let spec = make_spec(
            format!("FFI {}", rng.pick(1000)),
            vec![LaneSpec {
                id: "l0".to_owned(),
                title: "Ops".to_owned(),
            }],
            vec![
                NodeSpec {
                    id: "s".to_owned(),
                    lane: 0,
                    kind: NodeKind::Start,
                    label: "Start".to_owned(),
                    col: None,
                },
                NodeSpec {
                    id: "m".to_owned(),
                    lane: 0,
                    kind: if valid_graph {
                        NodeKind::Process
                    } else {
                        NodeKind::Decision
                    },
                    label: "Mid".to_owned(),
                    col: None,
                },
                NodeSpec {
                    id: "e".to_owned(),
                    lane: 0,
                    kind: NodeKind::End,
                    label: "End".to_owned(),
                    col: None,
                },
            ],
            vec![
                make_edge("e0".to_owned(), 0, 1, String::new()),
                make_edge("e1".to_owned(), 1, 2, String::new()),
            ],
        );
        let expected = check_diagram(&spec, LayoutConfig::default());
        let raw = serde_json::to_vec(&spec).map_err(|e| e.to_string())?;
        let probe_len = rng.pick(16);
        let mut tiny = vec![0u8; probe_len];
        let needed = check_json_into(&raw, &mut tiny);
        check(
            needed <= -2,
            format!("ffi_sizing trial {trial}: expected <= -2, got {needed}"),
        )?;
        let cap = (-needed) as usize;
        let mut exact_buf = vec![0u8; cap];
        let written = check_json_into(&raw, &mut exact_buf);
        check(
            written == -needed,
            format!("ffi_sizing trial {trial}: written {written} != {}", -needed),
        )?;
        let txt = std::str::from_utf8(&exact_buf).map_err(|e| e.to_string())?;
        let decoded: ValidationReport = serde_json::from_str(txt).map_err(|e| e.to_string())?;
        check(
            decoded == expected,
            format!("ffi_sizing parity mismatch trial {trial}"),
        )?;
    }
    Ok(())
}

fn prop_wrap_label_utf8_safety() -> Result<(), String> {
    let mut rng = Rng::new(8004);
    let tokens = [
        "alpha",
        "überprüfen",
        "日本語テスト",
        "🚀workflow🎯",
        "verylongunbreakabletoken123456789",
        " ",
        "\n",
    ];
    for trial in 0..40usize {
        let mut s = String::new();
        let parts = rng.range(1, 8);
        for _ in 0..parts {
            s.push_str(tokens[rng.pick(tokens.len())]);
            if rng.bool() {
                s.push(' ');
            }
        }
        let max_c = rng.pick(24);
        let lines = wrap_label_lines(&s, max_c);
        if s.trim().is_empty() {
            check(
                lines.is_empty(),
                format!("wrap_label trial {trial} expected empty"),
            )?;
        } else {
            check(
                !lines.is_empty() && lines.iter().all(|l| !l.is_empty()),
                format!("wrap_label trial {trial} produced empty line"),
            )?;
        }
    }
    Ok(())
}
