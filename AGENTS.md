# AGENTS.md

This repository is a Blood package (`package.blood` plus `.blood` files).
Run `blood guide` for syntax and core laws, `blood guide std` for typed standard library signatures, and `blood guide list` for all topics.
Use `blood map <path> --docs` and `blood show --docs <symbol>` to inspect live definitions and documentation.

## Workflow

Run `blood pkg fetch` on a fresh checkout before the first check or test.
Iterate with `blood test` (auto-syncs disk unless `--frozen`).
Run the full finish gate after edits:

```sh
blood check --all-errors
blood lint *.blood
blood test --engine vm --skip-tag native
```

Run `blood test` without `--engine vm` and build binaries (`exe`, `cdylib`, `wasm32-unknown-unknown`) when Clang 16+ and LLD are installed.

## Writing Blood

- Keep costs visible and omit noise.
  Omit `;`, obvious local type annotations, generic arguments, and numeric suffixes when context fixes them; keep one cue such as `0u8` when ambiguous.
  Keep `mut`, `move`, `.clone()`, and `?` visible so mutation, ownership transfer, copies, and failure propagation stay explicit.
- Write canonical Blood surface forms.
  Use leading-dot variants (`.Some(v)`, `.None`, `.Ok(v)`, `.Err(e)`) when the type is known.
  Use `if x is .Some(v)` for single-case matches, `for x in xs` when an index is not needed, `for i in 1..=n` instead of `1..n + 1`, and comprehensions when building filtered lists.
  Use string interpolation (`"${a}: ${b}"`) instead of repeated `str.push` chains when building short messages.
- Mark visibility explicitly.
  Write `pub` on exported items and exported `pub struct` fields, and `priv` on hidden items and fields.
  Do not leave new helpers bare, because Blood plans to make bare items private by default.
  Do not invent 2-4 letter file-scope prefixes on internal helpers; attach operations to their owning type as methods (`Type.op`) or keep free functions short inside the namespace.
- Let types carry invariants and units.
  Use enums for mutually exclusive states or modes instead of `bool` flags.
  Use `Option<T>` instead of sentinel values (`0`, `""`, `MAX`).
  Use closed failure sets (`fails { Error }`) so `?` and `??` compose; reserve `Result<T, E>` for stored outcomes or unconsumed `move` inputs.
- Follow the Blood Lexicon for naming.
  Use `UpperCamel` for types and variants, `snake_case` for files, functions, and fields, `SCREAMING` for constants, and `kebab-case` for standalone app folders and app package names.
  Spell out `width`, `height`, `Options`, `Config`, `Context`, and `Error` (never `*Err`).
  Use `as_*` for cheap borrowed views, `to_*` for owned conversions, `into_*` for consuming conversions, and `from_*` for constructors or validators (never `try_from_*`).
  Reserve `try_*` for immediate non-blocking or non-allocating attempts.
  Use `m.get_view(k)` to borrow from a `Map`, `m.get_cloned(k)` to clone, or `m.get(k) ?? fallback`; do not use deprecated `Map.lookup`.
  Put `mut out` last for `*_into`/`pack`/`drain` sinks and first for `push_*`/`write_*` appenders.
- Keep effects at the edges and allocations explicit.
  Keep layout, routing, validation, and rendering pure; isolate `std.sys.Fs`, `std.sys.Stdio`, and `std.sys.Env` at the CLI boundary and swap them with `provide { ... }` in tests.
  Guard hot zero-allocation paths with `@budget(max_heap_allocs: 0)` on private test helpers.
  Use `std.SecureMap` instead of `std.Map` when keys come from untrusted external input.
- Write tests as sentences.
  Use descriptive sentence titles (`test "shared endpoint edges merge cleanly without false hops"`), assert one fact per `assert`, and keep fail-first mutation gates (`verify.breaks`) when adding formal invariants.

## Documentation

- Keep API documentation in the code with `///` comments so `blood map --docs` and `blood show --docs` stay authoritative.
  Write `///` comments where the name and types do not already state the contract, invariant, unit, range, ownership, or ordering.
  Document `package.blood` with leading `///` lines stating purpose, capability ceiling, FFI exports, and `unsafe` stance.
  Update `///` comments, CLI usage text, and behavior in the same commit as the code.
  Keep `//` implementation notes inside item bodies so branch write-backs preserve them.
- For hand-tuned kernels whose optimization obscures the algorithm, place three `//` lines above `namespace`: `// Kernel: ...`, `// Reference: path#symbol`, and `// Test: path#exact test title`.
- Keep Markdown concise and free of drift.
  Keep `AGENTS.md` at or under 8 KiB with zero `file:line` references and zero broken paths.
  Do not copy symbol inventories into Markdown; point readers to `blood map` and `blood show`.
  Keep a **Limitations and trade-offs** section in `README.md` that states current bounds, ordering assumptions, and defaults honestly.

## Repository and Package Structure

- Create a child `package.blood` only across a real capability, FFI, or optional-dependency boundary (for example, splitting a `caps: []` pure core library from a `<name>.cabi` FFI package and a `kebab-case` CLI app when the repo grows).
  Keep internal module splits as plain subfolders in the parent namespace without a nested `package.blood`.
  Fold three or more `x_*` files into an `x/` subfolder, avoid catch-all folders (`util/`, `misc/`, `helpers/`, `common/`), and aim for at most ~15 non-test `.blood` files per folder.
- Declare explicit capability ceilings (`caps: [...]`, `caps: []` for pure libraries) in `package.blood` so unintended host effects fail at compile time.
- Put tests in sibling `*_tests.blood` files so builds exclude them automatically.
- Keep CI workflows thin: run `blood pkg fetch`, `blood check --all-errors`, `blood lint *.blood`, VM and native `blood test`, and native/C-ABI/Wasm builds.
- Publish library releases with Git SemVer tags (`vX.Y.Z`) and keep `package.lock` committed.
- While Blood is pre-alpha, avoid shims, `@deprecated` wrappers, and dead flags; remove obsolete paths and update all callers, tests, and docs in one commit.
