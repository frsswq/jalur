# Security Policy

## Security Architecture

`jalur` is built in Blood with zero `unsafe` blocks.
Core layout, routing, validation, and SVG rendering execute without filesystem, network, or environment access.
The compiled WebAssembly module (`jalur.wasm`) operates solely on caller-provided byte buffers.

### Multi-Tenant Protections

- **Resource bounds (`ResourceLimits`)**: CLI and FFI entrypoints enforce explicit limits before layout or A* allocation (`2 MiB` max input, `64` lanes, `2,000` nodes, `10,000` edges, `512` max pinned column, `32` manual bends per edge, `1,024` bytes per label, and `2,000,000` A* grid states).
- **Hash-flooding protection**: Untrusted node IDs and connector pairing labels in `validate.blood` use `std.SecureMap` (keyed SipHash-2-4).
- **XML escaping**: All user-supplied titles, IDs, labels, metadata fields, and font names are escaped through `escape_xml` before SVG emission.
- **Pinned CI toolchain**: GitHub Actions workflows pin the Blood compiler release version (`0.0.23`) with fail-closed SHA-256 verification.

## Supported Versions

| Version | Status |
| --- | --- |
| `0.0.x` (main) | Supported |

## Reporting a Vulnerability

Please report security issues privately through GitHub Security Advisories on `frsswq/jalur` instead of opening a public issue.
Include a minimal `DiagramSpec` JSON payload or CLI invocation that reproduces the issue.
We aim to acknowledge reports within 3 business days and ship a fix or mitigation promptly.
