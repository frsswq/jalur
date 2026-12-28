//! Core domain types, geometry primitives, and label wrapping for `jalur`.

use serde::{Deserialize, Serialize};

/// Swimlane orientation.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum Direction {
    #[default]
    Horizontal,
    Vertical,
}

/// ISO 5807:1985 flowchart node symbols.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum NodeKind {
    /// Clause 9.4.2 entry terminator (stadium / pill).
    Start,
    /// Clause 9.4.2 exit terminator (stadium / pill).
    End,
    /// Clause 9.2.1 general process step (sharp rectangle).
    #[default]
    Process,
    /// Clause 9.2.6 decision / branch point (diamond).
    Decision,
    /// Clause 9.1.4 document input or output (wavy-bottom rectangle).
    Document,
    /// Clause 9.1.1 general data input or output (parallelogram).
    Data,
    /// Clause 9.2.2 predefined process / subprocess (double-bordered rectangle).
    Subprocess,
    /// Clause 9.2.3 manual operation (inverted trapezoid).
    ManualOperation,
    /// Clause 9.1.7 stored data / database (cylinder).
    Database,
    /// Clause 9.4.1 on-page connector (circle, paired out/in by label).
    Connector,
    /// Off-page continuation connector (pentagon, paired out/in by label).
    OffPageConnector,
    /// Clause 9.3.2 descriptive annotation (open bracket, attached by dashed line).
    Annotation,
}

/// Visual convention for perpendicular non-junction flowline crossings.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum CrossingStyle {
    /// ISO 5807:1985 clause 10.2.2 straight orthogonal crossing without bridge arcs.
    #[default]
    IsoStraight,
    /// Visio / engineering semicircular jump-hop arc over perpendicular crossings.
    JumpHop,
}

/// Semantic role of a routed connector line.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum EdgeKind {
    /// Standard ISO 5807 solid directional flowline with arrowhead.
    #[default]
    Flow,
    /// ISO 5807 clause 9.3.2 dashed annotation link without arrowhead.
    Annotation,
}

/// Built-in visual color palette presets for SVG export.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum ThemePreset {
    #[default]
    Light,
    Dark,
    Print,
}

fn default_schema_version() -> String {
    "1.0".to_owned()
}

fn default_font_family() -> String {
    "Inter, system-ui, sans-serif".to_owned()
}

/// Configurable visual theme for standalone SVG export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SvgTheme {
    pub preset: ThemePreset,
    pub font_family: String,
    pub background: Option<String>,
    pub stroke: Option<String>,
    pub text: Option<String>,
    pub lane_header_fill: Option<String>,
    pub lane_even_fill: Option<String>,
    pub lane_odd_fill: Option<String>,
}

impl Default for SvgTheme {
    fn default() -> Self {
        Self {
            preset: ThemePreset::Light,
            font_family: default_font_family(),
            background: None,
            stroke: None,
            text: None,
            lane_header_fill: None,
            lane_even_fill: None,
            lane_odd_fill: None,
        }
    }
}

/// Optional ISO 9001 / QMS document control header metadata rendered in SVG export.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentMetadata {
    pub document_id: String,
    pub revision: String,
    pub effective_date: String,
    pub owner: String,
    pub approver: String,
    pub classification: String,
}

impl DocumentMetadata {
    /// Returns true when any QMS document-control metadata field is non-empty.
    pub fn has_content(&self) -> bool {
        !self.document_id.trim().is_empty()
            || !self.revision.trim().is_empty()
            || !self.effective_date.trim().is_empty()
            || !self.owner.trim().is_empty()
            || !self.approver.trim().is_empty()
            || !self.classification.trim().is_empty()
    }
}

/// Resource ceilings protecting multi-tenant deployments from pathological inputs and OOM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ResourceLimits {
    pub max_input_bytes: u64,
    pub max_lanes: u64,
    pub max_nodes: u64,
    pub max_edges: u64,
    pub max_col: u64,
    pub max_bends_per_edge: u64,
    pub max_label_bytes: u64,
    pub max_grid_states: u64,
}

impl Default for ResourceLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: 2_097_152,
            max_lanes: 64,
            max_nodes: 2_000,
            max_edges: 10_000,
            max_col: 512,
            max_bends_per_edge: 32,
            max_label_bytes: 1_024,
            max_grid_states: 2_000_000,
        }
    }
}

/// Attachment side on a node bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortSide {
    Top,
    Right,
    Bottom,
    Left,
}

/// Integer 2D coordinate on the layout canvas.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

/// Axis-aligned rectangle with non-negative dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// Line segment between two integer points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub a: Point,
    pub b: Point,
}

/// Input specification for one swimlane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneSpec {
    pub id: String,
    pub title: String,
}

/// Input specification for one flowchart node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub id: String,
    pub lane: u64,
    pub kind: NodeKind,
    pub label: String,
    #[serde(default)]
    pub col: Option<u64>,
}

/// Input specification for one directed connector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeSpec {
    pub id: String,
    pub from: u64,
    pub to: u64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub from_port: Option<PortSide>,
    #[serde(default)]
    pub to_port: Option<PortSide>,
    #[serde(default)]
    pub manual_bends: Vec<Point>,
}

/// Complete input flowchart specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramSpec {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub title: String,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub crossing_style: CrossingStyle,
    #[serde(default)]
    pub config: Option<LayoutConfig>,
    #[serde(default)]
    pub theme: Option<SvgTheme>,
    #[serde(default)]
    pub metadata: Option<DocumentMetadata>,
    pub lanes: Vec<LaneSpec>,
    pub nodes: Vec<NodeSpec>,
    pub edges: Vec<EdgeSpec>,
}

/// Deterministic layout and routing grid parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    pub cell_w: i64,
    pub cell_h: i64,
    pub node_w: i64,
    pub node_h: i64,
    pub lane_pad_x: i64,
    pub lane_pad_y: i64,
    pub header_w: i64,
    pub header_h: i64,
    pub track_gap: i64,
    pub margin: i64,
    pub title_h: i64,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            cell_w: 220,
            cell_h: 112,
            node_w: 144,
            node_h: 56,
            lane_pad_x: 40,
            lane_pad_y: 32,
            header_w: 148,
            header_h: 44,
            track_gap: 14,
            margin: 28,
            title_h: 48,
        }
    }
}

/// Laid-out swimlane band with header and content rectangles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutLane {
    pub index: u64,
    pub id: String,
    pub title: String,
    pub header: Rect,
    pub content: Rect,
}

/// Laid-out flowchart node with bounding rectangle and rank metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutNode {
    pub index: u64,
    pub id: String,
    pub lane: u64,
    pub col: u64,
    pub kind: NodeKind,
    pub label: String,
    pub rect: Rect,
}

/// Routed orthogonal connector with polyline vertices and interior crossing hops.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutedEdge {
    pub index: u64,
    pub id: String,
    pub from: u64,
    pub to: u64,
    pub label: String,
    #[serde(default)]
    pub kind: EdgeKind,
    #[serde(default)]
    pub from_kind: NodeKind,
    pub from_port: PortSide,
    pub to_port: PortSide,
    pub start: Point,
    pub end: Point,
    pub points: Vec<Point>,
    pub hops: Vec<Point>,
    #[serde(default)]
    pub used_fallback: bool,
}

/// Complete deterministic layout and routing output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutResult {
    #[serde(default = "default_schema_version")]
    pub schema_version: String,
    pub title: String,
    #[serde(default)]
    pub crossing_style: CrossingStyle,
    #[serde(default)]
    pub theme: SvgTheme,
    #[serde(default)]
    pub metadata: Option<DocumentMetadata>,
    pub width: i64,
    pub height: i64,
    pub lanes: Vec<LayoutLane>,
    pub nodes: Vec<LayoutNode>,
    pub edges: Vec<RoutedEdge>,
}

/// Severity of an ISO 5807 or structural validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Severity {
    Error,
    Warning,
}

/// One structural or ISO 5807 validation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub code: String,
    pub severity: Severity,
    pub message: String,
}

/// Full validation summary for a diagram specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub issues: Vec<ValidationIssue>,
}

/// Manhattan distance between two points.
pub fn manhattan(a: Point, b: Point) -> i64 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

impl Rect {
    /// True when `inner` lies completely inside `self` (boundaries inclusive).
    pub fn contains_rect(self, inner: Self) -> bool {
        inner.x >= self.x
            && inner.y >= self.y
            && inner.x + inner.w <= self.x + self.w
            && inner.y + inner.h <= self.y + self.h
    }

    /// True when two rectangles have a non-empty interior intersection.
    pub fn overlaps_rect(self, other: Self) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }

    /// True when point `p` lies strictly inside `self`.
    pub fn contains_point_strict(self, p: Point) -> bool {
        p.x > self.x && p.x < self.x + self.w && p.y > self.y && p.y < self.y + self.h
    }

    /// Center point of a rectangle.
    pub fn center(self) -> Point {
        Point {
            x: self.x + self.w / 2,
            y: self.y + self.h / 2,
        }
    }
}

impl Segment {
    /// True when `self` is horizontal (`a.y == b.y`) and non-degenerate.
    pub fn is_horizontal(self) -> bool {
        self.a.y == self.b.y && self.a.x != self.b.x
    }

    /// True when `self` is vertical (`a.x == b.x`) and non-degenerate.
    pub fn is_vertical(self) -> bool {
        self.a.x == self.b.x && self.a.y != self.b.y
    }

    /// True when `self` is strictly horizontal or vertical with positive length.
    pub fn is_orthogonal(self) -> bool {
        self.is_horizontal() || self.is_vertical()
    }

    /// Length of an orthogonal segment.
    pub fn length(self) -> i64 {
        manhattan(self.a, self.b)
    }

    /// True when orthogonal segment `self` passes through the strict interior of rectangle `r`.
    /// Touching a boundary port without entering the interior returns `false`.
    pub fn pierces_rect_interior(self, r: Rect) -> bool {
        if self.is_horizontal() {
            let y = self.a.y;
            let x0 = self.a.x.min(self.b.x);
            let x1 = self.a.x.max(self.b.x);
            y > r.y && y < r.y + r.h && x0 < r.x + r.w && x1 > r.x
        } else if self.is_vertical() {
            let x = self.a.x;
            let y0 = self.a.y.min(self.b.y);
            let y1 = self.a.y.max(self.b.y);
            x > r.x && x < r.x + r.w && y0 < r.y + r.h && y1 > r.y
        } else {
            false
        }
    }

    /// True when two orthogonal segments lie on the same line and overlap with positive length.
    pub fn collinear_overlap_strict(self, other: Self) -> bool {
        if self.is_horizontal() && other.is_horizontal() && self.a.y == other.a.y {
            let a0 = self.a.x.min(self.b.x);
            let a1 = self.a.x.max(self.b.x);
            let b0 = other.a.x.min(other.b.x);
            let b1 = other.a.x.max(other.b.x);
            a0.max(b0) < a1.min(b1)
        } else if self.is_vertical() && other.is_vertical() && self.a.x == other.a.x {
            let a0 = self.a.y.min(self.b.y);
            let a1 = self.a.y.max(self.b.y);
            let b0 = other.a.y.min(other.b.y);
            let b1 = other.a.y.max(other.b.y);
            a0.max(b0) < a1.min(b1)
        } else {
            false
        }
    }

    /// Returns the crossing point when one horizontal and one vertical segment cross strictly
    /// in both interiors. Shared endpoints and T-junctions return `None`.
    pub fn proper_cross_point(self, other: Self) -> Option<Point> {
        if self.is_horizontal() && other.is_vertical() {
            let hx0 = self.a.x.min(self.b.x);
            let hx1 = self.a.x.max(self.b.x);
            let hy = self.a.y;
            let vx = other.a.x;
            let vy0 = other.a.y.min(other.b.y);
            let vy1 = other.a.y.max(other.b.y);
            if vx > hx0 && vx < hx1 && hy > vy0 && hy < vy1 {
                Some(Point { x: vx, y: hy })
            } else {
                None
            }
        } else if self.is_vertical() && other.is_horizontal() {
            other.proper_cross_point(self)
        } else {
            None
        }
    }
}

/// Two edges share an endpoint when any of their source/target port points coincide
/// (merging into a target port, splitting from a source port, or chaining through a port).
pub fn edges_share_endpoint(start_a: Point, end_a: Point, start_b: Point, end_b: Point) -> bool {
    start_a == start_b || end_a == end_b || start_a == end_b || end_a == start_b
}

/// Wraps `label` on word boundaries so each line has at most `max_chars` bytes,
/// safely honoring UTF-8 character boundaries when breaking long tokens.
pub fn wrap_label_lines(label: &str, max_chars: usize) -> Vec<String> {
    let limit = max_chars.max(4);
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for raw_line in trimmed.lines() {
        let mut cur = String::new();
        for raw_word in raw_line.split(' ') {
            let word = raw_word.trim();
            if word.is_empty() {
                continue;
            }
            if word.len() > limit {
                if !cur.is_empty() {
                    out.push(cur);
                    cur = String::new();
                }
                let mut start = 0usize;
                while start < word.len() {
                    let target = (start + limit).min(word.len());
                    let end = word.floor_char_boundary(target);
                    let safe_end = if end <= start {
                        let mut next_c = start + 1;
                        while next_c < word.len() && !word.is_char_boundary(next_c) {
                            next_c += 1;
                        }
                        next_c
                    } else {
                        end
                    };
                    out.push(word[start..safe_end].to_owned());
                    start = safe_end;
                }
            } else if cur.is_empty() {
                cur.push_str(word);
            } else if cur.len() + 1 + word.len() <= limit {
                cur.push(' ');
                cur.push_str(word);
            } else {
                out.push(cur);
                cur = String::new();
                word.clone_into(&mut cur);
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

/// Port anchor point on a node rectangle.
pub fn port_point(r: Rect, side: PortSide) -> Point {
    match side {
        PortSide::Top => Point {
            x: r.x + r.w / 2,
            y: r.y,
        },
        PortSide::Right => Point {
            x: r.x + r.w,
            y: r.y + r.h / 2,
        },
        PortSide::Bottom => Point {
            x: r.x + r.w / 2,
            y: r.y + r.h,
        },
        PortSide::Left => Point {
            x: r.x,
            y: r.y + r.h / 2,
        },
    }
}
