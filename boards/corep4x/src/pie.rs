//! Maia's int8 kernels on the ESP32-P4 (#155), for `femtochess_nn::int8`'s hook ([`KERNELS`],
//! installed with `femtochess_nn::int8::install` at every boot, `main.rs`), in assembly: the panel
//! product on the PIE (`components/femtochess_pie/int8_panel.S`), a row's quantization and a
//! panel's dequantization on the FPU (`int8_scale.S`); and the core's cycle counter for their
//! timing by the `pie-check` feature (`cycles.c`).
//!
//! A task that runs a PIE instruction is pinned by FreeRTOS to the core it runs on (ESP-IDF saves
//! the PIE's registers lazily, per core): the engines' threads already are (`tasks.rs`).

use femtochess_nn::int8::{Kernels, LANES, Lanes, Sums};

mod ffi {
    // `components/femtochess_pie/int8_panel.S`, `int8_scale.S` and `cycles.c`.
    unsafe extern "C" {
        pub fn femtochess_pie_panel_s8(
            x: *const i8,
            panel: *const i8,
            sums: *mut i32,
            rows: u32,
            blocks: u32,
        );
        pub fn femtochess_pie_quantize_row(x: *const f32, row: *mut i8, n: u32) -> f32;
        #[allow(clippy::too_many_arguments)]
        pub fn femtochess_pie_dequantize(
            sums: *const i32,
            scales: *const f32,
            row_scales: *const f32,
            bias: *const f32,
            y: *mut f32,
            rows: u32,
            width: u32,
            stride: u32,
        );
        #[cfg(feature = "pie-check")]
        pub fn femtochess_pie_cycles() -> u32;
    }
}

/// The board's kernels.
pub const KERNELS: Kernels = Kernels {
    panel,
    quantize,
    dequantize,
};

/// The panel product on the PIE: `femtochess_nn::int8::PanelKernel`'s contract, `sums.len()`
/// rows of `x` by `panel`, as `femtochess_nn::int8::panel_reference` computes it, bit for bit.
///
/// Panics if the lengths do not fit together (`panel` a whole number of blocks of 16 rows, `x`
/// as many blocks per row as `panel` has), as the reference would read out of bounds.
pub fn panel(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    let blocks = panel.len() / LANES;
    let rows = sums.len();
    assert!(
        panel.len() == blocks * LANES && x.len() == rows * blocks,
        "PIE panel product: {} rows of inputs for {rows} rows of {blocks} blocks, a panel of {}",
        x.len(),
        panel.len()
    );
    if blocks == 0 {
        // No inputs: every sum is 0 (the kernel would write nothing).
        sums.fill(Sums::default());
        return;
    }
    // `usize` is 32 bits on this target: the counts are those of the slices, which fit.
    let (rows, blocks) = (rows as u32, blocks as u32);
    // SAFETY: the kernel reads `rows × blocks × 16` bytes from `x` and `blocks × 256` from
    // `panel`, and writes `rows × 64` bytes to `sums`: exactly the slices' lengths, checked
    // above (`Lanes` is 16 bytes, `Sums` 64). Its 128-bit loads and stores need 16-byte aligned
    // addresses (the PIE clears the low four bits of theirs), which `Lanes` and `Sums` are by
    // their type (`repr(align(16))`), so are the slices' pointers. It holds no pointer after it
    // returns, and uses only the PIE's registers, the hardware loop 0 (no caller of this
    // function runs in a hardware loop: Rust's code has none) and caller-saved registers.
    unsafe {
        ffi::femtochess_pie_panel_s8(
            x.as_ptr().cast(),
            panel.as_ptr().cast(),
            sums.as_mut_ptr().cast(),
            rows,
            blocks,
        );
    }
}

/// A row's quantization on the FPU: `femtochess_nn::int8::QuantizeKernel`'s contract, as
/// `femtochess_nn::int8::quantize_row_reference` computes it, bit for bit.
///
/// Panics if `row` has fewer lanes than `x` has values.
pub fn quantize(x: &[f32], row: &mut [Lanes]) -> f32 {
    assert!(
        x.len() <= row.len() * LANES,
        "quantization: {} values for {} lanes",
        x.len(),
        row.len() * LANES
    );
    // SAFETY: the kernel reads `x.len()` values from `x` and writes `x.len()` bytes from the
    // start of `row`, which has room for them (checked above); `f32` and `Lanes` give the
    // alignments its loads and stores need (4 bytes and 1). It uses the hardware loop 0 (no caller
    // runs in a hardware loop) and caller-saved registers, and returns the scale in `fa0`, as the
    // C ABI returns a `float`.
    unsafe { ffi::femtochess_pie_quantize_row(x.as_ptr(), row.as_mut_ptr().cast(), x.len() as u32) }
}

/// A panel's dequantization on the FPU: `femtochess_nn::int8::DequantizeKernel`'s contract, as
/// `femtochess_nn::int8::dequantize_reference` computes it, bit for bit.
///
/// Panics where the reference would index out of bounds: more than 16 outputs, fewer biases
/// than outputs or row scales than rows, `y` too short for the last row.
pub fn dequantize(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    let (rows, width) = (sums.len(), scales.len());
    assert!(
        width <= LANES && bias.len() >= width && row_scales.len() >= rows,
        "dequantization: {width} outputs, {} biases, {rows} rows, {} row scales",
        bias.len(),
        row_scales.len()
    );
    if rows == 0 || width == 0 {
        return;
    }
    let end = (rows - 1)
        .checked_mul(stride)
        .and_then(|start| start.checked_add(width));
    assert!(
        end.is_some_and(|end| end <= y.len()),
        "dequantization: {rows} rows of {width} every {stride} in {} outputs",
        y.len()
    );
    // The stride in bytes, which fits: the rows are within `y`, so is `stride` × 4 (`y`'s bytes
    // fit in an `isize`) when there are several; with one row, it is not used.
    let stride = if rows > 1 { stride * 4 } else { 0 };
    // SAFETY: the kernel reads `rows` × 64 bytes of sums (the slice: `Sums` is 64 bytes),
    // `width` scales and biases and `rows` row scales (checked above), and writes
    // `y[r * stride + c]` for `r` < `rows` and `c` < `width` only, within `y` (checked above);
    // `Sums` and `f32` give the 4-byte alignment its loads and stores need. It uses the hardware
    // loop 0 (no caller runs in a hardware loop), caller-saved registers, and saves the
    // callee-saved `fs0`–`fs4` it uses on its stack.
    unsafe {
        ffi::femtochess_pie_dequantize(
            sums.as_ptr().cast(),
            scales.as_ptr(),
            row_scales.as_ptr(),
            bias.as_ptr(),
            y.as_mut_ptr(),
            rows as u32,
            width as u32,
            stride as u32,
        );
    }
}

/// The calling core's cycle counter (400 MHz: it wraps every 10.7 s).
#[cfg(feature = "pie-check")]
pub fn cycles() -> u32 {
    // SAFETY: ESP-IDF's `esp_cpu_get_cycle_count()`, a read of the core's cycle counter.
    unsafe { ffi::femtochess_pie_cycles() }
}
