//! Built-in demo diagrams for CLI execution and live verification.

use crate::editor::{
    DiagramEditor, EditAction, EditRefused, edge_bit, set_node_lane, view_node_lane,
};
use crate::types::{CrossingStyle, DiagramSpec, Direction, EdgeSpec, LaneSpec, NodeKind, NodeSpec};

/// Built-in 3-lane SOP flowchart demonstrating swimlanes, decision branching,
/// shared-endpoint trunk merging, feedback loop, and cross-lane routing.
pub fn demo_sop_diagram() -> DiagramSpec {
    DiagramSpec {
        schema_version: "1.0".to_owned(),
        title: "Expense Approval SOP".to_owned(),
        direction: Direction::Horizontal,
        crossing_style: CrossingStyle::IsoStraight,
        config: None,
        theme: None,
        metadata: None,
        lanes: vec![
            LaneSpec {
                id: "requester".to_owned(),
                title: "Requester".to_owned(),
            },
            LaneSpec {
                id: "manager".to_owned(),
                title: "Manager".to_owned(),
            },
            LaneSpec {
                id: "finance".to_owned(),
                title: "Finance".to_owned(),
            },
        ],
        nodes: vec![
            NodeSpec {
                id: "start".to_owned(),
                lane: 0,
                kind: NodeKind::Start,
                label: "Start".to_owned(),
                col: Some(0),
            },
            NodeSpec {
                id: "submit".to_owned(),
                lane: 0,
                kind: NodeKind::Process,
                label: "Submit Claim".to_owned(),
                col: Some(1),
            },
            NodeSpec {
                id: "revise".to_owned(),
                lane: 0,
                kind: NodeKind::Process,
                label: "Revise Claim".to_owned(),
                col: Some(2),
            },
            NodeSpec {
                id: "review".to_owned(),
                lane: 1,
                kind: NodeKind::Decision,
                label: "Approved?".to_owned(),
                col: Some(2),
            },
            NodeSpec {
                id: "receipt".to_owned(),
                lane: 2,
                kind: NodeKind::Document,
                label: "Verify Receipt".to_owned(),
                col: Some(3),
            },
            NodeSpec {
                id: "payout".to_owned(),
                lane: 2,
                kind: NodeKind::Process,
                label: "Disburse Funds".to_owned(),
                col: Some(4),
            },
            NodeSpec {
                id: "end".to_owned(),
                lane: 2,
                kind: NodeKind::End,
                label: "Complete".to_owned(),
                col: Some(5),
            },
        ],
        edges: vec![
            EdgeSpec {
                id: "e1".to_owned(),
                from: 0,
                to: 1,
                label: String::new(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e2".to_owned(),
                from: 1,
                to: 3,
                label: "Submit".to_owned(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e3".to_owned(),
                from: 3,
                to: 2,
                label: "No".to_owned(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e4".to_owned(),
                from: 2,
                to: 3,
                label: "Resubmit".to_owned(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e5".to_owned(),
                from: 3,
                to: 4,
                label: "Yes".to_owned(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e6".to_owned(),
                from: 4,
                to: 5,
                label: String::new(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
            EdgeSpec {
                id: "e7".to_owned(),
                from: 5,
                to: 6,
                label: String::new(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            },
        ],
    }
}

/// Builds a diagram via the verified `DiagramEditor` state machine (including snapshot and undo)
/// and returns the resulting `DiagramSpec`.
pub fn run_editor_demo_diagram() -> Result<DiagramSpec, EditRefused> {
    let mut ed = DiagramEditor::new(2, 4, 4);
    ed.apply_edit(EditAction::AddNode { lane: 0 })?;
    ed.apply_edit(EditAction::AddNode { lane: 1 })?;
    ed.apply_edit(EditAction::Connect { from: 0, to: 1 })?;
    let saved = ed.save_full();
    ed.apply_edit(EditAction::MoveNode {
        node: 1,
        to_lane: 0,
    })?;
    ed.restore_full(saved);
    let v = ed.to_view();
    let _packed = set_node_lane(v.node_lanes, 0, view_node_lane(v, 0));
    let _bit = edge_bit(0, 1);
    Ok(ed.to_diagram())
}
