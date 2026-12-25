# `@jalur/wasm`

Zero-dependency JavaScript and TypeScript SDK for `jalur.wasm`.
It manages WebAssembly linear-memory allocation, buffer sizing, JSON serialization, and structured error diagnostics automatically.

## Usage

```js
import { loadJalur } from "./index.mjs";

const jalur = await loadJalur("../../jalur.wasm");

const spec = {
  title: "Vendor Onboarding SOP",
  theme: { preset: "Light" },
  metadata: {
    document_id: "SOP-FIN-042",
    revision: "2.1",
    owner: "Finance",
  },
  lanes: [{ id: "fin", title: "Finance" }],
  nodes: [
    { id: "s", lane: 0, kind: "Start", label: "Start" },
    { id: "p", lane: 0, kind: "Process", label: "Verify Vendor Tax ID and Compliance" },
    { id: "e", lane: 0, kind: "End", label: "Complete" },
  ],
  edges: [
    { id: "e1", from: 0, to: 1 },
    { id: "e2", from: 1, to: 2 },
  ],
};

const report = jalur.check(spec);
if (!report.valid) {
  console.error(report.issues);
}

const layout = jalur.layout(spec);
const svg = jalur.renderSvg(spec);
```

## Verification

```sh
bun test.mjs
```

Also runs under Node.js (`node test.mjs`) and modern browsers.
