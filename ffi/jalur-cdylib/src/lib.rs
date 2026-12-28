//! Thin C-ABI and WebAssembly cdylib wrapper around `jalur_core::abi`.
//!
//! All layout, routing, validation, and rendering logic lives in `jalur-core` (`unsafe_code = "forbid"`).
//! This crate isolates only the raw pointer-to-slice conversions and Wasm buffer allocator required
//! by the C and WebAssembly ABI boundary.

use std::alloc::{Layout, alloc, dealloc};
use std::ptr;
use std::slice;

use jalur_core::abi;

fn ranges_overlap(a_ptr: usize, a_len: usize, b_ptr: usize, b_len: usize) -> bool {
    if a_len == 0 || b_len == 0 {
        return false;
    }
    let a_end = a_ptr.saturating_add(a_len);
    let b_end = b_ptr.saturating_add(b_len);
    a_ptr < b_end && b_ptr < a_end
}

#[allow(unsafe_code)]
fn invoke_slice_abi(
    input_ptr: *const u8,
    input_len: usize,
    out_ptr: *mut u8,
    out_len: usize,
    op: fn(&[u8], &mut [u8]) -> i32,
) -> i32 {
    if (input_len > 0 && input_ptr.is_null()) || (out_len > 0 && out_ptr.is_null()) {
        return -1;
    }
    if ranges_overlap(input_ptr as usize, input_len, out_ptr as usize, out_len) {
        return -1;
    }
    let input = if input_len == 0 {
        &[][..]
    } else {
        // SAFETY: Caller guarantees `input_ptr` is valid for `input_len` readable bytes
        // and we verified non-null and non-overlapping with `out_ptr`.
        unsafe { slice::from_raw_parts(input_ptr, input_len) }
    };
    let out = if out_len == 0 {
        &mut [][..]
    } else {
        // SAFETY: Caller guarantees `out_ptr` is valid for `out_len` writable bytes
        // and we verified non-null and non-overlapping with `input_ptr`.
        unsafe { slice::from_raw_parts_mut(out_ptr, out_len) }
    };
    op(input, out)
}

/// Returns the `jalur` C/WebAssembly ABI version (`1`).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn jalur_abi_version() -> u32 {
    abi::abi_version()
}

/// Allocates a caller-owned byte buffer inside the linear memory / heap for Wasm/C hosts.
/// Returns null on zero size or invalid alignment.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn jalur_alloc(size: usize, align: usize) -> *mut u8 {
    if size == 0 {
        return ptr::null_mut();
    }
    let align = align.max(1);
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return ptr::null_mut();
    };
    // SAFETY: `size > 0` and `layout` passed `Layout::from_size_align`.
    unsafe { alloc(layout) }
}

/// Frees a byte buffer previously allocated with `jalur_alloc(size, align)`.
///
/// # Safety
/// `ptr` must be null or a pointer previously returned by `jalur_alloc(size, align)` that has not
/// yet been freed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jalur_free(ptr: *mut u8, size: usize, align: usize) {
    if ptr.is_null() || size == 0 {
        return;
    }
    let align = align.max(1);
    let Ok(layout) = Layout::from_size_align(size, align) else {
        return;
    };
    // SAFETY: Caller passes the exact `(ptr, size, align)` returned by `jalur_alloc`.
    unsafe { dealloc(ptr, layout) }
}

/// Decodes `DiagramSpec` JSON and writes `LayoutResult` JSON into `out_ptr[..out_len]`.
///
/// # Safety
/// When `input_len > 0`, `input_ptr` must be valid for `input_len` readable bytes.
/// When `out_len > 0`, `out_ptr` must be valid for `out_len` writable bytes and must not overlap
/// `input_ptr[..input_len]`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jalur_layout_json(
    input_ptr: *const u8,
    input_len: usize,
    out_ptr: *mut u8,
    out_len: usize,
) -> i32 {
    invoke_slice_abi(
        input_ptr,
        input_len,
        out_ptr,
        out_len,
        abi::layout_json_into,
    )
}

/// Decodes `DiagramSpec` JSON and writes accessible standalone SVG XML into `out_ptr[..out_len]`.
///
/// # Safety
/// When `input_len > 0`, `input_ptr` must be valid for `input_len` readable bytes.
/// When `out_len > 0`, `out_ptr` must be valid for `out_len` writable bytes and must not overlap
/// `input_ptr[..input_len]`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jalur_render_svg(
    input_ptr: *const u8,
    input_len: usize,
    out_ptr: *mut u8,
    out_len: usize,
) -> i32 {
    invoke_slice_abi(input_ptr, input_len, out_ptr, out_len, abi::render_svg_into)
}

/// Decodes `DiagramSpec` JSON and writes structured `ValidationReport` JSON into `out_ptr[..out_len]`.
///
/// # Safety
/// When `input_len > 0`, `input_ptr` must be valid for `input_len` readable bytes.
/// When `out_len > 0`, `out_ptr` must be valid for `out_len` writable bytes and must not overlap
/// `input_ptr[..input_len]`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn jalur_check_json(
    input_ptr: *const u8,
    input_len: usize,
    out_ptr: *mut u8,
    out_len: usize,
) -> i32 {
    invoke_slice_abi(input_ptr, input_len, out_ptr, out_len, abi::check_json_into)
}
