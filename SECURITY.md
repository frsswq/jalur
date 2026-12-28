# Security Policy

## Security Architecture

`jalur-core` and `jalur-cli` are written in Rust with `unsafe_code = "forbid"` in the workspace root manifest.
Core layout, routing, validation, and SVG rendering execute without filesystem, network, or environment access.
Raw pointer conversions for C-ABI and WebAssembly are isolated in `ffi/jalur-cdylib` and validate non-null and non-overlapping slices before calling `jalur_core::abi`.

### Multi-Tenant Protections

- **Resource bounds (`ResourceLimits`)**: CLI and ABI entrypoints enforce explicit limits before layout or A* allocation (`2 MiB` max input, `64` lanes, `2,000` nodes, `10,000` edges, `512` max pinned column, `32` manual bends per edge, `1,024` bytes per label, and `2,000,000` A* grid states).
- **Hash-flooding protection**: Untrusted node IDs and connector pairing labels in `crates/jalur-core/src/validate.rs` use ordered `BTreeSet` and `BTreeMap` structures with worst-case `O(N log N)` bounds and deterministic ordering without host RNG.
- **XML escaping**: All user-supplied titles, IDs, labels, metadata fields, and font names are escaped through `escape_xml` before SVG emission.
- **No-panic discipline**: `unwrap_used`, `expect_used`, `todo`, `unimplemented`, and panic macros are forbidden across `crates/`, `apps/`, and `ffi/`.

## Supported Versions

| Version | Status |
| --- | --- |
| `0.1.x` (main) | Supported |

## Reporting a Vulnerability

Report security issues privately through GitHub Security Advisories on `frsswq/jalur` instead of opening a public issue.
Include a minimal `DiagramSpec` JSON payload or CLI invocation that reproduces the issue.
We aim to acknowledge reports within 3 business days and ship a fix or mitigation promptly.
