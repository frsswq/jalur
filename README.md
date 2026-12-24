# jalur

A formally verified swimlane layout engine, orthogonal connector router, and SVG renderer written in [Blood](https://github.com/anomalyco/blood).

`jalur` (Indonesian for *lane*, *track*, or *route*) pairs with [simpul](https://github.com/frsswq/simpul) to provide a small, fast, portable kernel for cross-functional SOP flowcharts.

> **Status:** Built against Blood `0.0.22` (early pre-alpha).
> Expect compiler and package changes before Blood `1.0`.

## Problem statement

Automatic orthogonal routing in swimlane flowcharts fails in subtle ways.
Fixing one visual rule often breaks another:

- Allowing converging lines to share a trunk into the same destination port can accidentally let unrelated parallel lines overlap.
- Blocking all segment reuse forces ugly zig-zag detours near shared ports.
- Naive crossing detectors draw jump-hops on shared T-junctions or port endpoints.
- Interactive edits (moving a node across lanes or disconnecting an edge) leave orphaned manual bends behind.
- Pure scripting routers slow down sharply on 70-to-100-step SOP diagrams.

`jalur` solves this by encoding the geometric, ISO 5807, and interactive editing rules as executable invariants checked by Blood's `pkg/verify` suite.

## What `jalur` provides

- **Deterministic swimlane layout (`layout.blood`)**: Assigns cycle-safe column ranks, expands lane heights for stacked cells, and guarantees every node stays inside its assigned swimlane with zero node-to-node overlaps.
- **Orthogonal A* router (`route.blood`)**: Routes connectors on a visibility grid with reusable generation-stamped buffers, bend penalties, crossing penalties, obstacle avoidance, parallel-track separation, shared-endpoint trunk merging, manual bend preservation, and semicircular jump-hop detection.
- **ISO 5807 & geometric validator (`validate.blood`)**: Checks structural validity, ISO 5807 conventions (Start/End terminators, Decision branching, paired circle Connectors, reachability), and exhaustive geometric invariants on routed output.
- **Standalone SVG exporter (`svg.blood`)**: Renders swimlane bands, ISO 5807 shapes, arrowheads, edge labels, and crossing jump-hop arcs with zero external dependencies.
- **Interactive editor state machine (`editor_model.blood`)**: Concrete stateful swimlane editor with bounded undo history, formally checked against an abstract specification.
- **Effect-typed CLI (`main.blood`)**: Runs `demo`, `render`, `layout`, and `check` over explicit `std.sys.Fs` and `std.sys.Stdio` services so CLI workflows are tested in memory with `MemFs`.
- **C-ABI and WebAssembly exports (`ffi.blood`)**: Exposes `jalur_abi_version`, `jalur_layout_json`, `jalur_render_svg`, and `jalur_check_json` over flat byte slices for `cdylib`, `staticlib`, and `wasm32-unknown-unknown` builds.

## Formal verification and test suite

`jalur` uses Blood's first-party `verify` package across four verification layers:

| Layer | File | What it verifies |
| --- | --- | --- |
| Unit & regression tests | `route_tests.blood` | Shared-endpoint trunk merging with zero false hops, parallel-track separation, obstacle detours, perpendicular crossing hops, manual bend preservation |
| Property-based tests (`verify.property`) | `route_tests.blood` | Random multi-lane diagrams (including cycles) satisfy all geometric invariants and produce deterministic output |
| Differential oracle (`verify.compare`) | `route_tests.blood` | Binary-heap A* router matches an exhaustive Dijkstra oracle cost on random grids with obstacles and placed segments |
| Finite-state model checking (`Spec.explore`) | `editor_verify_tests.blood` | Exhaustive BFS proof of lane bounds, no self-loops, no dangling edges, no orphan bends, and bounded undo depth |
| Model-to-code refinement (`Spec.refine`) | `editor_verify_tests.blood` | Replays every reachable transition of the formal model on the concrete `DiagramEditor` and checks snapshot restore and illegal-action refusal |
| Temporal liveness (`Spec.liveness_of`) | `editor_verify_tests.blood` | Proves pinned bends always eventually clear (`LeadsTo`) under weak fairness |
| Fail-first mutation gates (`verify.breaks`) | `route_tests.blood`, `editor_verify_tests.blood` | Proves planted bugs (disabled obstacle avoidance, disabled trunk merging, orphan bends on disconnect) are caught |
| Statechart projection (`@derive(verify.Statechart)`) | `editor_verify_tests.blood` | Generates a Mermaid `stateDiagram-v2` from the explored editor state space |
| Allocation contract (`@budget`) | `route_tests.blood` | Enforces `max_heap_allocs: 0` on hot geometry predicates |
| Effect-swapped CLI & FFI tests | `cli_tests.blood` | Tests CLI subcommands on `MemFs` + `Stdio.Capture` and exercises the C-ABI / Wasm buffer sizing protocol |

## Quick start

Install [Blood](https://github.com/anomalyco/blood#get-started) (`0.0.22`+), then run:

```sh
blood pkg fetch
blood check --all-errors
blood lint *.blood
blood test --engine vm --skip-tag native
```

Native builds and native test execution require **Clang 16+** and **LLD** (`wasm-ld` for WebAssembly):

```sh
# Run native tests
blood test

# Build and run the CLI
blood build jalur.main -o ./jalur
./jalur demo sop.svg
./jalur check examples/expense-sop.json
./jalur render examples/expense-sop.json out.svg
./jalur layout examples/expense-sop.json

# Build C-ABI shared library + C header
blood build jalur --emit cdylib --emit-header jalur.h -o libjalur.so

# Build WebAssembly module
blood build jalur --target wasm32-unknown-unknown --emit cdylib -o jalur.wasm
```

## C-ABI / WebAssembly buffer protocol

Every exported processing function takes an input UTF-8 JSON slice and a caller-provided output byte buffer:

- `jalur_abi_version() -> u32`: Returns `1`.
- `jalur_layout_json(input, out) -> i32`: Decodes `DiagramSpec` JSON and writes `LayoutResult` JSON.
- `jalur_render_svg(input, out) -> i32`: Decodes `DiagramSpec` JSON and writes standalone SVG XML.
- `jalur_check_json(input, out) -> i32`: Decodes `DiagramSpec` JSON and writes `ValidationReport` JSON.

Return values:
- `>= 0`: Exact number of bytes written to `out`.
- `< -1`: Output buffer was too small; allocate `-return_value` bytes and retry.
- `-1`: Input was invalid UTF-8 or malformed `DiagramSpec` JSON.

## Limitations and trade-offs

- **Sequential edge routing**: `route_all_edges` routes connectors in input order on a static visibility grid using A* with bend and crossing penalties.
  This guarantees deterministic output and fast execution, but earlier connectors can claim tracks that force later unrelated connectors onto detours.
- **Fallback routing**: If a manual bend point lies inside an obstacle or no collision-free grid leg exists, the router falls back to a simple L-shaped polyline and sets `RoutedEdge.used_fallback = true`.
  Use `check` or `jalur_check_json` to reject layouts with geometric invariant violations.
- **Unseeded hash maps**: Structural validation uses `std.Map` and `std.Set` for deterministic iteration without requiring `std.sys.Random`.
  If you process untrusted input diagrams in a multi-tenant service, bound input sizes at the caller or switch validation maps to `std.SecureMap`.
- **Bounded formal editor model**: Exhaustive model checking and refinement in `editor_verify_tests.blood` prove invariants over bounded instances (`2` lanes, `2` nodes, `1`-step undo), while `DiagramEditor` tracks pinned bends per edge pair rather than explicit canvas coordinates.
- **Single-package layout**: Core layout, C-ABI/Wasm exports (`ffi.blood`), and the CLI (`main.blood`) currently share one `package.blood` with `caps: [.Fs, .Stdio, .Env]`.
  If external Blood consumers need a strict `caps: []` library dependency, split the pure core from `jalur.cabi` and the CLI package.
- **Pre-alpha toolchain**: Built against Blood `0.0.22`; syntax, standard library signatures, and package manifests may change before Blood `1.0`.

## License

MIT - see [LICENSE](LICENSE).
