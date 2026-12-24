import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "..");

/**
 * Generates a deterministic, strict ISO 5807:1985 compliant cross-functional
 * swimlane SOP flowchart with `targetNodes` nodes across `laneCount` lanes.
 */
export function generateSopFixture(name, targetNodes, laneCount) {
  const lanes = [];
  for (let l = 0; l < laneCount; l++) {
    lanes.push({ id: `lane_${l}`, title: `Department ${l + 1}` });
  }

  const stepKinds = [
    "Data",
    "Process",
    "ManualOperation",
    "Subprocess",
    "Document",
    "Database",
  ];

  const nodes = [];
  const edges = [];
  let edgeId = 0;

  // Entry terminator
  nodes.push({ id: "start", lane: 0, kind: "Start", label: "Start", col: 0 });
  let prevMain = 0;
  let col = 1;

  // Build repeating cross-functional stages (process -> decision -> branch/rejoin)
  // reserving 1 slot at the end for the End terminator.
  let stage = 0;
  while (nodes.length + 4 <= targetNodes - 1) {
    const laneA = stage % laneCount;
    const laneB = (stage + 1) % laneCount;
    const laneC = (stage + 2) % laneCount;

    const prepIdx = nodes.length;
    nodes.push({
      id: `s${stage}_prep`,
      lane: laneA,
      kind: stepKinds[stage % stepKinds.length],
      label: `Step ${stage + 1}`,
      col,
    });
    edges.push({ id: `e${edgeId++}`, from: prevMain, to: prepIdx, label: "" });

    const decIdx = nodes.length;
    nodes.push({
      id: `s${stage}_dec`,
      lane: laneB,
      kind: "Decision",
      label: `Gate ${stage + 1}?`,
      col: col + 1,
    });
    edges.push({ id: `e${edgeId++}`, from: prepIdx, to: decIdx, label: "" });

    const reworkIdx = nodes.length;
    nodes.push({
      id: `s${stage}_fix`,
      lane: laneA,
      kind: "Process",
      label: `Rework ${stage + 1}`,
      col: col + 1,
    });

    const okIdx = nodes.length;
    nodes.push({
      id: `s${stage}_ok`,
      lane: laneC,
      kind: stepKinds[(stage + 3) % stepKinds.length],
      label: `Record ${stage + 1}`,
      col: col + 2,
    });

    edges.push({ id: `e${edgeId++}`, from: decIdx, to: okIdx, label: "Yes" });
    edges.push({ id: `e${edgeId++}`, from: decIdx, to: reworkIdx, label: "No" });
    // Rework loops back to the decision (classic ISO 5807 SOP feedback cycle)
    edges.push({
      id: `e${edgeId++}`,
      from: reworkIdx,
      to: decIdx,
      label: "Retry",
    });

    // Add a periodic cross-stage skip edge (converging trunk) every 3 stages
    if (stage > 0 && stage % 3 === 0) {
      edges.push({
        id: `e${edgeId++}`,
        from: prepIdx,
        to: okIdx,
        label: "FastTrack",
      });
    }

    prevMain = okIdx;
    col += 3;
    stage += 1;
  }

  // Fill remaining interior steps linearly before End
  while (nodes.length < targetNodes - 1) {
    const idx = nodes.length;
    const lane = idx % laneCount;
    nodes.push({
      id: `tail_${idx}`,
      lane,
      kind: stepKinds[idx % stepKinds.length],
      label: `Finalize ${idx}`,
      col,
    });
    edges.push({ id: `e${edgeId++}`, from: prevMain, to: idx, label: "" });
    prevMain = idx;
    col += 1;
  }

  // Exit terminator
  const endIdx = nodes.length;
  nodes.push({
    id: "end",
    lane: laneCount - 1,
    kind: "End",
    label: "Complete",
    col,
  });
  edges.push({ id: `e${edgeId++}`, from: prevMain, to: endIdx, label: "" });

  return {
    name,
    spec: {
      title: `Benchmark ${name}`,
      direction: "Horizontal",
      crossing_style: "IsoStraight",
      lanes,
      nodes,
      edges,
    },
  };
}

export function loadFixtures() {
  const expense = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "examples/expense-sop.json"), "utf8"),
  );
  const isoFull = JSON.parse(
    fs.readFileSync(path.join(repoRoot, "examples/iso5807-full.json"), "utf8"),
  );

  return [
    { name: "expense-7", spec: expense },
    { name: "iso5807-14", spec: isoFull },
    generateSopFixture("sop-30", 30, 4),
    generateSopFixture("sop-60", 60, 5),
    generateSopFixture("sop-100", 100, 6),
  ];
}
