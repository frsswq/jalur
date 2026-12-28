import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { fileURLToPath } from "node:url";

import ELK from "elkjs/lib/elk.bundled.js";
import { AvoidLib } from "libavoid-js";

import { loadJalur } from "../sdk/js/index.mjs";
import { parseBpmnToSpec } from "./bpmn-parser.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");
const cacheDir = path.join(__dirname, ".cache");

const EPS = 0.5;

function parseArgs(argv) {
  const opts = {
    corpora: "all", // "core" | "prod" | "all"
    competitors: "core", // "none" | "core" | "all"
    shuffle: false,
    vertical: false,
    gate: false,
    refresh: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--corpora" && argv[i + 1]) opts.corpora = argv[++i];
    else if (a === "--competitors" && argv[i + 1]) opts.competitors = argv[++i];
    else if (a === "--shuffle") opts.shuffle = true;
    else if (a === "--vertical") opts.vertical = true;
    else if (a === "--gate") opts.gate = true;
    else if (a === "--refresh") opts.refresh = true;
    else if (a === "--help" || a === "-h") {
      console.log(`Usage: bun audit-bpmn.mjs [options]

Options:
  --corpora core|prod|all   core = bpmn-auto-layout + omg-miwg (~195 diagrams)
                            prod = core + Camunda 7/8/Consulting, Flowable, Activiti,
                                   Kogito, Prosimos, SpiffWorkflow/Arena, bpmn-js, BFH
                            all  = prod + camunda/bpmn-for-research (default)
  --competitors none|core|all
                            Run libavoid-js + elkjs comparison on subset (default: core)
  --shuffle                 Also test edge-order permutation stability
  --vertical                Also flip every diagram to Vertical swimlanes and audit it
  --gate                    Exit non-zero on runtime errors, invariants, piercings, overlaps, or fallbacks
  --refresh                 Re-clone cached BPMN repositories in bench/.cache/`);
      process.exit(0);
    }
  }
  return opts;
}

function ensureCorpus(name, url, { sparsePath = null, refresh = false } = {}) {
  const dest = path.join(cacheDir, name);
  if (refresh && fs.existsSync(dest)) {
    fs.rmSync(dest, { recursive: true, force: true });
  }
  if (fs.existsSync(dest)) return dest;

  fs.mkdirSync(cacheDir, { recursive: true });
  console.log(`Fetching ${name} (${url}) into bench/.cache/${name}...`);
  if (sparsePath) {
    execFileSync(
      "git",
      ["clone", "--depth", "1", "--filter=blob:none", "--sparse", url, dest],
      { stdio: "inherit" },
    );
    execFileSync("git", ["-C", dest, "sparse-checkout", "set", sparsePath], {
      stdio: "inherit",
    });
  } else {
    execFileSync("git", ["clone", "--depth", "1", url, dest], { stdio: "inherit" });
  }
  return dest;
}

function walkBpmnFiles(dir, out = []) {
  if (!fs.existsSync(dir)) return out;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walkBpmnFiles(full, out);
    } else if (
      entry.isFile() &&
      (entry.name.endsWith(".bpmn") ||
        entry.name.endsWith(".bpmn2") ||
        entry.name.endsWith(".bpmn20.xml"))
    ) {
      out.push(full);
    }
  }
  return out;
}

function segIsHoriz(a, b) {
  return Math.abs(a.y - b.y) <= EPS && Math.abs(a.x - b.x) > EPS;
}
function segIsVert(a, b) {
  return Math.abs(a.x - b.x) <= EPS && Math.abs(a.y - b.y) > EPS;
}

function segPiercesRectStrict(a, b, r) {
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

function segCollinearOverlap(a1, b1, a2, b2) {
  if (segIsHoriz(a1, b1) && segIsHoriz(a2, b2)) {
    if (Math.abs((a1.y + b1.y) / 2 - (a2.y + b2.y) / 2) > EPS) return false;
    const lo = Math.max(Math.min(a1.x, b1.x), Math.min(a2.x, b2.x));
    const hi = Math.min(Math.max(a1.x, b1.x), Math.max(a2.x, b2.x));
    return hi - lo > 1;
  }
  if (segIsVert(a1, b1) && segIsVert(a2, b2)) {
    if (Math.abs((a1.x + b1.x) / 2 - (a2.x + b2.x) / 2) > EPS) return false;
    const lo = Math.max(Math.min(a1.y, b1.y), Math.min(a2.y, b2.y));
    const hi = Math.min(Math.max(a1.y, b1.y), Math.max(a2.y, b2.y));
    return hi - lo > 1;
  }
  return false;
}

function auditRoutes(rects, polylines, edgeMeta = null) {
  let totalSegs = 0;
  let orthoSegs = 0;
  let bends = 0;
  let piercings = 0;
  let crossings = 0;
  let unrelatedOverlaps = 0;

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
        if (segPiercesRectStrict(a, b, r)) piercings++;
      }
    }
  }

  for (let i = 0; i < cleanEdges.length; i++) {
    const pi = cleanEdges[i];
    if (pi.length < 2) continue;
    for (let j = i + 1; j < cleanEdges.length; j++) {
      const pj = cleanEdges[j];
      if (pj.length < 2) continue;
      const shareEndpoint =
        edgeMeta &&
        (edgeMeta[i].from === edgeMeta[j].from ||
          edgeMeta[i].to === edgeMeta[j].to ||
          edgeMeta[i].from === edgeMeta[j].to ||
          edgeMeta[i].to === edgeMeta[j].from);
      let hadOverlap = false;
      for (let si = 0; si < pi.length - 1; si++) {
        for (let sj = 0; sj < pj.length - 1; sj++) {
          if (segProperCross(pi[si], pi[si + 1], pj[sj], pj[sj + 1])) crossings++;
          if (
            !shareEndpoint &&
            !hadOverlap &&
            segCollinearOverlap(pi[si], pi[si + 1], pj[sj], pj[sj + 1])
          ) {
            unrelatedOverlaps++;
            hadOverlap = true;
          }
        }
      }
    }
  }

  return {
    bends,
    crossings,
    piercings,
    unrelatedOverlaps,
    orthoPct: totalSegs === 0 ? 100 : Math.round((orthoSegs / totalSegs) * 100),
  };
}

function deterministicShuffle(arr, seed = 1337) {
  const out = [...arr];
  let s = seed >>> 0;
  for (let i = out.length - 1; i > 0; i--) {
    s = (Math.imul(1664525, s) + 1013904223) >>> 0;
    const j = s % (i + 1);
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

const elk = new ELK();
async function runElk(spec, placedNodes) {
  const laneChildren = spec.lanes.map((_, idx) => ({
    id: `lane_${idx}`,
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": spec.direction === "Vertical" ? "DOWN" : "RIGHT",
      "elk.padding": "[top=24,left=24,bottom=24,right=24]",
    },
    children: [],
  }));
  for (let i = 0; i < spec.nodes.length; i++) {
    const nd = placedNodes[i];
    const lIdx = Math.min(spec.nodes[i].lane, laneChildren.length - 1);
    laneChildren[lIdx].children.push({ id: `n_${i}`, width: nd.rect.w, height: nd.rect.h });
  }
  const graph = {
    id: "root",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": spec.direction === "Vertical" ? "RIGHT" : "DOWN",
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
  const t0 = performance.now();
  const out = await elk.layout(graph);
  const ms = performance.now() - t0;

  const rects = [];
  for (const lane of out.children ?? []) {
    const lx = lane.x ?? 0;
    const ly = lane.y ?? 0;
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
  return { ms, rects, polylines };
}

function runLibavoid(Avoid, layout) {
  const t0 = performance.now();
  const router = new Avoid.Router(Avoid.RouterFlag.OrthogonalRouting);
  router.setRoutingParameter(Avoid.RoutingParameter.shapeBufferDistance, 14);
  router.setRoutingParameter(Avoid.RoutingParameter.idealNudgingDistance, 10);
  router.setRoutingParameter(Avoid.RoutingParameter.segmentPenalty, 120);
  router.setRoutingParameter(Avoid.RoutingParameter.crossingPenalty, 80);
  router.setRoutingOption(Avoid.RoutingOption.nudgeOrthogonalSegmentsConnectedToShapes, true);
  router.setRoutingOption(Avoid.RoutingOption.nudgeSharedPathsWithCommonEndPoint, true);

  const pinId = { Top: 1, Right: 2, Bottom: 3, Left: 4 };
  const shapes = layout.nodes.map((nd) => {
    const s = router.addShape({ x: nd.rect.x, y: nd.rect.y, width: nd.rect.w, height: nd.rect.h });
    s.addPin({ classId: 1, x: 0.5, y: 0, directions: Avoid.ConnDirFlag.ConnDirUp }).setExclusive(false);
    s.addPin({ classId: 2, x: 1, y: 0.5, directions: Avoid.ConnDirFlag.ConnDirRight }).setExclusive(false);
    s.addPin({ classId: 3, x: 0.5, y: 1, directions: Avoid.ConnDirFlag.ConnDirDown }).setExclusive(false);
    s.addPin({ classId: 4, x: 0, y: 0.5, directions: Avoid.ConnDirFlag.ConnDirLeft }).setExclusive(false);
    return s;
  });

  const conns = layout.edges.map((e) =>
    router.addConnector(
      { shape: shapes[e.from], pin: pinId[e.from_port] },
      { shape: shapes[e.to], pin: pinId[e.to_port] },
    ),
  );

  router.processTransaction();
  const polylines = conns.map((c) => c.displayRoute().map((p) => ({ x: p.x, y: p.y })));
  router.delete();
  const ms = performance.now() - t0;
  return { ms, rects: layout.nodes.map((n) => n.rect), polylines };
}

function loadCorpusEntries(opts) {
  const entries = [];

  const balDir = ensureCorpus(
    "bpmn-auto-layout",
    "https://github.com/bpmn-io/bpmn-auto-layout.git",
    { refresh: opts.refresh },
  );
  const balFixDir = path.join(balDir, "test/fixtures");
  for (const fp of walkBpmnFiles(balFixDir).sort()) {
    const rel = path.relative(balFixDir, fp);
    const snap = path.join(balDir, "test/snapshots", rel);
    entries.push({
      corpus: "bpmn-auto-layout",
      isCore: true,
      name: rel.replace(/\.(bpmn|bpmn2|bpmn20\.xml)$/, ""),
      filePath: fp,
      snapshotPath: fs.existsSync(snap) ? snap : null,
    });
  }

  const miwgDir = ensureCorpus(
    "omg-miwg",
    "https://github.com/bpmn-miwg/bpmn-miwg-test-suite.git",
    { sparsePath: "Reference", refresh: opts.refresh },
  );
  const miwgRefDir = path.join(miwgDir, "Reference");
  for (const name of fs.readdirSync(miwgRefDir).sort()) {
    if (!name.endsWith(".bpmn")) continue;
    entries.push({
      corpus: "omg-miwg",
      isCore: true,
      name: path.basename(name, ".bpmn"),
      filePath: path.join(miwgRefDir, name),
      snapshotPath: null,
    });
  }

  if (opts.corpora === "all" || opts.corpora === "prod") {
    const prodRepos = [
      {
        name: "camunda-bpm-examples",
        url: "https://github.com/camunda/camunda-bpm-examples.git",
      },
      {
        name: "camunda-8-examples",
        url: "https://github.com/camunda-community-hub/camunda-8-examples.git",
      },
      {
        name: "camunda-consulting",
        url: "https://github.com/camunda-consulting/code.git",
      },
      {
        name: "camunda-migration",
        url: "https://github.com/camunda-consulting/migration-examples.git",
      },
      {
        name: "flowable-examples",
        url: "https://github.com/flowable/flowable-examples.git",
      },
      {
        name: "activiti-examples",
        url: "https://github.com/Activiti/activiti-examples.git",
      },
      {
        name: "kogito-examples",
        url: "https://github.com/apache/incubator-kie-kogito-examples.git",
      },
      {
        name: "prosimos",
        url: "https://github.com/AutomatedProcessImprovement/Prosimos.git",
      },
      {
        name: "bpmn-js-examples",
        url: "https://github.com/bpmn-io/bpmn-js-examples.git",
      },
      {
        name: "spiff-workflow",
        url: "https://github.com/sartography/SpiffWorkflow.git",
        sparsePath: "tests/SpiffWorkflow/bpmn/data",
      },
      {
        name: "spiff-arena",
        url: "https://github.com/sartography/spiff-arena.git",
        sparsePath: "spiffworkflow-backend/tests/data",
      },
      {
        name: "bfh-corpus",
        url: "https://github.com/BFH-Process-Digitalization/bpmn-exercise-corpus.git",
      },
    ];
    for (const repo of prodRepos) {
      const dir = ensureCorpus(repo.name, repo.url, {
        sparsePath: repo.sparsePath ?? null,
        refresh: opts.refresh,
      });
      const files = walkBpmnFiles(dir).sort();
      for (const fp of files) {
        const rel = path.relative(dir, fp).replace(/\.(bpmn|bpmn2|bpmn20\.xml)$/, "");
        entries.push({
          corpus: repo.name,
          isCore: false,
          name: rel,
          filePath: fp,
          snapshotPath: null,
        });
      }
    }
  }

  if (opts.corpora === "all") {
    const camDir = ensureCorpus(
      "camunda-research",
      "https://github.com/camunda/bpmn-for-research.git",
      { refresh: opts.refresh },
    );
    const camFiles = walkBpmnFiles(camDir).sort();
    for (const fp of camFiles) {
      const rel = path.relative(camDir, fp).replace(/\.bpmn$/, "");
      entries.push({
        corpus: "camunda-research",
        isCore: false,
        name: rel,
        filePath: fp,
        snapshotPath: null,
      });
    }
  }

  return entries;
}

function median(arr) {
  if (arr.length === 0) return 0;
  const s = [...arr].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
}

function p95(arr) {
  if (arr.length === 0) return 0;
  const s = [...arr].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor(s.length * 0.95))];
}

function sum(arr, fn) {
  return arr.reduce((acc, x) => acc + fn(x), 0);
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const wasmPath = path.join(repoRoot, "jalur.wasm");
  if (!fs.existsSync(wasmPath)) {
    throw new Error(
      `Missing ${wasmPath}. Build it first:\n  cargo build -p jalur-cdylib --release --target wasm32-unknown-unknown && cp target/wasm32-unknown-unknown/release/jalur.wasm ./jalur.wasm`,
    );
  }

  const entries = loadCorpusEntries(opts);
  const jalur = await loadJalur(wasmPath);
  let Avoid = null;
  if (opts.competitors !== "none") {
    await AvoidLib.load();
    Avoid = AvoidLib.getInstance();
  }

  // Warm up Wasm JIT
  jalur.layout({
    title: "warmup",
    lanes: [{ id: "l0", title: "L0" }],
    nodes: [
      { id: "a", lane: 0, kind: "Start", label: "S" },
      { id: "b", lane: 0, kind: "End", label: "E" },
    ],
    edges: [{ id: "e0", from: 0, to: 1 }],
  });

  const rows = [];
  const parseErrors = [];
  const tStartAll = performance.now();

  for (const entry of entries) {
    let parsed;
    try {
      const xml = fs.readFileSync(entry.filePath, "utf8");
      const snapXml = entry.snapshotPath ? fs.readFileSync(entry.snapshotPath, "utf8") : null;
      parsed = parseBpmnToSpec(xml, {
        name: entry.name,
        corpus: entry.corpus,
        snapshotXml: snapXml,
      });
    } catch (err) {
      const msg = String(err);
      if (msg.includes("Expected <definitions> root element")) {
        rows.push({
          corpus: entry.corpus,
          isCore: entry.isCore,
          name: entry.name,
          skipped: "not_bpmn_definitions",
        });
      } else {
        parseErrors.push({ corpus: entry.corpus, name: entry.name, error: msg });
      }
      continue;
    }

    const row = {
      corpus: parsed.corpus,
      isCore: entry.isCore,
      name: parsed.name,
      lanes: parsed.laneCount,
      nodes: parsed.nodeCount,
      edges: parsed.edgeCount,
      direction: parsed.direction,
      features: parsed.features,
    };

    if (parsed.nodeCount === 0) {
      row.skipped = "zero_nodes";
      rows.push(row);
      continue;
    }

    const spec = parsed.spec;
    const jsonStr = JSON.stringify(spec);
    try {
      const t0 = performance.now();
      const layout = jalur.layout(jsonStr);
      const ms = performance.now() - t0;
      const check = jalur.check(jsonStr);

      const rects = layout.nodes.map((n) => n.rect);
      const polylines = layout.edges.map((e) => e.points);
      const audit = auditRoutes(rects, polylines, layout.edges);
      const fallbacks = layout.edges.filter((e) => e.used_fallback).length;
      const invariantIssues = check.issues.filter((i) => i.code === "invariant");

      const cellCounts = new Map();
      for (const nd of layout.nodes) {
        const key = `${nd.lane}:${nd.col}`;
        cellCounts.set(key, (cellCounts.get(key) ?? 0) + 1);
      }

      row.jalur = {
        ms: Number(ms.toFixed(3)),
        maxCellStack: Math.max(0, ...cellCounts.values()),
        fallbacks,
        invariantViolations: invariantIssues.length,
        invariantMessages: invariantIssues.slice(0, 5).map((i) => i.message),
        ...audit,
      };

      if (opts.shuffle && spec.edges.length >= 6) {
        const shufSpec = { ...spec, edges: deterministicShuffle(spec.edges, 1337) };
        const shufLayout = jalur.layout(JSON.stringify(shufSpec));
        const shufAudit = auditRoutes(
          shufLayout.nodes.map((n) => n.rect),
          shufLayout.edges.map((e) => e.points),
          shufLayout.edges,
        );
        row.jalurShuffled = {
          fallbacks: shufLayout.edges.filter((e) => e.used_fallback).length,
          ...shufAudit,
        };
      }

      if (opts.vertical) {
        const vSpec = { ...spec, direction: "Vertical" };
        const vJson = JSON.stringify(vSpec);
        const vt0 = performance.now();
        const vLayout = jalur.layout(vJson);
        const vMs = performance.now() - vt0;
        const vCheck = jalur.check(vJson);
        const vInv = vCheck.issues.filter((i) => i.code === "invariant");
        const vAudit = auditRoutes(
          vLayout.nodes.map((n) => n.rect),
          vLayout.edges.map((e) => e.points),
          vLayout.edges,
        );
        row.jalurVertical = {
          ms: Number(vMs.toFixed(3)),
          fallbacks: vLayout.edges.filter((e) => e.used_fallback).length,
          invariantViolations: vInv.length,
          invariantMessages: vInv.slice(0, 5).map((i) => i.message),
          ...vAudit,
        };
      }

      if (parsed.refDi.polylines.length > 0 && parsed.refDi.rects.length > 0) {
        row.reference = auditRoutes(
          parsed.refDi.rects,
          parsed.refDi.polylines.map((p) => p.points),
        );
      }

      const runCompetitors =
        spec.edges.length > 0 &&
        (opts.competitors === "all" || (opts.competitors === "core" && entry.isCore));

      if (runCompetitors && Avoid) {
        try {
          const la = runLibavoid(Avoid, layout);
          row.libavoid = {
            ms: Number(la.ms.toFixed(3)),
            ...auditRoutes(la.rects, la.polylines, layout.edges),
          };
        } catch (err) {
          row.libavoid = { error: String(err) };
        }
        try {
          const el = await runElk(spec, layout.nodes);
          row.elk = {
            ms: Number(el.ms.toFixed(3)),
            ...auditRoutes(el.rects, el.polylines, spec.edges),
          };
        } catch (err) {
          row.elk = { error: String(err) };
        }
      }
    } catch (err) {
      if (err?.code?.startsWith("limit_")) {
        row.skipped = err.code;
      } else {
        row.jalur = { error: String(err) };
      }
    }

    rows.push(row);
  }

  const wallSec = ((performance.now() - tStartAll) / 1000).toFixed(2);
  const evaluated = rows.filter((r) => !r.skipped && r.jalur && !r.jalur.error);
  const errors = rows.filter((r) => r.jalur?.error);
  const skipped = rows.filter((r) => r.skipped);

  const summary = {
    totalFiles: entries.length,
    parseErrors: parseErrors.length,
    evaluated: evaluated.length,
    skipped: skipped.length,
    runtimeErrors: errors.length,
    totalNodes: sum(evaluated, (r) => r.nodes),
    totalEdges: sum(evaluated, (r) => r.edges),
    fallbacks: sum(evaluated, (r) => r.jalur.fallbacks),
    fallbackDiagrams: evaluated.filter((r) => r.jalur.fallbacks > 0).length,
    invariantDiagrams: evaluated.filter((r) => r.jalur.invariantViolations > 0).length,
    piercings: sum(evaluated, (r) => r.jalur.piercings),
    unrelatedOverlaps: sum(evaluated, (r) => r.jalur.unrelatedOverlaps),
    crossings: sum(evaluated, (r) => r.jalur.crossings),
    bends: sum(evaluated, (r) => r.jalur.bends),
    medianMs: Number(median(evaluated.map((r) => r.jalur.ms)).toFixed(3)),
    p95Ms: Number(p95(evaluated.map((r) => r.jalur.ms)).toFixed(3)),
    totalJalurMs: Number(sum(evaluated, (r) => r.jalur.ms).toFixed(1)),
    wallSec: Number(wallSec),
  };

  const vEval = evaluated.filter((r) => r.jalurVertical);
  const verticalSummary =
    vEval.length > 0
      ? {
          evaluated: vEval.length,
          fallbacks: sum(vEval, (r) => r.jalurVertical.fallbacks),
          fallbackDiagrams: vEval.filter((r) => r.jalurVertical.fallbacks > 0).length,
          invariantDiagrams: vEval.filter((r) => r.jalurVertical.invariantViolations > 0).length,
          piercings: sum(vEval, (r) => r.jalurVertical.piercings),
          unrelatedOverlaps: sum(vEval, (r) => r.jalurVertical.unrelatedOverlaps),
          crossings: sum(vEval, (r) => r.jalurVertical.crossings),
          bends: sum(vEval, (r) => r.jalurVertical.bends),
          medianMs: Number(median(vEval.map((r) => r.jalurVertical.ms)).toFixed(3)),
          p95Ms: Number(p95(vEval.map((r) => r.jalurVertical.ms)).toFixed(3)),
        }
      : null;

  fs.writeFileSync(
    path.join(__dirname, "corpus-results.json"),
    JSON.stringify({ summary, verticalSummary, parseErrors, rows }, null, 2),
  );

  console.log(`\n=== JALUR PRODUCTION BPMN CORPUS AUDIT (${summary.evaluated}/${summary.totalFiles} evaluated in ${wallSec}s) ===`);
  console.log(
    `Parse errors: ${summary.parseErrors} | Skipped: ${summary.skipped} | Runtime errors: ${summary.runtimeErrors}`,
  );
  console.log(
    `Total scale:  ${summary.totalNodes.toLocaleString()} nodes, ${summary.totalEdges.toLocaleString()} edges`,
  );
  console.log(
    `jalur Wasm:   median=${summary.medianMs}ms | p95=${summary.p95Ms}ms | total=${summary.totalJalurMs}ms`,
  );
  console.log(
    `Quality gate: fallbacks=${summary.fallbacks} (${summary.fallbackDiagrams} diagrams) | invariants=${summary.invariantDiagrams} | piercings=${summary.piercings} | overlaps=${summary.unrelatedOverlaps}`,
  );
  console.log(`Routing:      crossings=${summary.crossings} | bends=${summary.bends}`);
  if (verticalSummary) {
    console.log(
      `Vertical (${verticalSummary.evaluated}): med=${verticalSummary.medianMs}ms p95=${verticalSummary.p95Ms}ms | fb=${verticalSummary.fallbacks} inv=${verticalSummary.invariantDiagrams} prc=${verticalSummary.piercings} ovl=${verticalSummary.unrelatedOverlaps} | crs=${verticalSummary.crossings} bnd=${verticalSummary.bends}`,
    );
  }

  // Per-corpus breakdown
  const corporaNames = [...new Set(evaluated.map((r) => r.corpus))];
  console.log("\n=== PER-CORPUS BREAKDOWN ===");
  for (const cn of corporaNames) {
    const sub = evaluated.filter((r) => r.corpus === cn);
    const subEdges = sum(sub, (r) => r.edges);
    const subFb = sum(sub, (r) => r.jalur.fallbacks);
    const subInv = sub.filter((r) => r.jalur.invariantViolations > 0).length;
    const subPrc = sum(sub, (r) => r.jalur.piercings);
    const subOvl = sum(sub, (r) => r.jalur.unrelatedOverlaps);
    const subCrs = sum(sub, (r) => r.jalur.crossings);
    const subBnd = sum(sub, (r) => r.jalur.bends);
    const subMed = median(sub.map((r) => r.jalur.ms)).toFixed(2);
    const subP95 = p95(sub.map((r) => r.jalur.ms)).toFixed(2);
    console.log(
      `${cn.padEnd(20)} | n=${String(sub.length).padStart(4)} E=${String(subEdges).padStart(6)} | med=${subMed.padStart(5)}ms p95=${subP95.padStart(5)}ms | fb=${String(subFb).padStart(3)} inv=${String(subInv).padStart(3)} prc=${String(subPrc).padStart(3)} ovl=${String(subOvl).padStart(3)} | crs=${String(subCrs).padStart(5)} bnd=${String(subBnd).padStart(6)}`,
    );
  }

  // Head-to-head where competitors ran
  const comp = evaluated.filter(
    (r) => r.edges > 0 && r.reference && r.libavoid && !r.libavoid.error && r.elk && !r.elk.error,
  );
  if (comp.length > 0) {
    console.log(`\n=== HEAD-TO-HEAD (${comp.length} core diagrams with all 4 engines) ===`);
    for (const [label, get] of [
      ["jalur (Wasm)", (r) => r.jalur],
      ["libavoid (same boxes)", (r) => r.libavoid],
      ["elkjs (layered)", (r) => r.elk],
      ["Reference DI", (r) => r.reference],
    ]) {
      const msVals = comp.map((r) => get(r).ms).filter((v) => typeof v === "number");
      const medMs = msVals.length ? `${median(msVals).toFixed(2)}ms` : "n/a";
      const totMs = msVals.length ? `${sum(msVals, (v) => v).toFixed(1)}ms` : "n/a";
      console.log(
        `${label.padEnd(24)} | med=${medMs.padStart(7)} tot=${totMs.padStart(8)} | prc=${String(sum(comp, (r) => get(r).piercings)).padStart(4)} | crs=${String(sum(comp, (r) => get(r).crossings)).padStart(4)} | bnd=${String(sum(comp, (r) => get(r).bends)).padStart(5)} | ovl=${String(sum(comp, (r) => get(r).unrelatedOverlaps)).padStart(3)}`,
      );
    }
  }

  // Worst 15 diagrams across entire corpus
  const ranked = [...evaluated]
    .sort((a, b) => {
      const sa =
        a.jalur.invariantViolations * 1000 +
        a.jalur.piercings * 500 +
        a.jalur.fallbacks * 200 +
        a.jalur.unrelatedOverlaps * 100 +
        a.jalur.crossings * 5;
      const sb =
        b.jalur.invariantViolations * 1000 +
        b.jalur.piercings * 500 +
        b.jalur.fallbacks * 200 +
        b.jalur.unrelatedOverlaps * 100 +
        b.jalur.crossings * 5;
      return sb - sa;
    })
    .slice(0, 15);

  console.log("\n=== TOP 15 STRESS DIAGRAMS ACROSS FULL CORPUS ===");
  for (const r of ranked) {
    const j = r.jalur;
    console.log(
      `${(`${r.corpus}/${r.name}`).slice(0, 62).padEnd(62)} | L=${r.lanes} N=${String(r.nodes).padStart(3)} E=${String(r.edges).padStart(3)} stk=${j.maxCellStack} | fb=${j.fallbacks} inv=${j.invariantViolations} prc=${j.piercings} ovl=${j.unrelatedOverlaps} crs=${j.crossings} bnd=${j.bends} | ${j.ms}ms`,
    );
  }

  if (opts.gate) {
    const vFailed =
      verticalSummary !== null &&
      (verticalSummary.invariantDiagrams > 0 ||
        verticalSummary.piercings > 0 ||
        verticalSummary.unrelatedOverlaps > 0 ||
        verticalSummary.fallbacks > 0);
    const failed =
      summary.runtimeErrors > 0 ||
      summary.invariantDiagrams > 0 ||
      summary.piercings > 0 ||
      summary.unrelatedOverlaps > 0 ||
      summary.fallbacks > 0 ||
      vFailed;
    if (failed) {
      console.error("\nGATE FAILED: quality violations detected.");
      process.exit(1);
    }
    console.log("\nGATE PASSED: 0 runtime errors, 0 invariants, 0 piercings, 0 overlaps, 0 fallbacks.");
  }

  process.exit(0);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
