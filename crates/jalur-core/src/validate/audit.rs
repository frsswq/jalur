//! Exhaustive geometric invariant auditing and unified diagram validation.

use crate::layout::layout_diagram;
use crate::types::{
    DiagramSpec, LayoutConfig, LayoutResult, Segment, Severity, ValidationIssue, ValidationReport,
    edges_share_endpoint,
};
use crate::validate::{validate_diagram, validate_layout_config};

/// Exhaustively audits all geometric and routing invariants on a `LayoutResult`.
/// Returns an empty vector when every invariant holds.
pub fn audit_layout_invariants(layout: &LayoutResult) -> Vec<String> {
    let mut violations = Vec::new();

    // 1. Every node must have positive dimensions and stay within its swimlane content rectangle.
    for nd in &layout.nodes {
        if nd.rect.w <= 0 || nd.rect.h <= 0 {
            violations.push(format!(
                "node '{}' has non-positive dimensions ({}x{})",
                nd.id, nd.rect.w, nd.rect.h
            ));
        }
        let lane_idx = nd.lane as usize;
        if lane_idx >= layout.lanes.len() {
            violations.push(format!(
                "node '{}' has out-of-range lane {}",
                nd.id, nd.lane
            ));
        } else if !layout.lanes[lane_idx].content.contains_rect(nd.rect) {
            violations.push(format!("node '{}' escapes lane {} bounds", nd.id, nd.lane));
        }
    }

    // 2. No two nodes may overlap.
    let n_nodes = layout.nodes.len();
    for i in 0..n_nodes {
        for j in (i + 1)..n_nodes {
            if layout.nodes[i].rect.overlaps_rect(layout.nodes[j].rect) {
                violations.push(format!(
                    "nodes '{}' and '{}' overlap",
                    layout.nodes[i].id, layout.nodes[j].id
                ));
            }
        }
    }

    // 3. Every routed edge must start/end on its exact ports, be strictly orthogonal,
    //    and never pierce any node interior.
    let n_edges = layout.edges.len();
    for e in &layout.edges {
        if e.points.len() < 2 {
            violations.push(format!("edge '{}' has fewer than 2 points", e.id));
            continue;
        }
        if e.points[0] != e.start {
            violations.push(format!("edge '{}' does not start at its source port", e.id));
        }
        if e.points[e.points.len() - 1] != e.end {
            violations.push(format!("edge '{}' does not end at its target port", e.id));
        }
        for (s_idx, pair) in e.points.windows(2).enumerate() {
            let seg = Segment {
                a: pair[0],
                b: pair[1],
            };
            if !seg.is_orthogonal() {
                violations.push(format!(
                    "edge '{}' segment {s_idx} is non-orthogonal or zero-length",
                    e.id
                ));
            }
            for nd in &layout.nodes {
                if seg.pierces_rect_interior(nd.rect) {
                    violations.push(format!(
                        "edge '{}' pierces interior of node '{}'",
                        e.id, nd.id
                    ));
                }
            }
        }
    }

    // 4. Unrelated edges (not sharing a start or end port) must never have collinear overlaps.
    for i in 0..n_edges {
        if layout.edges[i].points.len() < 2 {
            continue;
        }
        for j in (i + 1)..n_edges {
            if edges_share_endpoint(
                layout.edges[i].start,
                layout.edges[i].end,
                layout.edges[j].start,
                layout.edges[j].end,
            ) {
                continue;
            }
            if layout.edges[j].points.len() < 2 {
                continue;
            }
            for pair_i in layout.edges[i].points.windows(2) {
                let seg_i = Segment {
                    a: pair_i[0],
                    b: pair_i[1],
                };
                for pair_j in layout.edges[j].points.windows(2) {
                    let seg_j = Segment {
                        a: pair_j[0],
                        b: pair_j[1],
                    };
                    if seg_i.collinear_overlap_strict(seg_j) {
                        violations.push(format!(
                            "unrelated edges '{}' and '{}' overlap collinearly",
                            layout.edges[i].id, layout.edges[j].id
                        ));
                    }
                }
            }
        }
    }

    // 5. Every recorded jump-hop must lie on a proper interior crossing (never on an endpoint).
    for i in 0..n_edges {
        let len_i = layout.edges[i].points.len();
        for &hop in &layout.edges[i].hops {
            if hop == layout.edges[i].start || hop == layout.edges[i].end {
                violations.push(format!(
                    "edge '{}' placed a hop on an endpoint",
                    layout.edges[i].id
                ));
            }
            let mut matched = false;
            'outer: for j in 0..n_edges {
                if i == j || len_i < 2 || layout.edges[j].points.len() < 2 {
                    continue;
                }
                for pair_i in layout.edges[i].points.windows(2) {
                    let seg_i = Segment {
                        a: pair_i[0],
                        b: pair_i[1],
                    };
                    for pair_j in layout.edges[j].points.windows(2) {
                        let seg_j = Segment {
                            a: pair_j[0],
                            b: pair_j[1],
                        };
                        if seg_i.proper_cross_point(seg_j) == Some(hop) {
                            matched = true;
                            break 'outer;
                        }
                    }
                }
            }
            if !matched {
                violations.push(format!(
                    "edge '{}' has orphan hop not on a proper crossing",
                    layout.edges[i].id
                ));
            }
        }
    }

    violations
}

/// Runs resource-bound, structural, and ISO 5807 validation together with layout routing
/// and exhaustive geometric invariant auditing, returning a unified `ValidationReport`.
pub fn check_diagram(spec: &DiagramSpec, cfg: LayoutConfig) -> ValidationReport {
    if spec.config.is_none() {
        let mut cfg_issues = Vec::new();
        validate_layout_config(cfg, &mut cfg_issues);
        if !cfg_issues.is_empty() {
            return ValidationReport {
                valid: false,
                issues: cfg_issues,
            };
        }
    }
    let mut report = validate_diagram(spec);
    // Skip expensive layout routing if resource limits failed or lanes are empty.
    if spec.lanes.is_empty()
        || report
            .issues
            .first()
            .is_some_and(|iss| iss.code.starts_with("limit_"))
    {
        return report;
    }
    let effective_cfg = spec.config.unwrap_or(cfg);
    let layout = layout_diagram(spec, effective_cfg);
    for v in audit_layout_invariants(&layout) {
        report.issues.push(ValidationIssue {
            code: "invariant".to_owned(),
            severity: Severity::Error,
            message: v,
        });
        report.valid = false;
    }
    report
}
