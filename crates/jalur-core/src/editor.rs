//! Concrete stateful interactive swimlane diagram editor with bounded undo history
//! and compact abstract view projection for formal verification.

use thiserror::Error;

use crate::types::{CrossingStyle, DiagramSpec, Direction, EdgeSpec, LaneSpec, NodeKind, NodeSpec};

/// Discrete interactive edit action on a swimlane diagram editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EditAction {
    AddNode { lane: u8 },
    MoveNode { node: u8, to_lane: u8 },
    Connect { from: u8, to: u8 },
    Disconnect { from: u8, to: u8 },
    PinBend { from: u8, to: u8 },
    ClearBend { from: u8, to: u8 },
    Undo,
}

/// Compact abstract snapshot of an interactive swimlane diagram state.
/// Used for formal model checking, trace conformance, and undo verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EditorView {
    pub lane_count: u8,
    pub node_count: u8,
    /// Two bits per node (up to 4 lanes, up to 4 nodes) packing each node's lane index.
    pub node_lanes: u32,
    /// Bitmask of directed edges `(from * 4 + to)` for nodes `0..4`.
    pub edge_mask: u16,
    /// Bitmask of edges that currently hold manual pinned bends.
    pub bend_mask: u16,
    /// Number of states currently available on the undo stack (capped by `max_undo`).
    pub undo_depth: u8,
}

/// Returns the lane index stored for `node` in packed `node_lanes` (`0` if `node >= 16`).
pub fn view_node_lane(v: EditorView, node: u8) -> u8 {
    if node >= 16 {
        return 0;
    }
    ((v.node_lanes >> (u32::from(node) * 2)) & 3) as u8
}

/// Updates the lane index for `node` in packed `node_lanes` (no-op if `node >= 16`).
pub fn set_node_lane(lanes: u32, node: u8, lane: u8) -> u32 {
    if node >= 16 {
        return lanes;
    }
    let shift = u32::from(node) * 2;
    (lanes & !(3u32 << shift)) | ((u32::from(lane) & 3) << shift)
}

/// Bit index for directed edge `(from -> to)` in a 4-node compact mask (`0` if out of `0..4`).
pub fn edge_bit(from: u8, to: u8) -> u16 {
    if from >= 4 || to >= 4 {
        return 0;
    }
    1u16 << (u16::from(from) * 4 + u16::from(to))
}

/// Exact concrete snapshot for undo history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSnapshot {
    pub node_lanes: Vec<u8>,
    pub edges: Vec<(u8, u8)>,
    pub pinned_bends: Vec<(u8, u8)>,
}

/// Full saveable state of a `DiagramEditor` including undo history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullEditorSave {
    pub node_lanes: Vec<u8>,
    pub edges: Vec<(u8, u8)>,
    pub pinned_bends: Vec<(u8, u8)>,
    pub history: Vec<EditorSnapshot>,
}

/// Error returned when an edit violates editor preconditions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("editor action refused: precondition not met")]
pub struct EditRefused;

/// Concrete stateful interactive swimlane diagram editor with bounded undo history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagramEditor {
    pub lane_count: u8,
    pub max_nodes: u8,
    pub max_undo: u8,
    pub node_lanes: Vec<u8>,
    pub edges: Vec<(u8, u8)>,
    pub pinned_bends: Vec<(u8, u8)>,
    pub history: Vec<EditorSnapshot>,
}

impl DiagramEditor {
    /// Creates an empty interactive editor with `lane_count` lanes and bounded node/undo caps.
    /// Clamps `lane_count` and `max_nodes` to `<= 4` so `EditorView` bit-packing stays exact.
    pub fn new(lane_count: u8, max_nodes: u8, max_undo: u8) -> Self {
        Self {
            lane_count: lane_count.min(4),
            max_nodes: max_nodes.min(4),
            max_undo,
            node_lanes: Vec::new(),
            edges: Vec::new(),
            pinned_bends: Vec::new(),
            history: Vec::new(),
        }
    }

    fn push_undo(&mut self) {
        if self.max_undo == 0 {
            return;
        }
        let snap = EditorSnapshot {
            node_lanes: self.node_lanes.clone(),
            edges: self.edges.clone(),
            pinned_bends: self.pinned_bends.clone(),
        };
        if self.history.len() >= usize::from(self.max_undo) {
            self.history.remove(0);
        }
        self.history.push(snap);
    }

    /// Applies one edit action to the concrete editor, preserving all structural invariants.
    pub fn apply_edit(&mut self, act: EditAction) -> Result<(), EditRefused> {
        match act {
            EditAction::AddNode { lane } => {
                if lane >= self.lane_count || self.node_lanes.len() >= usize::from(self.max_nodes) {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.node_lanes.push(lane);
            }
            EditAction::MoveNode { node, to_lane } => {
                let idx = usize::from(node);
                if idx >= self.node_lanes.len() || to_lane >= self.lane_count {
                    return Err(EditRefused);
                }
                if self.node_lanes[idx] == to_lane {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.node_lanes[idx] = to_lane;
                self.pinned_bends.retain(|&(a, b)| a != node && b != node);
            }
            EditAction::Connect { from, to } => {
                let n = self.node_lanes.len();
                if usize::from(from) >= n
                    || usize::from(to) >= n
                    || from == to
                    || self.edges.contains(&(from, to))
                {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.edges.push((from, to));
            }
            EditAction::Disconnect { from, to } => {
                if !self.edges.contains(&(from, to)) {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.edges.retain(|&p| p != (from, to));
                self.pinned_bends.retain(|&p| p != (from, to));
            }
            EditAction::PinBend { from, to } => {
                if !self.edges.contains(&(from, to)) || self.pinned_bends.contains(&(from, to)) {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.pinned_bends.push((from, to));
            }
            EditAction::ClearBend { from, to } => {
                if !self.pinned_bends.contains(&(from, to)) {
                    return Err(EditRefused);
                }
                self.push_undo();
                self.pinned_bends.retain(|&p| p != (from, to));
            }
            EditAction::Undo => {
                let prev = self.history.pop().ok_or(EditRefused)?;
                self.node_lanes = prev.node_lanes;
                self.edges = prev.edges;
                self.pinned_bends = prev.pinned_bends;
            }
        }
        debug_assert!(self.check_invariants().is_ok());
        Ok(())
    }

    /// Checks every structural invariant on the concrete editor state.
    pub fn check_invariants(&self) -> Result<(), String> {
        if self.node_lanes.len() > usize::from(self.max_nodes) {
            return Err(format!(
                "node count {} exceeds max_nodes {}",
                self.node_lanes.len(),
                self.max_nodes
            ));
        }
        if self.history.len() > usize::from(self.max_undo) {
            return Err(format!(
                "history depth {} exceeds max_undo {}",
                self.history.len(),
                self.max_undo
            ));
        }
        for (i, &lane) in self.node_lanes.iter().enumerate() {
            if lane >= self.lane_count {
                return Err(format!(
                    "node {i} lane {lane} out of bounds {}",
                    self.lane_count
                ));
            }
        }
        let n = self.node_lanes.len();
        for &(from, to) in &self.edges {
            if from == to {
                return Err(format!("self-loop on node {from}"));
            }
            if usize::from(from) >= n || usize::from(to) >= n {
                return Err(format!("dangling edge ({from} -> {to}) for {n} nodes"));
            }
        }
        for &bend in &self.pinned_bends {
            if !self.edges.contains(&bend) {
                return Err(format!(
                    "orphan bend on missing edge ({} -> {})",
                    bend.0, bend.1
                ));
            }
        }
        Ok(())
    }

    /// Projects the concrete editor state onto the compact `EditorView` abstraction.
    pub fn to_view(&self) -> EditorView {
        let mut packed_lanes = 0u32;
        for (i, &lane) in self.node_lanes.iter().enumerate() {
            packed_lanes = set_node_lane(packed_lanes, i as u8, lane);
        }
        let mut e_mask = 0u16;
        for &(from, to) in &self.edges {
            e_mask |= edge_bit(from, to);
        }
        let mut b_mask = 0u16;
        for &(from, to) in &self.pinned_bends {
            b_mask |= edge_bit(from, to);
        }
        EditorView {
            lane_count: self.lane_count,
            node_count: self.node_lanes.len() as u8,
            node_lanes: packed_lanes,
            edge_mask: e_mask,
            bend_mask: b_mask,
            undo_depth: self.history.len() as u8,
        }
    }

    /// Converts the current concrete editor state into a full `DiagramSpec` for layout/routing.
    pub fn to_diagram(&self) -> DiagramSpec {
        let lanes = (0..u64::from(self.lane_count))
            .map(|l| LaneSpec {
                id: format!("L{l}"),
                title: format!("Lane {l}"),
            })
            .collect();
        let n = self.node_lanes.len();
        let nodes = self
            .node_lanes
            .iter()
            .enumerate()
            .map(|(i, &lane)| {
                let kind = if i == 0 {
                    NodeKind::Start
                } else if i + 1 == n {
                    NodeKind::End
                } else {
                    NodeKind::Process
                };
                NodeSpec {
                    id: format!("N{i}"),
                    lane: u64::from(lane),
                    kind,
                    label: format!("Step {i}"),
                    col: None,
                }
            })
            .collect();
        let edges = self
            .edges
            .iter()
            .enumerate()
            .map(|(i, &(from, to))| EdgeSpec {
                id: format!("E{i}"),
                from: u64::from(from),
                to: u64::from(to),
                label: String::new(),
                from_port: None,
                to_port: None,
                manual_bends: Vec::new(),
            })
            .collect();
        DiagramSpec {
            schema_version: "1.0".to_owned(),
            title: "Interactive Swimlane".to_owned(),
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

    /// Captures a full concrete save of the editor.
    pub fn save_full(&self) -> FullEditorSave {
        FullEditorSave {
            node_lanes: self.node_lanes.clone(),
            edges: self.edges.clone(),
            pinned_bends: self.pinned_bends.clone(),
            history: self.history.clone(),
        }
    }

    /// Restores a previously captured concrete save.
    pub fn restore_full(&mut self, save: FullEditorSave) {
        self.node_lanes = save.node_lanes;
        self.edges = save.edges;
        self.pinned_bends = save.pinned_bends;
        self.history = save.history;
    }
}
