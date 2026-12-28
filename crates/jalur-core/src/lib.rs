//! `jalur-core`: ISO 5807:1985 compliant swimlane layout engine, orthogonal connector
//! router, accessible SVG 1.1 renderer, interactive editor state machine, and safe slice ABI.

pub mod abi;
pub mod demo;
pub mod editor;
pub mod layout;
pub mod route;
pub mod svg;
pub mod types;
pub mod validate;

/// Crate version shared by CLI and ABI diagnostics.
pub const JALUR_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use abi::{abi_version, check_json_into, layout_json_into, render_svg_into};
pub use demo::{demo_sop_diagram, run_editor_demo_diagram};
pub use editor::{
    DiagramEditor, EditAction, EditRefused, EditorSnapshot, EditorView, FullEditorSave, edge_bit,
    set_node_lane, view_node_lane,
};
pub use layout::{assign_columns, choose_ports, label_wrap_cols, layout_diagram};
pub use route::{
    BEND_COST, CROSS_COST, PlacedSegment, RouteGridIndex, RoutePolicy, RouterScratch,
    build_routing_grid, compute_jump_hops, port_stub, route_all_edges, route_leg_astar,
    simplify_polyline,
};
pub use svg::{escape_xml, render_svg};
pub use types::{
    CrossingStyle, DiagramSpec, Direction, DocumentMetadata, EdgeKind, EdgeSpec, LaneSpec,
    LayoutConfig, LayoutLane, LayoutNode, LayoutResult, NodeKind, NodeSpec, Point, PortSide, Rect,
    ResourceLimits, RoutedEdge, Segment, Severity, SvgTheme, ThemePreset, ValidationIssue,
    ValidationReport, edges_share_endpoint, manhattan, port_point, wrap_label_lines,
};
pub use validate::{
    audit_layout_invariants, check_diagram, validate_diagram, validate_layout_config,
    validate_resource_limits,
};
