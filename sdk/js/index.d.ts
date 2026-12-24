export type Direction = "Horizontal" | "Vertical";
export type CrossingStyle = "IsoStraight" | "JumpHop";
export type ThemePreset = "Light" | "Dark" | "Print";
export type PortSide = "Top" | "Right" | "Bottom" | "Left";
export type EdgeKind = "Flow" | "Annotation";
export type Severity = "Error" | "Warning";

export type NodeKind =
  | "Start"
  | "End"
  | "Process"
  | "Decision"
  | "Document"
  | "Data"
  | "Subprocess"
  | "ManualOperation"
  | "Database"
  | "Connector"
  | "OffPageConnector"
  | "Annotation";

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface LaneSpec {
  id: string;
  title: string;
}

export interface NodeSpec {
  id: string;
  lane: number;
  kind: NodeKind;
  label: string;
  col?: number | null;
}

export interface EdgeSpec {
  id: string;
  from: number;
  to: number;
  label?: string;
  from_port?: PortSide | null;
  to_port?: PortSide | null;
  manual_bends?: Point[];
}

export interface LayoutConfig {
  cell_w?: number;
  cell_h?: number;
  node_w?: number;
  node_h?: number;
  lane_pad_x?: number;
  lane_pad_y?: number;
  header_w?: number;
  header_h?: number;
  track_gap?: number;
  margin?: number;
  title_h?: number;
}

export interface SvgTheme {
  preset?: ThemePreset;
  font_family?: string;
  background?: string | null;
  stroke?: string | null;
  text?: string | null;
  lane_header_fill?: string | null;
  lane_even_fill?: string | null;
  lane_odd_fill?: string | null;
}

export interface DocumentMetadata {
  document_id?: string;
  revision?: string;
  effective_date?: string;
  owner?: string;
  approver?: string;
  classification?: string;
}

export interface DiagramSpec {
  schema_version?: string;
  title: string;
  direction?: Direction;
  crossing_style?: CrossingStyle;
  config?: LayoutConfig | null;
  theme?: SvgTheme | null;
  metadata?: DocumentMetadata | null;
  lanes: LaneSpec[];
  nodes: NodeSpec[];
  edges: EdgeSpec[];
}

export interface LayoutLane {
  index: number;
  id: string;
  title: string;
  header: Rect;
  content: Rect;
}

export interface LayoutNode {
  index: number;
  id: string;
  lane: number;
  col: number;
  kind: NodeKind;
  label: string;
  rect: Rect;
}

export interface RoutedEdge {
  index: number;
  id: string;
  from: number;
  to: number;
  label: string;
  kind: EdgeKind;
  from_kind: NodeKind;
  from_port: PortSide;
  to_port: PortSide;
  start: Point;
  end: Point;
  points: Point[];
  hops: Point[];
  used_fallback: boolean;
}

export interface LayoutResult {
  schema_version: string;
  title: string;
  crossing_style: CrossingStyle;
  theme: SvgTheme;
  metadata: DocumentMetadata | null;
  width: number;
  height: number;
  lanes: LayoutLane[];
  nodes: LayoutNode[];
  edges: RoutedEdge[];
}

export interface ValidationIssue {
  code: string;
  severity: Severity;
  message: string;
}

export interface ValidationReport {
  valid: boolean;
  issues: ValidationIssue[];
}

export class JalurError extends Error {
  readonly code: string;
  readonly issues: ValidationIssue[];
  constructor(message: string, code?: string, issues?: ValidationIssue[]);
}

export interface JalurInstance {
  readonly abiVersion: number;
  check(specOrJson: DiagramSpec | string): ValidationReport;
  layout(specOrJson: DiagramSpec | string): LayoutResult;
  renderSvg(specOrJson: DiagramSpec | string): string;
}

export type WasmSource = string | URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module;

export function loadJalur(source: WasmSource): Promise<JalurInstance>;
