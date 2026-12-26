//! The engines' kernels on the ESP32-P4's PIE, in assembly (`components/femtochess_pie/`), each
//! installed at every boot (`start.rs`):
//! - **Maia's int8 kernels** (#155), for `femtochess_nn::int8`'s hook ([`KERNELS`]): the panel
//!   product on the PIE (`int8_panel.S`), a row's quantization and a panel's dequantization on
//!   the FPU (`int8_scale.S`);
//! - **Gaia's P4-B kernels** (#83), for gaiachess's hook ([`GAIA_KERNELS`], through
//!   `femtochess_gaia::kernels`): the accumulators' rows (`gaia_rows.S`), and the output, the
//!   pairwise product then the head (`gaia_head.S`);
//!
//! and the core's cycle counter for their timing by the `pie-check` feature (`cycles.c`).
//!
//! A task that runs a PIE instruction is pinned by FreeRTOS to the core it runs on (ESP-IDF saves
//! the PIE's registers lazily, per core): the engines' threads already are (`tasks.rs`).

use std::mem::MaybeUninit;

use femtochess_gaia::kernels::{
    self as gaia, Color, Kernels as GaiaKernels, L1_SIZE, NNUEParams, STACKS,
};
use femtochess_nn::int8::{Kernels, LANES, Lanes, Sums};

mod raw {
    // `components/femtochess_pie/int8_panel.S`, `int8_scale.S` and `cycles.c`.
    unsafe extern "C" {
        pub(super) fn femtochess_pie_panel_s8(
            x: *const i8,
            panel: *const i8,
            sums: *mut i32,
            rows: u32,
            blocks: u32,
        );
        pub(super) fn femtochess_pie_quantize_row(x: *const f32, row: *mut i8, n: u32) -> f32;
        pub(super) fn femtochess_pie_dequantize(
            sums: *const i32,
            scales: *const f32,
            row_scales: *const f32,
            bias: *const f32,
            y: *mut f32,
            rows: u32,
            width: u32,
            stride: u32,
        );
        // `components/femtochess_pie/gaia_rows.S` and `gaia_head.S`.
        pub(super) fn femtochess_pie_gaia_add_sub(
            dst: *mut i16,
            src: *const i16,
            a: *const i8,
            s: *const i8,
        );
        pub(super) fn femtochess_pie_gaia_add_sub2(
            dst: *mut i16,
            src: *const i16,
            a: *const i8,
            s0: *const i8,
            s1: *const i8,
        );
        pub(super) fn femtochess_pie_gaia_add_row(v: *mut i16, row: *const i8);
        pub(super) fn femtochess_pie_gaia_sub_row(v: *mut i16, row: *const i8);
        pub(super) fn femtochess_pie_gaia_activate(
            first: *const i16,
            second: *const i16,
            out: *mut u8,
        );
        pub(super) fn femtochess_pie_gaia_forward(
            ft: *const u8,
            head: *const super::GaiaHead,
        ) -> i32;
        #[cfg(feature = "pie-check")]
        pub(crate) fn femtochess_pie_cycles() -> u32;
    }
}

/// The board's kernels.
pub(crate) const KERNELS: Kernels = Kernels {
    panel,
    quantize,
    dequantize,
};

/// The panel product on the PIE: `femtochess_nn::int8::PanelKernel`'s contract, `sums.len()`
/// rows of `x` by `panel`, as `femtochess_nn::int8::panel_reference` computes it, bit for bit.
///
/// Panics if the lengths do not fit together (`panel` a whole number of blocks of 16 rows, `x`
/// as many blocks per row as `panel` has), as the reference would read out of bounds.
pub(crate) fn panel(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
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
        raw::femtochess_pie_panel_s8(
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
pub(crate) fn quantize(x: &[f32], row: &mut [Lanes]) -> f32 {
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
    unsafe { raw::femtochess_pie_quantize_row(x.as_ptr(), row.as_mut_ptr().cast(), x.len() as u32) }
}

/// A panel's dequantization on the FPU: `femtochess_nn::int8::DequantizeKernel`'s contract, as
/// `femtochess_nn::int8::dequantize_reference` computes it, bit for bit.
///
/// Panics where the reference would index out of bounds: more than 16 outputs, fewer biases
/// than outputs or row scales than rows, `y` too short for the last row.
pub(crate) fn dequantize(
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
        raw::femtochess_pie_dequantize(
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

/// Gaia's P4-B kernels on the PIE, for gaiachess's hook (`femtochess_gaia::kernels::install`):
/// every one the hook takes. Each gives gaiachess's reference (`femtochess_gaia::kernels::
/// reference`) to the bit on everything a P4-B network reaches (the hook's contract: beyond, the
/// PIE's int16 sums saturate where the reference's wrap, `gaia_rows.S`); given arrays that are
/// not 16-byte aligned (gaiachess aligns its own under `embedded`), it runs the reference
/// instead.
pub(crate) static GAIA_KERNELS: GaiaKernels = GaiaKernels {
    add_sub: Some(gaia_add_sub),
    add_sub2: Some(gaia_add_sub2),
    add_row: Some(gaia_add_row),
    sub_row: Some(gaia_sub_row),
    output: Some(gaia_output),
};

/// Whether `x` is 16-byte aligned, as the PIE's 128-bit loads and stores need.
fn aligned<T>(x: &T) -> bool {
    (std::ptr::from_ref::<T>(x) as usize).is_multiple_of(16)
}

/// The calls of Gaia's kernels that ran the reference instead (arrays not 16-byte aligned, or
/// activations above 127), for the `pie-check` feature: none in gaiachess's evaluations.
#[cfg(feature = "pie-check")]
pub(crate) static GAIA_FALLBACKS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// A call that runs the reference: counted for the `pie-check` feature.
#[inline]
fn fall_back() {
    #[cfg(feature = "pie-check")]
    GAIA_FALLBACKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// `dst = src + a - s` on the PIE: gaiachess's reference `add_sub`, bit for bit where no sum
/// leaves the int16 range (none of P4-B's does), saturated beyond.
pub(crate) fn gaia_add_sub(
    dst: &mut [i16; L1_SIZE],
    src: &[i16; L1_SIZE],
    a: &[i8; L1_SIZE],
    s: &[i8; L1_SIZE],
) {
    if !(aligned(dst) && aligned(src) && aligned(a) && aligned(s)) {
        fall_back();
        return gaia::reference::add_sub(dst, src, a, s);
    }
    // SAFETY: the kernel reads the 512 bytes of `src` and the 256 of `a` and `s`, and writes the
    // 512 of `dst`: exactly the arrays (`L1_SIZE` is 256, the kernel's width), 16-byte aligned
    // (checked above) as its 128-bit loads and stores need. It holds no pointer after it
    // returns, and uses only the PIE's registers, the hardware loop 0 (no caller of this function
    // runs in a hardware loop: Rust's code has none) and caller-saved registers.
    unsafe {
        raw::femtochess_pie_gaia_add_sub(dst.as_mut_ptr(), src.as_ptr(), a.as_ptr(), s.as_ptr());
    }
}

/// `dst = src + a - s0 - s1` on the PIE: gaiachess's reference `add_sub2`, as [`gaia_add_sub`].
pub(crate) fn gaia_add_sub2(
    dst: &mut [i16; L1_SIZE],
    src: &[i16; L1_SIZE],
    a: &[i8; L1_SIZE],
    s0: &[i8; L1_SIZE],
    s1: &[i8; L1_SIZE],
) {
    if !(aligned(dst) && aligned(src) && aligned(a) && aligned(s0) && aligned(s1)) {
        fall_back();
        return gaia::reference::add_sub2(dst, src, a, s0, s1);
    }
    // SAFETY: as `gaia_add_sub`'s, with `s0` and `s1` read in place of `s`.
    unsafe {
        raw::femtochess_pie_gaia_add_sub2(
            dst.as_mut_ptr(),
            src.as_ptr(),
            a.as_ptr(),
            s0.as_ptr(),
            s1.as_ptr(),
        );
    }
}

/// `v += row` on the PIE: gaiachess's reference `add_row`, as [`gaia_add_sub`].
pub(crate) fn gaia_add_row(v: &mut [i16; L1_SIZE], row: &[i8; L1_SIZE]) {
    if !(aligned(v) && aligned(row)) {
        fall_back();
        return gaia::reference::add_row(v, row);
    }
    // SAFETY: the kernel reads the 256 bytes of `row` and reads then writes the 512 of `v`,
    // 16-byte aligned (checked above); registers as `gaia_add_sub`'s.
    unsafe { raw::femtochess_pie_gaia_add_row(v.as_mut_ptr(), row.as_ptr()) }
}

/// `v -= row` on the PIE: gaiachess's reference `sub_row`, as [`gaia_add_sub`].
pub(crate) fn gaia_sub_row(v: &mut [i16; L1_SIZE], row: &[i8; L1_SIZE]) {
    if !(aligned(v) && aligned(row)) {
        fall_back();
        return gaia::reference::sub_row(v, row);
    }
    // SAFETY: as `gaia_add_row`'s.
    unsafe { raw::femtochess_pie_gaia_sub_row(v.as_mut_ptr(), row.as_ptr()) }
}

/// The 256 activations of the head's inputs, 16-byte aligned for the PIE.
#[repr(C, align(16))]
struct Activations([u8; L1_SIZE]);

/// The pairwise product into `out` on the PIE (`values` aligned: the caller checks), the side to
/// move's perspective first.
fn activate_into(values: &[[i16; L1_SIZE]; 2], stm: Color, out: &mut MaybeUninit<Activations>) {
    let (first, second) = (&values[stm.index()], &values[stm.index() ^ 1]);
    debug_assert!(aligned(first) && aligned(second));
    // SAFETY: the kernel reads the 512 bytes of each perspective's sums and writes the 256 bytes
    // of `out`, all 16-byte aligned (the caller checks `values`; `Activations` is aligned by its
    // type). It saves and restores CFG (its rounding mode set to FLOOR meanwhile), sets SAR, and
    // uses the PIE's registers, the hardware loop 0 and caller-saved registers.
    unsafe {
        raw::femtochess_pie_gaia_activate(first.as_ptr(), second.as_ptr(), out.as_mut_ptr().cast());
    }
}

/// The pairwise product on the PIE: gaiachess's reference `activate`, bit for bit. For the
/// `pie-check` feature: the hook takes [`gaia_output`].
#[cfg(feature = "pie-check")]
pub(crate) fn gaia_activate(values: &[[i16; L1_SIZE]; 2], stm: Color) -> [u8; L1_SIZE] {
    if !values.iter().all(aligned) {
        fall_back();
        return gaia::reference::activate(values, stm);
    }
    let mut out = MaybeUninit::uninit();
    activate_into(values, stm, &mut out);
    // SAFETY: the kernel wrote all 256 bytes.
    unsafe { out.assume_init() }.0
}

/// One head's arrays for the kernel, `struct gaia_head` of `gaia_head.S`.
#[repr(C)]
struct GaiaHead {
    l1_weights: *const i8,
    l1_biases: *const i32,
    l2_weights: *const i8,
    l2_biases: *const i32,
    l3_weights_a: *const i8,
    l3_weights_h: *const i32,
    l3_bias: i32,
}

/// The head `stack` of `params` for the kernel, if every array it loads 128 bits at a time is
/// 16-byte aligned.
fn head(params: &NNUEParams, stack: usize) -> Option<GaiaHead> {
    let (l1w, l1b) = (&params.l1_weights[stack], &params.l1_biases[stack]);
    let (l2w, l2b) = (&params.l2_weights[stack], &params.l2_biases[stack]);
    let l3a = &params.l3_weights_a[stack];
    (aligned(l1w) && aligned(l1b) && aligned(l2w) && aligned(l2b) && aligned(l3a)).then(|| {
        GaiaHead {
            l1_weights: l1w.as_ptr().cast(),
            l1_biases: l1b.as_ptr(),
            l2_weights: l2w.as_ptr().cast(),
            l2_biases: l2b.as_ptr(),
            l3_weights_a: l3a.as_ptr(),
            l3_weights_h: params.l3_weights_h[stack].as_ptr(),
            l3_bias: params.l3_biases[stack],
        }
    })
}

/// The head on the PIE, on activations at most 127 (what the pairwise product makes).
fn forward_on(head: &GaiaHead, ft: &Activations) -> i32 {
    // SAFETY: the kernel reads the 256 bytes of `ft` (aligned by its type) and the head's
    // arrays, whose pointers come from `params` with their full lengths (64 × 128, 32 × 4,
    // 16 × 256, 64 × 4, 64 and 32 × 4 bytes) and are 16-byte aligned (checked by `head`) but
    // for `l3_weights_h`, read 4 bytes at a time (aligned by its type); it writes only its
    // own 512 bytes of stack. It uses the PIE's registers, QACC, the hardware loop 0 and
    // caller-saved registers.
    unsafe { raw::femtochess_pie_gaia_forward(ft.0.as_ptr(), head) }
}

/// The head `stack` on the PIE: gaiachess's reference `forward`, bit for bit while its sums stay
/// within the int32 range (a P4-B head's do: `gaia_head.S`). The PIE's needs activations at most
/// 127, the pairwise product's: for others, and for arrays not 16-byte aligned, the reference
/// runs. For the `pie-check` feature: the hook takes [`gaia_output`].
#[cfg(feature = "pie-check")]
pub(crate) fn gaia_forward(params: &NNUEParams, ft: &[u8; L1_SIZE], stack: usize) -> i32 {
    assert!(stack < STACKS, "P4-B has {STACKS} heads, not {}", stack + 1);
    match head(params, stack) {
        Some(head) if ft.iter().all(|&x| x <= 127) => forward_on(&head, &Activations(*ft)),
        _ => {
            fall_back();
            gaia::reference::forward(params, ft, stack)
        }
    }
}

/// The head on the PIE as [`gaia_forward`], and the cycles of the kernel alone (its checks and
/// the activations' copy left out), for the `pie-check` feature's timing; `None` where
/// [`gaia_forward`] would run the reference.
#[cfg(feature = "pie-check")]
pub(crate) fn gaia_forward_cycles(
    params: &NNUEParams,
    ft: &[u8; L1_SIZE],
    stack: usize,
) -> Option<(i32, u32)> {
    let head = head(params, stack.min(STACKS - 1)).filter(|_| stack < STACKS)?;
    if ft.iter().any(|&x| x > 127) {
        return None;
    }
    let ft = Activations(*ft);
    let start = cycles();
    let out = forward_on(&head, &ft);
    Some((out, cycles().wrapping_sub(start)))
}

/// The head `stack`'s output from both perspectives' sums on the PIE, the pairwise product then
/// the head: gaiachess's reference `forward(params, &activate(values, stm), stack)`, bit for bit
/// while its sums stay within the int32 range. The hook's `output`, once an evaluation.
pub(crate) fn gaia_output(
    params: &NNUEParams,
    values: &[[i16; L1_SIZE]; 2],
    stm: Color,
    stack: usize,
) -> i32 {
    match head(params, stack.min(STACKS - 1)) {
        Some(head) if stack < STACKS && values.iter().all(aligned) => {
            let mut ft = MaybeUninit::uninit();
            activate_into(values, stm, &mut ft);
            // SAFETY: the kernel wrote all 256 bytes.
            forward_on(&head, unsafe { ft.assume_init_ref() })
        }
        _ => {
            fall_back();
            gaia::reference::forward(params, &gaia::reference::activate(values, stm), stack)
        }
    }
}

/// The calling core's cycle counter (400 MHz: it wraps every 10.7 s).
#[cfg(feature = "pie-check")]
pub(crate) fn cycles() -> u32 {
    // SAFETY: ESP-IDF's `esp_cpu_get_cycle_count()`, a read of the core's cycle counter.
    unsafe { raw::femtochess_pie_cycles() }
}
