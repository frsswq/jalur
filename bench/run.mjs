import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

import dagre from "@dagrejs/dagre";
import ELK from "elkjs/lib/elk.bundled.js";
import { AvoidLib } from "libavoid-js";

import { loadFixtures } from "./fixtures.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

const DEFAULT_CFG = {
  cell_w: 220,
  cell_h: 112,
  node_w: 144,
  node_h: 56,
  lane_pad_x: 40,
  lane_pad_y: 32,
  header_w: 148,
  track_gap: 14,
  margin: 28,
  title_h: 48,
};

function nodeDims(kind) {
  if (kind === "Connector") return { w: 44, h: 44 };
  if (kind === "OffPageConnector") return { w: 48, h: 48 };
  if (kind === "Decision") return { w: DEFAULT_CFG.node_w, h: DEFAULT_CFG.node_h + 8 };
  return { w: DEFAULT_CFG.node_w, h: DEFAULT_CFG.node_h };
}

/**
 * Deterministic swimlane node placement matching `jalur`'s `layout_diagram`
 * so `libavoid-js` (which is a pure connector router) routes on identical boxes.
 */
function placeSwimlaneNodes(spec) {
  const n = spec.nodes.length;
  const laneCount = spec.lanes.length;
  const cols = new Array(n).fill(0);
  const pinned = new Array(n).fill(false);

  for (let i = 0; i < n; i++) {
    if (typeof spec.nodes[i].col === "number") {
      cols[i] = spec.nodes[i].col;
      pinned[i] = true;
    }
  }
  for (let pass = 0; pass < n; pass++) {
    let changed = false;
    for (const e of spec.edges) {
      if (e.from < n && e.to < n && e.from !== e.to && !pinned[e.to]) {
        const nextCol = cols[e.from] + 1;
        if (nextCol > cols[e.to] && nextCol < n) {
          cols[e.to] = nextCol;
          changed = true;
        }
      }
    }
    if (!changed) break;
  }

  const maxCol = cols.reduce((a, b) => Math.max(a, b), 0);
  const colCount = n === 0 ? 1 : maxCol + 1;
  const cellCounts = new Array(laneCount * colCount).fill(0);
  const nodeSlots = new Array(n).fill(0);
  const laneMaxSlots = new Array(laneCount).fill(1);

  for (let i = 0; i < n; i++) {
    const l = Math.min(spec.nodes[i].lane, laneCount - 1);
    const ci = l * colCount + cols[i];
    const slot = cellCounts[ci]++;
    nodeSlots[i] = slot;
    laneMaxSlots[l] = Math.max(laneMaxSlots[l], slot + 1);
  }

  const contentX = DEFAULT_CFG.margin + DEFAULT_CFG.header_w;
  let curY = DEFAULT_CFG.margin + DEFAULT_CFG.title_h;
  const laneY = [];
  for (let l = 0; l < laneCount; l++) {
    laneY.push(curY);
    curY += DEFAULT_CFG.lane_pad_y * 2 + laneMaxSlots[l] * DEFAULT_CFG.cell_h;
  }

  return spec.nodes.map((nd, i) => {
    const l = Math.min(nd.lane, laneCount - 1);
    const { w, h } = nodeDims(nd.kind);
    const cellX = contentX + DEFAULT_CFG.lane_pad_x + cols[i] * DEFAULT_CFG.cell_w;
    const cellY = laneY[l] + DEFAULT_CFG.lane_pad_y + nodeSlots[i] * DEFAULT_CFG.cell_h;
    return {
      index: i,
      id: nd.id,
      lane: l,
      col: cols[i],
      x: cellX + Math.trunc((DEFAULT_CFG.cell_w - w) / 2),
      y: cellY + Math.trunc((DEFAULT_CFG.cell_h - h) / 2),
      w,
      h,
    };
  });
}

function choosePortSides(fromNode, toNode) {
  if (fromNode.lane === toNode.lane) {
    if (toNode.col > fromNode.col) return ["Right", "Left"];
    if (toNode.col < fromNode.col) return ["Bottom", "Bottom"];
    return toNode.y >= fromNode.y ? ["Bottom", "Top"] : ["Top", "Bottom"];
  }
  if (toNode.lane > fromNode.lane) {
    return toNode.col > fromNode.col ? ["Bottom", "Left"] : ["Bottom", "Top"];
  }
  return toNode.col > fromNode.col ? ["Top", "Left"] : ["Top", "Bottom"];
}

// --- Shared geometry & quality auditor ---

const EPS = 0.5;

function segIsHoriz(a, b) {
  return Math.abs(a.y - b.y) <= EPS && Math.abs(a.x - b.x) > EPS;
}
function segIsVert(a, b) {
  return Math.abs(a.x - b.x) <= EPS && Math.abs(a.y - b.y) > EPS;
}

function segPiercesRectStrict(a, b, r) {
  // Shrink interior slightly by 1px to avoid false positives on port boundaries.
  const rx0 = r.x + 1;
  const ry0 = r.y + 1;
  const rx1 = r.x + r.w - 1;
  const ry1 = r.y + r.h - 1;
  if (rx0 >= rx1 || ry0 >= ry1) return false;

  if (segIsHoriz(a, b)) {
    const y = (a.y + b.y) / 2;
    const x0 = Math.min(a.x, b.x);
    const x1 = Math.max(a.x, b.x);
    return y > ry0 && y < ry1 && x0 < rx1 && x1 > rx0;
  }
  if (segIsVert(a, b)) {
    const x = (a.x + b.x) / 2;
    const y0 = Math.min(a.y, b.y);
    const y1 = Math.max(a.y, b.y);
    return x > rx0 && x < rx1 && y0 < ry1 && y1 > ry0;
  }
  // General Liang-Barsky check for non-orthogonal segments (e.g. Dagre).
  let t0 = 0;
  let t1 = 1;
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const checks = [
    [-dx, a.x - rx0],
    [dx, rx1 - a.x],
    [-dy, a.y - ry0],
    [dy, ry1 - a.y],
  ];
  for (const [p, q] of checks) {
    if (Math.abs(p) < 1e-9) {
      if (q <= 0) return false;
    } else {
      const t = q / p;
      if (p < 0) t0 = Math.max(t0, t);
      else t1 = Math.min(t1, t);
      if (t0 >= t1) return false;
    }
  }
  return t1 - t0 > 1e-4;
}

function segProperCross(a1, b1, a2, b2) {
  if (segIsHoriz(a1, b1) && segIsVert(a2, b2)) {
    const hy = (a1.y + b1.y) / 2;
    const hx0 = Math.min(a1.x, b1.x);
    const hx1 = Math.max(a1.x, b1.x);
    const vx = (a2.x + b2.x) / 2;
    const vy0 = Math.min(a2.y, b2.y);
    const vy1 = Math.max(a2.y, b2.y);
    return vx > hx0 + 1 && vx < hx1 - 1 && hy > vy0 + 1 && hy < vy1 - 1;
  }
  if (segIsVert(a1, b1) && segIsHoriz(a2, b2)) {
    return segProperCross(a2, b2, a1, b1);
  }
  return false;
}

function auditRoutes(rects, polylines) {
  let totalSegs = 0;
  let orthoSegs = 0;
  let bends = 0;
  let piercings = 0;
  let crossings = 0;

  const cleanEdges = polylines.map((pts) => {
    const dedup = [];
    for (const p of pts) {
      const prev = dedup[dedup.length - 1];
      if (!prev || Math.hypot(prev.x - p.x, prev.y - p.y) > EPS) {
        dedup.push(p);
      }
    }
    return dedup;
  });

  for (let ei = 0; ei < cleanEdges.length; ei++) {
    const pts = cleanEdges[ei];
    if (pts.length < 2) continue;
    let prevDir = null;
    for (let s = 0; s < pts.length - 1; s++) {
      const a = pts[s];
      const b = pts[s + 1];
      totalSegs++;
      const h = segIsHoriz(a, b);
      const v = segIsVert(a, b);
      if (h || v) orthoSegs++;
      const dir = h ? "H" : v ? "V" : "D";
      if (prevDir !== null && dir !== prevDir) bends++;
      else if (dir === "D" && s > 0) bends++;
      prevDir = dir;

      for (const r of rects) {
        if (segPiercesRectStrict(a, b, r)) {
          piercings++;
        }
      }
    }
  }

  for (let i = 0; i < cleanEdges.length; i++) {
    const pi = cleanEdges[i];
    for (let j = i + 1; j < cleanEdges.length; j++) {
      const pj = cleanEdges[j];
      for (let si = 0; si < pi.length - 1; si++) {
        for (let sj = 0; sj < pj.length - 1; sj++) {
          if (segProperCross(pi[si], pi[si + 1], pj[sj], pj[sj + 1])) {
            crossings++;
          }
        }
      }
    }
  }

  return {
    bends,
    crossings,
    piercings,
    orthoPct: totalSegs === 0 ? 100 : Math.round((orthoSegs / totalSegs) * 100),
  };
}

function stats(samples) {
  const sorted = [...samples].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)];
  const p95 = sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))];
  return { median, p95 };
}

function fileSizes(paths) {
  let raw = 0;
  let gz = 0;
  for (const p of paths) {
    if (!fs.existsSync(p)) return null;
    const buf = fs.readFileSync(p);
    raw += buf.length;
    gz += zlib.gzipSync(buf, { level: 9 }).length;
  }
  return {
    rawKb: (raw / 1024).toFixed(1),
    gzKb: (gz / 1024).toFixed(1),
  };
}

// --- Engine 1: jalur.wasm (if compiled) ---

async function loadJalurWasm() {
  const wasmPath = path.join(repoRoot, "jalur.wasm");
  if (!fs.existsSync(wasmPath)) return null;
  const bytes = fs.readFileSync(wasmPath);
  const mod = await WebAssembly.compile(bytes);
  const imports = WebAssembly.Module.imports(mod);
  const importObj = {};
  for (const imp of imports) {
    if (!importObj[imp.module]) importObj[imp.module] = {};
    if (imp.kind === "function") {
      importObj[imp.module][imp.name] = () => 0;
    }
  }
  const instance = await WebAssembly.instantiate(mod, importObj);
  const e = instance.exports;
  if (typeof e.__wasm_call_ctors === "function") e.__wasm_call_ctors();
  if (!e.memory || typeof e.jalur_alloc !== "function" || typeof e.jalur_free !== "function") {
    throw new Error(
      `jalur.wasm missing memory/jalur_alloc; exports: ${Object.keys(e).join(", ")}`,
    );
  }

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  function callJson(fn, jsonStr) {
    const input = encoder.encode(jsonStr);
    const inPtr = e.jalur_alloc(input.length, 16) >>> 0;
    new Uint8Array(e.memory.buffer, inPtr, input.length).set(input);

    let outCap = Math.max(4096, input.length * 16);
    let outPtr = e.jalur_alloc(outCap, 16) >>> 0;
    let res = fn(inPtr, input.length, outPtr, outCap);
    if (res < -1) {
      e.jalur_free(outPtr, outCap, 16);
      outCap = -res;
      outPtr = e.jalur_alloc(outCap, 16) >>> 0;
      res = fn(inPtr, input.length, outPtr, outCap);
    }
    if (res < 0) {
      e.jalur_free(inPtr, input.length, 16);
      e.jalur_free(outPtr, outCap, 16);
      throw new Error(`jalur wasm returned error ${res}`);
    }
    const outStr = decoder.decode(new Uint8Array(e.memory.buffer, outPtr, res));
    e.jalur_free(inPtr, input.length, 16);
    e.jalur_free(outPtr, outCap, 16);
    return JSON.parse(outStr);
  }

  return {
    abiVersion: e.jalur_abi_version(),
    layout: (jsonStr) => callJson(e.jalur_layout_json, jsonStr),
    check: (jsonStr) => callJson(e.jalur_check_json, jsonStr),
  };
}

// --- Engine 2: jalur native CLI (if compiled) ---

function loadJalurNative() {
  const binPath = path.join(repoRoot, "jalur");
  if (!fs.existsSync(binPath)) return null;
  return {
    binPath,
    layoutFile: (filePath) =>
      JSON.parse(execFileSync(binPath, ["layout", filePath], { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 })),
    checkFile: (filePath) =>
      execFileSync(binPath, ["check", filePath], { encoding: "utf8" }).trim(),
  };
}

// --- Engine 3: ELK (elkjs, layered + orthogonal + swimlanes) ---

const elk = new ELK();

async function runElk(spec) {
  const laneChildren = spec.lanes.map((l, idx) => ({
    id: `lane_${idx}`,
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "RIGHT",
      "elk.padding": "[top=24,left=24,bottom=24,right=24]",
    },
    children: [],
  }));

  for (let i = 0; i < spec.nodes.length; i++) {
    const nd = spec.nodes[i];
    const { w, h } = nodeDims(nd.kind);
    const lIdx = Math.min(nd.lane, laneChildren.length - 1);
    laneChildren[lIdx].children.push({
      id: `n_${i}`,
      width: w,
      height: h,
    });
  }

  const graph = {
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "DOWN",
      "elk.edgeRouting": "ORTHOGONAL",
      "elk.hierarchyHandling": "INCLUDE_CHILDREN",
      "elk.spacing.nodeNode": "28",
      "elk.layered.spacing.nodeNodeBetweenLayers": "48",
      "elk.layered.spacing.edgeEdgeBetweenLayers": "14",
      "elk.layered.spacing.edgeNodeBetweenLayers": "16",
    },
    children: laneChildren,
    edges: spec.edges.map((e, idx) => ({
      id: `e_${idx}`,
      sources: [`n_${e.from}`],
      targets: [`n_${e.to}`],
    })),
  };

  const out = await elk.layout(graph);
  const rects = [];
  const laneOffsets = new Map();
  for (const lane of out.children ?? []) {
    const lx = lane.x ?? 0;
    const ly = lane.y ?? 0;
    laneOffsets.set(lane.id, { x: lx, y: ly });
    for (const c of lane.children ?? []) {
      rects.push({ x: lx + (c.x ?? 0), y: ly + (c.y ?? 0), w: c.width, h: c.height });
    }
  }

  const polylines = [];
  function collectEdges(container, ox, oy) {
    for (const e of container.edges ?? []) {
      const pts = [];
      for (const sec of e.sections ?? []) {
        pts.push({ x: ox + sec.startPoint.x, y: oy + sec.startPoint.y });
        for (const bp of sec.bendPoints ?? []) {
          pts.push({ x: ox + bp.x, y: oy + bp.y });
        }
        pts.push({ x: ox + sec.endPoint.x, y: oy + sec.endPoint.y });
      }
      if (pts.length >= 2) polylines.push(pts);
    }
    for (const ch of container.children ?? []) {
      collectEdges(ch, ox + (ch.x ?? 0), oy + (ch.y ?? 0));
    }
  }
  collectEdges(out, 0, 0);

  return { rects, polylines };
}

// --- Engine 4: libavoid-js (Adaptagrams C++/Wasm orthogonal router) ---

async function loadLibavoid() {
  await AvoidLib.load();
  return AvoidLib.getInstance();
}

function runLibavoid(Avoid, spec, placedNodes) {
  const router = new Avoid.Router(Avoid.RouterFlag.OrthogonalRouting);
  router.setRoutingParameter(Avoid.RoutingParameter.shapeBufferDistance, 14);
  router.setRoutingParameter(Avoid.RoutingParameter.idealNudgingDistance, 10);
  router.setRoutingParameter(Avoid.RoutingParameter.segmentPenalty, 120);
  router.setRoutingParameter(Avoid.RoutingParameter.crossingPenalty, 80);
  router.setRoutingOption(Avoid.RoutingOption.nudgeOrthogonalSegmentsConnectedToShapes, true);
  router.setRoutingOption(Avoid.RoutingOption.nudgeSharedPathsWithCommonEndPoint, true);

  const pinId = { Top: 1, Right: 2, Bottom: 3, Left: 4 };
  const shapes = placedNodes.map((nd) => {
    const s = router.addShape({ x: nd.x, y: nd.y, width: nd.w, height: nd.h });
    s.addPin({ classId: 1, x: 0.5, y: 0, directions: Avoid.ConnDirFlag.ConnDirUp }).setExclusive(false);
    s.addPin({ classId: 2, x: 1, y: 0.5, directions: Avoid.ConnDirFlag.ConnDirRight }).setExclusive(false);
    s.addPin({ classId: 3, x: 0.5, y: 1, directions: Avoid.ConnDirFlag.ConnDirDown }).setExclusive(false);
    s.addPin({ classId: 4, x: 0, y: 0.5, directions: Avoid.ConnDirFlag.ConnDirLeft }).setExclusive(false);
    return s;
  });

  const conns = spec.edges.map((e) => {
    const [fp, tp] = choosePortSides(placedNodes[e.from], placedNodes[e.to]);
    return router.addConnector(
      { shape: shapes[e.from], pin: pinId[fp] },
      { shape: shapes[e.to], pin: pinId[tp] },
    );
  });

  router.processTransaction();
  const polylines = conns.map((c) => c.displayRoute().map((p) => ({ x: p.x, y: p.y })));
  router.delete();

  return { rects: placedNodes, polylines };
}

// --- Engine 5: @dagrejs/dagre (layered JS baseline) ---

function runDagre(spec) {
  const g = new dagre.graphlib.Graph();
  g.setGraph({ rankdir: "LR", nodesep: 40, ranksep: 64 });
  g.setDefaultEdgeLabel(() => ({}));

  for (let i = 0; i < spec.nodes.length; i++) {
    const { w, h } = nodeDims(spec.nodes[i].kind);
    g.setNode(`n_${i}`, { width: w, height: h });
  }
  for (const e of spec.edges) {
    g.setEdge(`n_${e.from}`, `n_${e.to}`);
  }
  dagre.layout(g);

  const rects = spec.nodes.map((_, i) => {
    const n = g.node(`n_${i}`);
    return { x: n.x - n.width / 2, y: n.y - n.height / 2, w: n.width, h: n.height };
  });
  const polylines = g.edges().map((e) => g.edge(e).points.map((p) => ({ x: p.x, y: p.y })));
  return { rects, polylines };
}

// --- Engine 6: Graphviz dot (splines=ortho, optional CLI) ---

function hasDot() {
  try {
    execFileSync("dot", ["-V"], { stdio: "ignore" });
    return true;
  } catch {
    return false;
  }
}

function runDot(spec) {
  const lines = [
    "digraph G {",
    '  rankdir=LR; splines=ortho; nodesep=0.5; ranksep=0.7;',
    '  node [shape=box, fixedsize=true];',
  ];
  for (let l = 0; l < spec.lanes.length; l++) {
    lines.push(`  subgraph cluster_${l} {`);
    for (let i = 0; i < spec.nodes.length; i++) {
      if (spec.nodes[i].lane === l) {
        const { w, h } = nodeDims(spec.nodes[i].kind);
        lines.push(`    n_${i} [width=${(w / 72).toFixed(3)}, height=${(h / 72).toFixed(3)}];`);
      }
    }
    lines.push("  }");
  }
  for (const e of spec.edges) {
    lines.push(`  n_${e.from} -> n_${e.to};`);
  }
  lines.push("}");

  const raw = execFileSync("dot", ["-Tjson0"], {
    input: lines.join("\n"),
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  const data = JSON.parse(raw);

  const rects = [];
  for (const obj of data.objects ?? []) {
    if (!obj.pos || !obj.width || !obj.height) continue;
    const [cx, cy] = obj.pos.split(",").map(Number);
    const w = Number(obj.width) * 72;
    const h = Number(obj.height) * 72;
    rects.push({ x: cx - w / 2, y: cy - h / 2, w, h });
  }

  const polylines = [];
  for (const e of data.edges ?? []) {
    if (!e.pos) continue;
    const tokens = e.pos.trim().split(/\s+/).filter((t) => !t.startsWith("e,") && !t.startsWith("s,"));
    const pts = tokens.map((t) => {
      const [x, y] = t.split(",").map(Number);
      return { x, y };
    });
    // Graphviz ortho encodes piecewise cubic Bezier points; every 3rd control point is a corner vertex.
    const verts = [];
    for (let k = 0; k < pts.length; k += 3) verts.push(pts[k]);
    if (pts.length > 1 && (pts.length - 1) % 3 !== 0) verts.push(pts[pts.length - 1]);
    if (verts.length >= 2) polylines.push(verts);
  }
  return { rects, polylines };
}

async function benchAsync(fn, warmup, iters) {
  let lastResult = null;
  for (let i = 0; i < warmup; i++) lastResult = await fn();
  const times = [];
  for (let i = 0; i < iters; i++) {
    const t0 = performance.now();
    lastResult = await fn();
    times.push(performance.now() - t0);
  }
  return { timing: stats(times), result: lastResult };
}

async function main() {
  const fixtures = loadFixtures();
  const jalurWasm = await loadJalurWasm();
  const jalurNative = loadJalurNative();
  const Avoid = await loadLibavoid();
  const dotAvailable = hasDot();

  const sizes = {
    "jalur (Wasm)": fileSizes([path.join(repoRoot, "jalur.wasm")]),
    "jalur (native CLI)": fileSizes([path.join(repoRoot, "jalur")]),
    "libavoid-js (Wasm+JS)": fileSizes([
      path.join(__dirname, "node_modules/libavoid-js/dist/libavoid.wasm"),
      path.join(__dirname, "node_modules/libavoid-js/dist/index.js"),
    ]),
    "elkjs (bundled JS)": fileSizes([
      path.join(__dirname, "node_modules/elkjs/lib/elk.bundled.js"),
    ]),
    "@dagrejs/dagre (min JS)": fileSizes([
      path.join(__dirname, "node_modules/@dagrejs/dagre/dist/dagre.min.js"),
    ]),
  };

  const runtime = process.versions?.bun
    ? `Bun v${process.versions.bun}`
    : `Node.js ${process.version}`;
  console.log("# jalur Router & Layout Benchmark\n");
  console.log(`- Runtime: ${runtime}`);
  console.log(`- Platform: ${process.platform} ${process.arch}`);
  console.log(`- jalur.wasm: ${jalurWasm ? `loaded (ABI v${jalurWasm.abiVersion})` : "not built (run cargo build -p jalur-cdylib --release --target wasm32-unknown-unknown)"}`);
  console.log(`- jalur native CLI: ${jalurNative ? "loaded" : "not built (run cargo build -p jalur-cli --release)"}`);
  console.log(`- graphviz dot: ${dotAvailable ? "available" : "not installed"}\n`);

  console.log("## Artifact & Bundle Sizes\n");
  console.log("| Engine | Scope | Raw (KB) | Gzip (KB) |");
  console.log("| --- | --- | ---: | ---: |");
  const scopes = {
    "jalur (Wasm)": "Swimlane layout + ortho A* + SVG + ISO 5807 validator",
    "jalur (native CLI)": "Standalone native binary (layout + ortho A* + SVG + ISO 5807)",
    "libavoid-js (Wasm+JS)": "Orthogonal connector routing only (no layout/SVG)",
    "elkjs (bundled JS)": "Layered layout + swimlanes + orthogonal routing",
    "@dagrejs/dagre (min JS)": "Layered layout + polyline splines (no swimlanes/ortho)",
  };
  for (const [label, sz] of Object.entries(sizes)) {
    if (sz) {
      console.log(`| ${label} | ${scopes[label]} | ${sz.rawKb} | ${sz.gzKb} |`);
    } else {
      console.log(`| ${label} | ${scopes[label]} | n/a | n/a |`);
    }
  }
  console.log("");

  const allResults = [];

  // Temp directory for native CLI fixture files if native CLI is present
  const tmpDir = path.join(__dirname, ".tmp-fixtures");
  if (jalurNative) fs.mkdirSync(tmpDir, { recursive: true });

  console.log("## Latency & Routing Quality by Fixture\n");
  console.log(
    "| Fixture (N/E/L) | Engine | Median (ms) | p95 (ms) | Bends | Crossings | Piercings | Ortho % |",
  );
  console.log("| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |");

  for (const fx of fixtures) {
    const spec = fx.spec;
    const label = `${fx.name} (${spec.nodes.length}n/${spec.edges.length}e/${spec.lanes.length}l)`;
    const specJson = JSON.stringify(spec);
    const placedNodes = placeSwimlaneNodes(spec);
    const iters = spec.nodes.length >= 60 ? 7 : 15;
    const warmup = 2;

    const record = (engine, timing, audit) => {
      allResults.push({ fixture: fx.name, engine, ...timing, ...audit });
      console.log(
        `| ${label} | ${engine} | ${timing.median.toFixed(2)} | ${timing.p95.toFixed(2)} | ${audit.bends} | ${audit.crossings} | ${audit.piercings} | ${audit.orthoPct}% |`,
      );
    };

    if (jalurWasm) {
      const checkReport = jalurWasm.check(specJson);
      if (!checkReport.valid) {
        throw new Error(`Fixture ${fx.name} failed strict ISO 5807 check: ${JSON.stringify(checkReport.issues)}`);
      }
      const { timing, result } = await benchAsync(() => jalurWasm.layout(specJson), warmup, iters);
      const rects = result.nodes.map((n) => n.rect);
      const polylines = result.edges.map((e) => e.points);
      record("jalur (Wasm)", timing, auditRoutes(rects, polylines));
    }

    if (jalurNative) {
      const fxFile = path.join(tmpDir, `${fx.name}.json`);
      fs.writeFileSync(fxFile, specJson);
      jalurNative.checkFile(fxFile);
      const { timing, result } = await benchAsync(() => jalurNative.layoutFile(fxFile), 1, 5);
      const rects = result.nodes.map((n) => n.rect);
      const polylines = result.edges.map((e) => e.points);
      record("jalur (native CLI)", timing, auditRoutes(rects, polylines));
    }

    {
      const { timing, result } = await benchAsync(() => runLibavoid(Avoid, spec, placedNodes), warmup, iters);
      record("libavoid-js (route)", timing, auditRoutes(result.rects, result.polylines));
    }

    {
      const { timing, result } = await benchAsync(() => runElk(spec), warmup, iters);
      record("elkjs (layered)", timing, auditRoutes(result.rects, result.polylines));
    }

    {
      const { timing, result } = await benchAsync(() => runDagre(spec), warmup, iters);
      record("dagre (layered)", timing, auditRoutes(result.rects, result.polylines));
    }

    if (dotAvailable) {
      const { timing, result } = await benchAsync(() => runDot(spec), 1, 5);
      record("graphviz dot (ortho)", timing, auditRoutes(result.rects, result.polylines));
    }
  }

  if (jalurNative) fs.rmSync(tmpDir, { recursive: true, force: true });

  fs.writeFileSync(
    path.join(__dirname, "results.json"),
    JSON.stringify({ sizes, results: allResults }, null, 2),
  );
}

main()
  .then(() => {
    // elkjs's bundled worker leaves a handle open in Bun; flush stdout before exiting.
    process.stdout.write("", () => process.exit(0));
  })
  .catch((err) => {
    console.error(err);
    process.exit(1);
  });
