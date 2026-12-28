# Engineering Rules (`jalur`)

This repository is a Rust ISO 5807:1985 swimlane layout engine, orthogonal connector router, SVG renderer, and interactive editor kernel.
Follow these engineering rules for every change in this workspace.

## Architecture and Crate Boundaries

- Keep all domain logic, layout, routing, crossing hops, ISO 5807 validation, SVG rendering, interactive editor state, and safe slice ABI helpers in `crates/jalur-core`.
- Keep `crates/jalur-core` free of CLI, filesystem, environment, and `unsafe` dependencies.
- Keep all CLI argument parsing, file I/O, and stdio wiring in `apps/cli` (`jalur`).
- Keep `apps/cli/src/main.rs` as a thin binary entrypoint that delegates to `apps/cli/src/lib.rs`.
- Keep raw pointer C-ABI and WebAssembly exports isolated in `ffi/jalur-cdylib`, delegating immediately to `jalur_core::abi`.
- Keep every `.rs` source file at or below 800 lines.
- Split large modules by responsibility when a file approaches 650 lines.

## No Tests Policy

- Do not write unit tests, integration tests, `#[test]`, `#[cfg(test)]`, `tests/`, `*_test.rs`, `*_tests.rs`, or `tests.rs` in this repository.
- Write application code only.
- Verify behavior with three methods instead:
  1. Formal model checking and trace conformance with `everystate` over `specs/*.tla`, paired with invariant assertions in `DiagramEditor::check_invariants` and `audit_layout_invariants`.
  2. Static guardrails, formatting, linting, and live verification via `./scripts/guardrails.sh`.
  3. Live core, CLI, and WebAssembly SDK verification (`cargo run -p jalur-core --example verify_core` and `bun sdk/js/test.mjs`).

## Explicit State Machines

- Do not encode interaction or lifecycle state in combinations of loose booleans or sentinel values.
- Model discrete edit operations and states with explicit enums and typed snapshots (`EditAction`, `EditorView`, `DiagramEditor`).
- Reconcile dependent state (such as clearing stale pinned bends on node move or edge disconnect) inside the transition function on every edit.

## Formal Verification with `everystate`

- Maintain bounded TLA+ models in `specs/` for stateful subsystems:
  - `specs/EditorState.tla` for `crates/jalur-core/src/editor.rs` (`AddNode`, `MoveNode`, `Connect`, `Disconnect`, `PinBend`, `ClearBend`, `Undo`).
- Update the matching TLA+ specification whenever you add or change a state transition or invariant.
- Run `./scripts/guardrails.sh` before every commit.

## Rust Safety and Code Quality

- Keep `unsafe_code = "forbid"` in the root `Cargo.toml` and keep `crates/` and `apps/` completely free of `unsafe`.
- Keep `unsafe` in `ffi/jalur-cdylib` restricted strictly to `#[unsafe(no_mangle)]` and raw pointer-to-slice conversion at the C/Wasm boundary.
- Do not use `.unwrap()`, `.expect()`, `panic!`, `unimplemented!`, or `todo!` in `crates/`, `apps/`, or `ffi/`.
- Handle errors with typed error enums (`thiserror`) or explicit `Option` / `Result` branches.
- Keep `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Never copy confidential client data into this repository.
