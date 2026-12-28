//! Resource-bound checks and strict ISO 5807:1985 structural validation.

mod audit;

pub use audit::{audit_layout_invariants, check_diagram};

use std::collections::{BTreeMap, BTreeSet};

use crate::types::{
    DiagramSpec, LayoutConfig, NodeKind, ResourceLimits, Severity, ValidationIssue,
    ValidationReport,
};

fn connector_group_key(kind: NodeKind, label: &str) -> String {
    match kind {
        NodeKind::OffPageConnector => format!("off:{label}"),
        _ => format!("on:{label}"),
    }
}

fn check_str_limit(
    val: &str,
    limit: u64,
    code: &str,
    desc: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if (val.len() as u64) > limit {
        issues.push(ValidationIssue {
            code: code.to_owned(),
            severity: Severity::Error,
            message: format!("{desc} length {} exceeds limit {limit}", val.len()),
        });
    }
}

fn check_opt_str_limit(
    val: Option<&str>,
    limit: u64,
    desc: &str,
    issues: &mut Vec<ValidationIssue>,
) {
    if let Some(s) = val {
        check_str_limit(s, limit, "limit_label_bytes", desc, issues);
    }
}

fn check_dim_range(val: i64, lo: i64, hi: i64, name: &str, issues: &mut Vec<ValidationIssue>) {
    if val < lo || val > hi {
        issues.push(ValidationIssue {
            code: "limit_config".to_owned(),
            severity: Severity::Error,
            message: format!("config.{name} ({val}) must be in {lo}..={hi}"),
        });
    }
}

/// Validates layout dimensions and spacing to prevent inverted boxes, escaped lanes, or overflow.
pub fn validate_layout_config(cfg: LayoutConfig, issues: &mut Vec<ValidationIssue>) {
    check_dim_range(cfg.cell_w, 1, 10_000, "cell_w", issues);
    check_dim_range(cfg.cell_h, 1, 10_000, "cell_h", issues);
    check_dim_range(cfg.node_w, 1, 10_000, "node_w", issues);
    check_dim_range(cfg.node_h, 1, 10_000, "node_h", issues);
    check_dim_range(cfg.track_gap, 1, 1_000, "track_gap", issues);
    check_dim_range(cfg.lane_pad_x, 0, 2_000, "lane_pad_x", issues);
    check_dim_range(cfg.lane_pad_y, 0, 2_000, "lane_pad_y", issues);
    check_dim_range(cfg.header_w, 0, 2_000, "header_w", issues);
    check_dim_range(cfg.header_h, 0, 2_000, "header_h", issues);
    check_dim_range(cfg.margin, 0, 2_000, "margin", issues);
    check_dim_range(cfg.title_h, 0, 2_000, "title_h", issues);
}

/// Validates input complexity against `limits` before running expensive layout or routing work.
pub fn validate_resource_limits(
    spec: &DiagramSpec,
    limits: ResourceLimits,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let lim = limits.max_label_bytes;
    check_str_limit(
        &spec.title,
        lim,
        "limit_title_bytes",
        "diagram title",
        &mut issues,
    );
    if (spec.lanes.len() as u64) > limits.max_lanes {
        issues.push(ValidationIssue {
            code: "limit_lanes".to_owned(),
            severity: Severity::Error,
            message: format!(
                "lane count {} exceeds limit {}",
                spec.lanes.len(),
                limits.max_lanes
            ),
        });
    }
    if (spec.nodes.len() as u64) > limits.max_nodes {
        issues.push(ValidationIssue {
            code: "limit_nodes".to_owned(),
            severity: Severity::Error,
            message: format!(
                "node count {} exceeds limit {}",
                spec.nodes.len(),
                limits.max_nodes
            ),
        });
    }
    if (spec.edges.len() as u64) > limits.max_edges {
        issues.push(ValidationIssue {
            code: "limit_edges".to_owned(),
            severity: Severity::Error,
            message: format!(
                "edge count {} exceeds limit {}",
                spec.edges.len(),
                limits.max_edges
            ),
        });
    }
    if let Some(cfg) = spec.config {
        validate_layout_config(cfg, &mut issues);
    }
    if let Some(th) = &spec.theme {
        check_str_limit(
            &th.font_family,
            lim,
            "limit_label_bytes",
            "theme.font_family",
            &mut issues,
        );
        check_opt_str_limit(
            th.background.as_deref(),
            lim,
            "theme.background",
            &mut issues,
        );
        check_opt_str_limit(th.stroke.as_deref(), lim, "theme.stroke", &mut issues);
        check_opt_str_limit(th.text.as_deref(), lim, "theme.text", &mut issues);
        check_opt_str_limit(
            th.lane_header_fill.as_deref(),
            lim,
            "theme.lane_header_fill",
            &mut issues,
        );
        check_opt_str_limit(
            th.lane_even_fill.as_deref(),
            lim,
            "theme.lane_even_fill",
            &mut issues,
        );
        check_opt_str_limit(
            th.lane_odd_fill.as_deref(),
            lim,
            "theme.lane_odd_fill",
            &mut issues,
        );
    }
    if let Some(m) = &spec.metadata {
        check_str_limit(
            &m.document_id,
            lim,
            "limit_label_bytes",
            "metadata.document_id",
            &mut issues,
        );
        check_str_limit(
            &m.revision,
            lim,
            "limit_label_bytes",
            "metadata.revision",
            &mut issues,
        );
        check_str_limit(
            &m.effective_date,
            lim,
            "limit_label_bytes",
            "metadata.effective_date",
            &mut issues,
        );
        check_str_limit(
            &m.owner,
            lim,
            "limit_label_bytes",
            "metadata.owner",
            &mut issues,
        );
        check_str_limit(
            &m.approver,
            lim,
            "limit_label_bytes",
            "metadata.approver",
            &mut issues,
        );
        check_str_limit(
            &m.classification,
            lim,
            "limit_label_bytes",
            "metadata.classification",
            &mut issues,
        );
    }
    for l in &spec.lanes {
        check_str_limit(
            &l.id,
            lim,
            "limit_label_bytes",
            &format!("lane '{}' id", l.id),
            &mut issues,
        );
        check_str_limit(
            &l.title,
            lim,
            "limit_label_bytes",
            &format!("lane '{}' title", l.id),
            &mut issues,
        );
    }
    for nd in &spec.nodes {
        check_str_limit(
            &nd.id,
            lim,
            "limit_label_bytes",
            &format!("node '{}' id", nd.id),
            &mut issues,
        );
        check_str_limit(
            &nd.label,
            lim,
            "limit_label_bytes",
            &format!("node '{}' label", nd.id),
            &mut issues,
        );
        if let Some(c) = nd.col
            && c > limits.max_col
        {
            issues.push(ValidationIssue {
                code: "limit_col".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "node '{}' column {c} exceeds limit {}",
                    nd.id, limits.max_col
                ),
            });
        }
    }
    for e in &spec.edges {
        check_str_limit(
            &e.id,
            lim,
            "limit_label_bytes",
            &format!("edge '{}' id", e.id),
            &mut issues,
        );
        check_str_limit(
            &e.label,
            lim,
            "limit_label_bytes",
            &format!("edge '{}' label", e.id),
            &mut issues,
        );
        if (e.manual_bends.len() as u64) > limits.max_bends_per_edge {
            issues.push(ValidationIssue {
                code: "limit_bends".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "edge '{}' bend count {} exceeds limit {}",
                    e.id,
                    e.manual_bends.len(),
                    limits.max_bends_per_edge
                ),
            });
        }
    }
    issues
}

/// Linear-time `O(N + M)` BFS reachability over a flat adjacency list, bridging paired connectors.
fn trace_reachability(
    spec: &DiagramSpec,
    seeds: &[usize],
    adj_head: &[i64],
    adj_next: &[i64],
    adj_to: &[usize],
    src_conns: &[usize],
    dst_conns: &[usize],
) -> Vec<bool> {
    let n = spec.nodes.len();
    let mut visited = vec![false; n];
    let mut is_src_conn = vec![false; n];
    for &c in src_conns {
        is_src_conn[c] = true;
    }

    let mut queue = Vec::with_capacity(n);
    for &s in seeds {
        visited[s] = true;
        queue.push(s);
    }
    let mut head = 0usize;
    while head < queue.len() {
        let cur = queue[head];
        head += 1;
        let mut ei = adj_head[cur];
        while ei >= 0 {
            let idx = ei as usize;
            let nb = adj_to[idx];
            if !visited[nb] {
                visited[nb] = true;
                queue.push(nb);
            }
            ei = adj_next[idx];
        }
        if is_src_conn[cur] {
            let ck = spec.nodes[cur].kind;
            let clbl = spec.nodes[cur].label.trim();
            for &j in dst_conns {
                if !visited[j] && spec.nodes[j].kind == ck && spec.nodes[j].label.trim() == clbl {
                    visited[j] = true;
                    queue.push(j);
                }
            }
        }
    }
    visited
}

fn validate_diagram_checked(spec: &DiagramSpec) -> ValidationReport {
    let mut issues = Vec::new();
    let lane_count = spec.lanes.len();
    let node_count = spec.nodes.len();
    let edge_count = spec.edges.len();

    if lane_count == 0 {
        issues.push(ValidationIssue {
            code: "no_lanes".to_owned(),
            severity: Severity::Error,
            message: "diagram must declare at least one swimlane".to_owned(),
        });
    }

    let mut seen_nodes: BTreeSet<&str> = BTreeSet::new();
    let mut start_indices = Vec::new();
    let mut end_indices = Vec::new();
    let mut flow_node_count = 0usize;

    for (i, nd) in spec.nodes.iter().enumerate() {
        if !seen_nodes.insert(nd.id.as_str()) {
            issues.push(ValidationIssue {
                code: "duplicate_node_id".to_owned(),
                severity: Severity::Error,
                message: format!("duplicate node id '{}'", nd.id),
            });
        }
        if lane_count > 0 && (nd.lane as usize) >= lane_count {
            issues.push(ValidationIssue {
                code: "lane_out_of_range".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "node '{}' references lane {} >= {lane_count}",
                    nd.id, nd.lane
                ),
            });
        }
        if nd.kind != NodeKind::Annotation {
            flow_node_count += 1;
        }
        match nd.kind {
            NodeKind::Start => start_indices.push(i),
            NodeKind::End => end_indices.push(i),
            _ => {}
        }
    }

    let mut flow_out = vec![0u64; node_count];
    let mut flow_in = vec![0u64; node_count];
    let mut ann_links = vec![0u64; node_count];
    let mut fwd_head = vec![-1i64; node_count];
    let mut fwd_next = vec![-1i64; edge_count];
    let mut fwd_to = vec![0usize; edge_count];
    let mut rev_head = vec![-1i64; node_count];
    let mut rev_next = vec![-1i64; edge_count];
    let mut rev_to = vec![0usize; edge_count];

    for (ei, e) in spec.edges.iter().enumerate() {
        let from = e.from as usize;
        let to = e.to as usize;
        if from >= node_count || to >= node_count {
            issues.push(ValidationIssue {
                code: "edge_endpoint_out_of_range".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "edge '{}' references missing node ({} -> {})",
                    e.id, e.from, e.to
                ),
            });
        } else if from == to {
            issues.push(ValidationIssue {
                code: "iso5807_self_loop".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "ISO 5807: edge '{}' is a self-loop on node {}",
                    e.id, e.from
                ),
            });
        } else {
            let from_ann = spec.nodes[from].kind == NodeKind::Annotation;
            let to_ann = spec.nodes[to].kind == NodeKind::Annotation;
            if from_ann || to_ann {
                if from_ann {
                    ann_links[from] += 1;
                }
                if to_ann {
                    ann_links[to] += 1;
                }
            } else {
                flow_out[from] += 1;
                flow_in[to] += 1;
                fwd_to[ei] = to;
                fwd_next[ei] = fwd_head[from];
                fwd_head[from] = ei as i64;
                rev_to[ei] = from;
                rev_next[ei] = rev_head[to];
                rev_head[to] = ei as i64;
                if spec.nodes[from].kind == NodeKind::Decision && e.label.trim().is_empty() {
                    issues.push(ValidationIssue {
                        code: "iso5807_decision_unlabeled_branch".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 10.3.2: outgoing edge '{}' from decision '{}' must carry a branch label",
                            e.id, spec.nodes[from].id
                        ),
                    });
                }
            }
        }
    }

    if flow_node_count > 0 && start_indices.is_empty() {
        issues.push(ValidationIssue {
            code: "iso5807_missing_start".to_owned(),
            severity: Severity::Error,
            message: "ISO 5807 clause 9.4.2: flowchart must include a Start terminator".to_owned(),
        });
    }
    if flow_node_count > 0 && end_indices.is_empty() {
        issues.push(ValidationIssue {
            code: "iso5807_missing_end".to_owned(),
            severity: Severity::Error,
            message: "ISO 5807 clause 9.4.2: flowchart must include an End terminator".to_owned(),
        });
    }

    let mut conn_total: BTreeMap<String, u64> = BTreeMap::new();
    let mut conn_out: BTreeMap<String, u64> = BTreeMap::new();
    let mut conn_in: BTreeMap<String, u64> = BTreeMap::new();
    let mut conn_labels: BTreeMap<String, String> = BTreeMap::new();
    let mut out_conns = Vec::new();
    let mut in_conns = Vec::new();

    for (i, nd) in spec.nodes.iter().enumerate() {
        let id = nd.id.as_str();
        match nd.kind {
            NodeKind::Start => {
                if flow_in[i] > 0 {
                    issues.push(ValidationIssue {
                        code: "iso5807_start_incoming".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.4.2: Start terminator '{id}' must not have incoming flow edges"
                        ),
                    });
                }
                if flow_out[i] == 0 {
                    issues.push(ValidationIssue {
                        code: "iso5807_start_no_outgoing".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.4.2: Start terminator '{id}' must have at least one outgoing flow edge"
                        ),
                    });
                }
            }
            NodeKind::End => {
                if flow_out[i] > 0 {
                    issues.push(ValidationIssue {
                        code: "iso5807_end_outgoing".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.4.2: End terminator '{id}' must not have outgoing flow edges"
                        ),
                    });
                }
                if flow_in[i] == 0 {
                    issues.push(ValidationIssue {
                        code: "iso5807_end_no_incoming".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.4.2: End terminator '{id}' must have at least one incoming flow edge"
                        ),
                    });
                }
            }
            NodeKind::Decision => {
                if flow_out[i] < 2 {
                    issues.push(ValidationIssue {
                        code: "iso5807_decision_branching".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.2.6: decision node '{id}' has {} outgoing edge(s), expected >= 2",
                            flow_out[i]
                        ),
                    });
                }
            }
            NodeKind::Connector | NodeKind::OffPageConnector => {
                let lbl = nd.label.trim();
                if lbl.is_empty() {
                    issues.push(ValidationIssue {
                        code: "iso5807_unlabeled_connector".to_owned(),
                        severity: Severity::Error,
                        message: format!(
                            "ISO 5807 clause 9.4.1: connector '{id}' must have a non-empty pairing label"
                        ),
                    });
                } else {
                    let key = connector_group_key(nd.kind, lbl);
                    *conn_total.entry(key.clone()).or_insert(0) += 1;
                    conn_labels.insert(key.clone(), lbl.to_owned());
                    let is_out = flow_in[i] >= 1 && flow_out[i] == 0;
                    let is_in = flow_in[i] == 0 && flow_out[i] >= 1;
                    if is_out {
                        *conn_out.entry(key).or_insert(0) += 1;
                        out_conns.push(i);
                    } else if is_in {
                        *conn_in.entry(key).or_insert(0) += 1;
                        in_conns.push(i);
                    } else {
                        issues.push(ValidationIssue {
                            code: "iso5807_connector_direction".to_owned(),
                            severity: Severity::Error,
                            message: format!(
                                "ISO 5807 clause 9.4.1: connector '{id}' ('{lbl}') must be exclusively an out-connector (in>=1, out=0) or in-connector (in=0, out>=1)"
                            ),
                        });
                    }
                }
            }
            NodeKind::Annotation if ann_links[i] == 0 => {
                issues.push(ValidationIssue {
                    code: "iso5807_unattached_annotation".to_owned(),
                    severity: Severity::Warning,
                    message: format!(
                        "ISO 5807 clause 9.3.2: annotation '{id}' is not linked to any flowchart symbol"
                    ),
                });
            }
            _ => {}
        }
    }

    for (key, &count) in &conn_total {
        let lbl = conn_labels.get(key).map_or(key.as_str(), String::as_str);
        if count < 2 {
            issues.push(ValidationIssue {
                code: "iso5807_unpaired_connector".to_owned(),
                severity: Severity::Error,
                message: format!(
                    "ISO 5807 clause 9.4.1: connector '{lbl}' appears {count} time(s), expected a matching out/in pair"
                ),
            });
        } else {
            let outs = conn_out.get(key).copied().unwrap_or(0);
            let ins = conn_in.get(key).copied().unwrap_or(0);
            if outs == 0 || ins == 0 {
                issues.push(ValidationIssue {
                    code: "iso5807_connector_direction".to_owned(),
                    severity: Severity::Error,
                    message: format!(
                        "ISO 5807 clause 9.4.1: connector group '{lbl}' must contain at least one out-connector and one in-connector"
                    ),
                });
            }
        }
    }

    if !start_indices.is_empty() {
        let visited = trace_reachability(
            spec,
            &start_indices,
            &fwd_head,
            &fwd_next,
            &fwd_to,
            &out_conns,
            &in_conns,
        );
        for (i, nd) in spec.nodes.iter().enumerate() {
            if nd.kind != NodeKind::Annotation && !visited[i] {
                issues.push(ValidationIssue {
                    code: "iso5807_unreachable_node".to_owned(),
                    severity: Severity::Error,
                    message: format!(
                        "ISO 5807 clause 10.2: node '{}' is unreachable from any Start terminator",
                        nd.id
                    ),
                });
            }
        }
    }

    if !end_indices.is_empty() {
        let can_end = trace_reachability(
            spec,
            &end_indices,
            &rev_head,
            &rev_next,
            &rev_to,
            &in_conns,
            &out_conns,
        );
        for (i, nd) in spec.nodes.iter().enumerate() {
            if nd.kind != NodeKind::Annotation && !can_end[i] {
                issues.push(ValidationIssue {
                    code: "iso5807_dead_end_node".to_owned(),
                    severity: Severity::Error,
                    message: format!(
                        "ISO 5807 clause 10.2: node '{}' has no path to an End terminator",
                        nd.id
                    ),
                });
            }
        }
    }

    let has_error = issues.iter().any(|iss| iss.severity == Severity::Error);
    ValidationReport {
        valid: !has_error,
        issues,
    }
}

/// Validates structural integrity, resource bounds, and strict ISO 5807:1985 conformance on `spec`.
pub fn validate_diagram(spec: &DiagramSpec) -> ValidationReport {
    let limit_issues = validate_resource_limits(spec, ResourceLimits::default());
    if !limit_issues.is_empty() {
        return ValidationReport {
            valid: false,
            issues: limit_issues,
        };
    }
    validate_diagram_checked(spec)
}
