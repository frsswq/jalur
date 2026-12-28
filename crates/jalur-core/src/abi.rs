//! Safe slice-based buffer protocol backing the C-ABI and WebAssembly exports.

use crate::layout::layout_diagram;
use crate::svg::render_svg;
use crate::types::{
    DiagramSpec, LayoutConfig, ResourceLimits, Severity, ValidationIssue, ValidationReport,
};
use crate::validate::{check_diagram, validate_resource_limits};

/// ABI version for the `jalur` C and WebAssembly buffer interface.
pub const fn abi_version() -> u32 {
    1
}

/// Copies `text` bytes into caller-provided `out` slice.
/// Returns written byte count (`>= 0`) on success, `-(required_len)` (`<= -2`) if `out` is too
/// small, or `-1` if `text` exceeds `i32::MAX`.
fn write_slice_result(text: &str, out: &mut [u8]) -> i32 {
    let bytes = text.as_bytes();
    let n = bytes.len();
    if n > i32::MAX as usize {
        return -1;
    }
    if n > out.len() {
        return if n == 1 { -2 } else { -(n as i32) };
    }
    out[..n].copy_from_slice(bytes);
    n as i32
}

fn spec_layout_config(spec: &DiagramSpec) -> LayoutConfig {
    spec.config.unwrap_or_default()
}

fn write_check_error(code: &str, message: String, out: &mut [u8]) -> i32 {
    let rep = ValidationReport {
        valid: false,
        issues: vec![ValidationIssue {
            code: code.to_owned(),
            severity: Severity::Error,
            message,
        }],
    };
    let Ok(encoded) = serde_json::to_string(&rep) else {
        return -1;
    };
    write_slice_result(&encoded, out)
}

fn decode_bounded_spec(input: &[u8]) -> Option<DiagramSpec> {
    let limits = ResourceLimits::default();
    if (input.len() as u64) > limits.max_input_bytes {
        return None;
    }
    let raw = std::str::from_utf8(input).ok()?;
    let spec: DiagramSpec = serde_json::from_str(raw).ok()?;
    if !validate_resource_limits(&spec, limits).is_empty() {
        return None;
    }
    Some(spec)
}

/// Decodes `DiagramSpec` JSON from `input`, computes layout and orthogonal routes,
/// and writes `LayoutResult` JSON into `out`.
/// Returns written bytes (`>= 0`), `-required_bytes` if `out` is too small, or `-1` on error.
pub fn layout_json_into(input: &[u8], out: &mut [u8]) -> i32 {
    let Some(spec) = decode_bounded_spec(input) else {
        return -1;
    };
    let layout = layout_diagram(&spec, spec_layout_config(&spec));
    let Ok(encoded) = serde_json::to_string(&layout) else {
        return -1;
    };
    write_slice_result(&encoded, out)
}

/// Decodes `DiagramSpec` JSON from `input`, lays out and routes the flowchart,
/// and writes accessible standalone SVG XML into `out`.
/// Returns written bytes (`>= 0`), `-required_bytes` if `out` is too small, or `-1` on error.
pub fn render_svg_into(input: &[u8], out: &mut [u8]) -> i32 {
    let Some(spec) = decode_bounded_spec(input) else {
        return -1;
    };
    let layout = layout_diagram(&spec, spec_layout_config(&spec));
    let svg = render_svg(&layout);
    write_slice_result(&svg, out)
}

/// Decodes `DiagramSpec` JSON from `input`, validates resource limits, ISO 5807 rules,
/// and geometric invariants, and writes a structured `ValidationReport` JSON into `out`.
/// Always writes structured JSON diagnostics even for malformed UTF-8, invalid JSON, or limits.
pub fn check_json_into(input: &[u8], out: &mut [u8]) -> i32 {
    let limits = ResourceLimits::default();
    if (input.len() as u64) > limits.max_input_bytes {
        return write_check_error(
            "limit_input_bytes",
            format!(
                "input size {} bytes exceeds limit {}",
                input.len(),
                limits.max_input_bytes
            ),
            out,
        );
    }
    let Ok(raw) = std::str::from_utf8(input) else {
        return write_check_error(
            "invalid_utf8",
            "input payload is not valid UTF-8".to_owned(),
            out,
        );
    };
    let Ok(spec) = serde_json::from_str::<DiagramSpec>(raw) else {
        return write_check_error(
            "invalid_json",
            "input payload is not a valid DiagramSpec JSON document".to_owned(),
            out,
        );
    };
    let report = check_diagram(&spec, spec_layout_config(&spec));
    let Ok(encoded) = serde_json::to_string(&report) else {
        return -1;
    };
    write_slice_result(&encoded, out)
}
