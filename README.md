<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg">
    <img src="assets/wordmark-light.svg" alt="jalur" width="320">
  </picture>
</h1>

An **ISO 5807:1985 compliant**, formally verified swimlane layout engine, orthogonal connector router, and SVG renderer written in Rust.

`jalur` (Indonesian for *lane*, *track*, or *route*) provides a small, fast, portable kernel for cross-functional SOP flowcharts.

## ISO 5807:1985 compliance

`jalur` implements ISO 5807:1985 documentation symbols, strict conformance validation, and orthogonal flowline rendering as executable invariants.
Every ISO 5807 rule violation fails validation (`ValidationReport.valid == false`) in both `jalur check` and `jalur_check_json`.

| ISO 5807:1985 Clause | Requirement | How `jalur` enforces it |
| --- | --- | --- |
| §9.1.1 Data | Parallelogram for general I/O | `NodeKind::Data` renders a slanted parallelogram |
| §9.1.4 Document | Wavy-bottom rectangle for documents | `NodeKind::Document` renders a wavy-bottom path |
| §9.1.7 Stored Data | Cylinder for database / direct-access storage | `NodeKind::Database` renders a cylinder |
| §9.2.1 Process | Sharp 90-degree rectangle | `NodeKind::Process` renders a sharp-cornered `<rect>` (no rounded corners) |
| §9.2.2 Predefined Process | Double vertical side-bar rectangle | `NodeKind::Subprocess` renders a sharp `<rect>` with inner vertical bars |
| §9.2.3 Manual Operation | Inverted trapezoid | `NodeKind::ManualOperation` renders an inverted trapezoid |
| §9.2.6 Decision | Diamond with `>= 2` branches | `NodeKind::Decision` renders a diamond; validator enforces `out >= 2` |
| §9.3.2 Annotation | Open bracket linked by dashed line without arrowhead | `NodeKind::Annotation` renders an open bracket; attached edges render `stroke-dasharray="5,4"` with no arrowhead and stay outside flow-degree checks |
| §9.4.1 Connector | Circle (and off-page pentagon) in matching out/in pairs | `NodeKind::Connector` / `OffPageConnector` require non-empty labels, exclusive out (`in >= 1, out == 0`) or in (`in == 0, out >= 1`) roles, matching pairs, and bridge reachability across matching labels |
| §9.4.2 Terminator | Stadium / pill for Start and End | `NodeKind::Start` enforces `in == 0, out >= 1`; `NodeKind::End` enforces `in >= 1, out == 0` |
| §10.2 Flowlines & Crossings | Orthogonal flowlines, forward/reverse reachability, no self-loops, straight non-junction crossings | Strict orthogonal A* routing; BFS reachability from `Start` and reverse reachability to `End` (bridging paired connectors); default `CrossingStyle::IsoStraight` draws straight crossings without bridge arcs |
| §10.3.2 Branch Labels | Every branch leaving a Decision must be labeled | Validator enforces non-empty labels on every Decision exit (`iso5807_decision_unlabeled_branch`); SVG anchors labels near the exiting branch |

Cross-functional swimlane bands (`Direction::Horizontal` and `Direction::Vertical`) and optional Visio-style semicircular jump-hops (`CrossingStyle::JumpHop`) layer cleanly as extensions without breaking ISO 5807 symbol or flow semantics.
See [examples/iso5807-full.json](examples/iso5807-full.json) for a complete 12-symbol diagram passing strict `jalur check`.

## Workspace architecture

- **Pure core library (`crates/jalur-core`)**: Deterministic swimlane layout (`layout/`), indexed orthogonal A* router (`route/`), strict ISO 5807 & multi-tenant validator (`validate.rs`), themed SVG 1.1 exporter (`svg.rs`), interactive editor state machine (`editor.rs`), and safe slice ABI (`abi.rs`) with `unsafe_code = "forbid"`.
- **Pipeline-ready CLI (`apps/cli`)**: Runs `demo`, `edit-demo`, `render`, `layout`, and `check` with stdin (`-`), `--json`, `--theme light|dark|print`, and `--version`.
- **C-ABI & WebAssembly cdylib (`ffi/jalur-cdylib`)**: Thin boundary wrapper exporting `jalur_abi_version`, `jalur_alloc`, `jalur_free`, `jalur_layout_json`, `jalur_render_svg`, and `jalur_check_json` alongside `jalur.h`, Draft 2020-12 JSON Schemas (`schema/`), and the zero-dependency `@jalur/wasm` JS/TS SDK (`sdk/js/`).

## Formal verification and guardrails

`jalur` verifies behavior through formal model checking, trace conformance, static guardrails, and live verification binaries:

| Layer | Location | What it verifies |
| --- | --- | --- |
| Formal model checking (`everystate`) | `specs/EditorState.tla` | Exhaustive proof of lane bounds, no self-loops, no dangling edges, no duplicate edges, no orphan bends, bounded undo depth, and snapshot validity |
| Trace conformance (`everystate conform`) | `crates/jalur-core/examples/verify_core/conformance.rs` | Replays live `DiagramEditor` transitions against `specs/EditorState.tla` to prevent model-to-code drift |
| Live core verification (`verify_core`) | `crates/jalur-core/examples/verify_core/` | ISO 5807 validation, routing regressions, 12 deterministic property suites, 64-grid differential A* vs. Dijkstra oracle, fail-first mutation gates, and 150-node 8-lane stress checks |
| Live CLI & Wasm checks | `apps/cli/examples/verify_cli.rs`, `sdk/js/test.mjs` | Command dispatch, stdin streaming, themes, and WebAssembly linear-memory buffer sizing |
| Static guardrails | `scripts/guardrails.sh` | Enforces `unsafe_code = "forbid"`, zero `.unwrap()`/`.expect()`/`panic!`, file size limit (`<= 800` lines), layer boundaries, `cargo fmt --check`, and `cargo clippy -D warnings` |

## Quick start

Install Rust (`stable` with `rustfmt`, `clippy`, and `wasm32-unknown-unknown`), then run:

```sh
./scripts/guardrails.sh
```

Build and run the CLI, shared library, and WebAssembly module:

```sh
# Build and run the CLI
cargo build --release -p jalur-cli
./target/release/jalur --version
./target/release/jalur demo sop.svg
./target/release/jalur check examples/expense-sop.json
./target/release/jalur check --json examples/iso5807-full.json
./target/release/jalur render examples/iso5807-full.json out.svg --theme print
cat examples/expense-sop.json | ./target/release/jalur layout -

# Build C-ABI shared library
cargo build --release -p jalur-cdylib

# Build WebAssembly module and verify the JS/TS SDK
cargo build --release -p jalur-cdylib --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/jalur.wasm ./jalur.wasm
bun sdk/js/test.mjs
```

## C-ABI, WebAssembly, Schemas & JS/TS SDK

Every exported processing function takes an input UTF-8 JSON slice and a caller-provided output byte buffer:

- `jalur_abi_version() -> u32`: Returns `1`.
- `jalur_alloc(size, align) -> *mut u8` / `jalur_free(ptr, size, align)`: Linear-memory allocator for Wasm/C hosts.
- `jalur_layout_json(input_ptr, input_len, out_ptr, out_len) -> i32`: Decodes `DiagramSpec` JSON (bounded by `ResourceLimits`), honors `spec.config`, and writes `LayoutResult` JSON.
- `jalur_render_svg(input_ptr, input_len, out_ptr, out_len) -> i32`: Decodes `DiagramSpec` JSON and writes accessible standalone SVG XML (honoring `spec.config`, `spec.theme`, and `spec.metadata`).
- `jalur_check_json(input_ptr, input_len, out_ptr, out_len) -> i32`: Always writes a structured `ValidationReport` JSON, including for malformed UTF-8, invalid JSON, resource-limit violations, ISO 5807 violations, and geometric invariant errors.

Return values:
- `>= 0`: Exact number of bytes written to `out`.
- `<= -2`: Output buffer was too small; allocate `-return_value` bytes and retry.
- `-1`: Input was invalid pointer/UTF-8, malformed `DiagramSpec` JSON, overlapping buffers, or exceeded `ResourceLimits` (call `jalur_check_json` for structured diagnostics).

JSON Schemas live in [schema/](schema/) (`diagram-spec.schema.json`, `layout-result.schema.json`, `validation-report.schema.json`), and a zero-dependency TypeScript/JavaScript Wasm wrapper lives in [sdk/js/](sdk/js/).
See [SECURITY.md](SECURITY.md) for resource bounds, capability isolation, and vulnerability reporting.

## Limitations and trade-offs

- **Sequential edge routing**: `route_all_edges` sorts connectors deterministically by Manhattan distance (short constrained edges first) on a static visibility grid using A* with bend and perpendicular-crossing penalties, plus a stubless retry and targeted fallback and crossing-aware rip-up-and-reroute passes.
  This guarantees deterministic output and fast execution, but earlier connectors can still claim tracks that force later unrelated connectors onto detours and parallel tracks are not globally nudged.
- **Fallback routing**: If a manual bend point lies inside an obstacle, the grid exceeds `ResourceLimits::max_grid_states`, or no collision-free grid leg exists, the router falls back to a simple L-shaped polyline and sets `RoutedEdge::used_fallback = true`.
  Use `check` or `jalur_check_json` to reject layouts with geometric invariant violations.
- **Bounded formal editor model**: Exhaustive model checking in `specs/EditorState.tla` proves invariants over bounded instances (`2` lanes, `2` nodes, `1`-step undo), while `DiagramEditor` tracks pinned bends per edge pair rather than explicit canvas coordinates.

## License

MIT - see [LICENSE](LICENSE).
