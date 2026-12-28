import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

import { JalurError, loadJalur } from "./index.mjs";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../..");
const wasmPath = process.env.JALUR_WASM_PATH || path.join(repoRoot, "jalur.wasm");

const jalur = await loadJalur(wasmPath);
assert.equal(jalur.abiVersion, 1);

const isoFixture = JSON.parse(
  fs.readFileSync(path.join(repoRoot, "examples/iso5807-full.json"), "utf8"),
);

const report = jalur.check(isoFixture);
assert.equal(report.valid, true);
assert.deepEqual(report.issues, []);

const layout = jalur.layout(isoFixture);
assert.equal(layout.nodes.length, 14);
assert.equal(layout.edges.length, 12);

const svg = jalur.renderSvg({
  ...isoFixture,
  theme: { preset: "Print" },
  metadata: {
    document_id: "SOP-OPS-009",
    revision: "1.4",
    owner: "Operations",
  },
});
assert.ok(svg.startsWith("<svg "));
assert.ok(svg.includes('role="img"'));
assert.ok(svg.includes("SOP-OPS-009"));
assert.ok(svg.includes('stroke="#000000"'));

// Invalid JSON throws JalurError with structured code from check().
assert.throws(
  () => jalur.layout("{not json"),
  (err) => err instanceof JalurError && err.code === "invalid_json",
);

// DoS column bomb throws JalurError with limit_col.
assert.throws(
  () =>
    jalur.renderSvg({
      title: "Too Wide",
      lanes: [{ id: "l0", title: "Ops" }],
      nodes: [
        { id: "s", lane: 0, kind: "Start", label: "Start", col: 0 },
        { id: "e", lane: 0, kind: "End", label: "End", col: 999999 },
      ],
      edges: [{ id: "e0", from: 0, to: 1 }],
    }),
  (err) => err instanceof JalurError && err.code === "limit_col",
);

console.log("ok: @jalur/wasm SDK tests passed");
