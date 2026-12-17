/*
 * The scalar work around the PIE's panel product, for Maia-3 in int8 (#155): a row's
 * quantization and a panel's dequantization, crates/nn's `int8::quantize_row_reference` and
 * `int8::dequantize_reference` bit for bit. The core's FPU (RV32F) and its hardware loops: the
 * PIE has no floating point. Every operation is the one the reference's Rust makes, in the same
 * order, with round to nearest, ties to even, as Rust's arithmetic rounds (written out on each
 * instruction: the same as the dynamic mode, FRM being 0); `fmax.s` and `fmin.s` return the
 * operand that is not a NaN, as Rust's `f32::max` and `f32::min` do; there is no fused
 * multiply-add. Only the order of independent operations changes: four values or sums at a
 * time, to keep the FPU's pipeline busy.
 *
 *     float femtochess_pie_quantize_row(const float *x, int8_t *row, uint32_t n);
 *
 * `x`: n values (4-byte aligned). Writes `row[0..n]` (n bytes, nothing more): each value
 * quantized with the row's scale; returns the scale.
 * - The largest magnitude: max(0, |x₀|, |x₁|, …), as the reference's fold; four running maxima,
 *   then the maximum of the four: a maximum is exact, its order does not matter, and a NaN is
 *   skipped whatever its place.
 * - The scales: if absmax ≥ 2⁻¹²⁶ (f32::MIN_POSITIVE), scale = absmax / 127 and inverse =
 *   127 / absmax, else both 0 (`int8::scales`).
 * - Each value: t = min(max(v · inverse, −127), 127); the byte is the low byte of the bits of
 *   t + 1.5 · 2²³ (`int8::quantize`).
 *
 *     void femtochess_pie_dequantize(const int32_t *sums, const float *scales,
 *                                    const float *row_scales, const float *bias, float *y,
 *                                    uint32_t rows, uint32_t width, uint32_t stride);
 *
 * `sums`: rows × 16 int32 (a row's 64 bytes, 4-byte aligned); `scales`, `bias`: width values;
 * `row_scales`: rows values; `y`: written at y[r · stride + c] for r < rows, c < width (stride in
 * bytes), and nowhere else. Each: (float(sums[r][c]) · scales[c]) · row_scales[r] + bias[c]
 * (`int8::dequantize`). Width 16, a whole panel, keeps the scales in registers and runs 16 sums
 * straight; a narrower panel (a layer's last) goes one sum at a time.
 */

    .section .text.femtochess_pie_quantize_row, "ax", @progbits
    .option push
    .option norvc
    .global femtochess_pie_quantize_row
    .type femtochess_pie_quantize_row, @function
    .balign 4

/* Registers:
 *   a0  the next value to read      a1  the next byte to write      a2  the values
 *   t3  a hardware loop's count (a PIE-capable register, as ESP-DL counts its loops)
 *   ft0–ft3  the running maxima, then: ft0 absmax, ft1 −127, ft2 127, ft3 the inverse,
 *            ft4 1.5 · 2²³
 *   ft6–ft9  four values in flight      fa0  the scale
 */
femtochess_pie_quantize_row:
    fmv.w.x ft0, zero
    fmv.w.x ft1, zero
    fmv.w.x ft2, zero
    fmv.w.x ft3, zero
    mv t0, a0
    srli t3, a2, 2                      /* groups of four values */
    beqz t3, 2f
    esp.lp.setup 0, t3, 1f
    flw ft6, 0(t0)
    flw ft7, 4(t0)
    flw ft8, 8(t0)
    flw ft9, 12(t0)
    addi t0, t0, 16
    fabs.s ft6, ft6
    fabs.s ft7, ft7
    fabs.s ft8, ft8
    fabs.s ft9, ft9
    fmax.s ft0, ft0, ft6
    fmax.s ft1, ft1, ft7
    fmax.s ft2, ft2, ft8
1:  fmax.s ft3, ft3, ft9
2:  andi t1, a2, 3                      /* the 0 to 3 values left */
    beqz t1, 4f
3:  flw ft6, 0(t0)
    addi t0, t0, 4
    fabs.s ft6, ft6
    fmax.s ft0, ft0, ft6
    addi t1, t1, -1
    bnez t1, 3b
4:  fmax.s ft0, ft0, ft1
    fmax.s ft2, ft2, ft3
    fmax.s ft0, ft0, ft2                /* absmax */

    li t0, 0x00800000                   /* f32::MIN_POSITIVE, 2⁻¹²⁶ */
    fmv.w.x ft1, t0
    li t0, 0x42fe0000                   /* 127.0 */
    fmv.w.x ft2, t0
    fmv.w.x fa0, zero                   /* the scale and its inverse: 0 ... */
    fmv.w.x ft3, zero
    fle.s t0, ft1, ft0
    beqz t0, 5f
    fdiv.s fa0, ft0, ft2, rne           /* ... unless absmax ≥ 2⁻¹²⁶: absmax / 127 */
    fdiv.s ft3, ft2, ft0, rne           /*                            127 / absmax */
5:  li t0, 0xc2fe0000                   /* −127.0 */
    fmv.w.x ft1, t0
    li t0, 0x4b400000                   /* 1.5 · 2²³ */
    fmv.w.x ft4, t0

    srli t3, a2, 2
    beqz t3, 7f
    esp.lp.setup 0, t3, 6f
    flw ft6, 0(a0)
    flw ft7, 4(a0)
    flw ft8, 8(a0)
    flw ft9, 12(a0)
    addi a0, a0, 16
    fmul.s ft6, ft6, ft3, rne           /* v · inverse */
    fmul.s ft7, ft7, ft3, rne
    fmul.s ft8, ft8, ft3, rne
    fmul.s ft9, ft9, ft3, rne
    fmax.s ft6, ft6, ft1                /* max(·, −127): a NaN gives −127 */
    fmax.s ft7, ft7, ft1
    fmax.s ft8, ft8, ft1
    fmax.s ft9, ft9, ft1
    fmin.s ft6, ft6, ft2                /* min(·, 127) */
    fmin.s ft7, ft7, ft2
    fmin.s ft8, ft8, ft2
    fmin.s ft9, ft9, ft2
    fadd.s ft6, ft6, ft4, rne           /* + 1.5 · 2²³: the integer in the low bits */
    fadd.s ft7, ft7, ft4, rne
    fadd.s ft8, ft8, ft4, rne
    fadd.s ft9, ft9, ft4, rne
    fmv.x.w t0, ft6
    fmv.x.w t1, ft7
    fmv.x.w t2, ft8
    fmv.x.w t4, ft9
    sb t0, 0(a1)                        /* their low bytes */
    sb t1, 1(a1)
    sb t2, 2(a1)
    sb t4, 3(a1)
6:  addi a1, a1, 4
7:  andi t1, a2, 3
    beqz t1, 9f
8:  flw ft6, 0(a0)
    addi a0, a0, 4
    fmul.s ft6, ft6, ft3, rne
    fmax.s ft6, ft6, ft1
    fmin.s ft6, ft6, ft2
    fadd.s ft6, ft6, ft4, rne
    fmv.x.w t0, ft6
    sb t0, 0(a1)
    addi a1, a1, 1
    addi t1, t1, -1
    bnez t1, 8b
9:  ret

    .option pop
    .size femtochess_pie_quantize_row, .-femtochess_pie_quantize_row


    .section .text.femtochess_pie_dequantize, "ax", @progbits
    .option push
    .option norvc
    .global femtochess_pie_dequantize
    .type femtochess_pie_dequantize, @function
    .balign 4

/* Four sums of a row, lanes \c to \c + 3, scales in \s0–\s3: their four chains interleaved. */
.macro dequantize4 c, s0, s1, s2, s3
    lw t0, (4 * \c)(a0)
    lw t1, (4 * \c + 4)(a0)
    lw t2, (4 * \c + 8)(a0)
    lw t4, (4 * \c + 12)(a0)
    fcvt.s.w fa4, t0, rne               /* float(sum) */
    fcvt.s.w fa5, t1, rne
    fcvt.s.w fa6, t2, rne
    fcvt.s.w fa7, t4, rne
    fmul.s fa4, fa4, \s0, rne           /* · the output's scale */
    fmul.s fa5, fa5, \s1, rne
    fmul.s fa6, fa6, \s2, rne
    fmul.s fa7, fa7, \s3, rne
    flw fs1, (4 * \c)(a3)
    flw fs2, (4 * \c + 4)(a3)
    flw fs3, (4 * \c + 8)(a3)
    flw fs4, (4 * \c + 12)(a3)
    fmul.s fa4, fa4, fs0, rne           /* · the row's scale */
    fmul.s fa5, fa5, fs0, rne
    fmul.s fa6, fa6, fs0, rne
    fmul.s fa7, fa7, fs0, rne
    fadd.s fa4, fa4, fs1, rne           /* + the output's bias */
    fadd.s fa5, fa5, fs2, rne
    fadd.s fa6, fa6, fs3, rne
    fadd.s fa7, fa7, fs4, rne
    fsw fa4, (4 * \c)(a4)
    fsw fa5, (4 * \c + 4)(a4)
    fsw fa6, (4 * \c + 8)(a4)
    fsw fa7, (4 * \c + 12)(a4)
.endm

/* Registers:
 *   a0  the row's sums      a1  the scales      a2  the next row's scale      a3  the bias
 *   a4  the row's outputs   a5  the rows        a6  the width                 a7  the stride
 *   Width 16: ft0–ft11 and fa0–fa3 the 16 scales; fs0 the row's scale; fa4–fa7 four sums in
 *   flight, fs1–fs4 their biases (fs0–fs4 are saved: the callee's to keep).
 */
femtochess_pie_dequantize:
    beqz a5, .Ldq_done
    beqz a6, .Ldq_done
    addi sp, sp, -32
    fsw fs0, 0(sp)
    fsw fs1, 4(sp)
    fsw fs2, 8(sp)
    fsw fs3, 12(sp)
    fsw fs4, 16(sp)
    li t0, 16
    bne a6, t0, .Ldq_narrow

    flw ft0, 0(a1)
    flw ft1, 4(a1)
    flw ft2, 8(a1)
    flw ft3, 12(a1)
    flw ft4, 16(a1)
    flw ft5, 20(a1)
    flw ft6, 24(a1)
    flw ft7, 28(a1)
    flw ft8, 32(a1)
    flw ft9, 36(a1)
    flw ft10, 40(a1)
    flw ft11, 44(a1)
    flw fa0, 48(a1)
    flw fa1, 52(a1)
    flw fa2, 56(a1)
    flw fa3, 60(a1)
    esp.lp.setup 0, a5, .Ldq_row_end    /* each row */
    flw fs0, 0(a2)
    addi a2, a2, 4
    dequantize4 0, ft0, ft1, ft2, ft3
    dequantize4 4, ft4, ft5, ft6, ft7
    dequantize4 8, ft8, ft9, ft10, ft11
    dequantize4 12, fa0, fa1, fa2, fa3
    addi a0, a0, 64
.Ldq_row_end:
    add a4, a4, a7
    j .Ldq_restore

.Ldq_narrow:                            /* 1 to 15 outputs: a sum at a time */
    flw fs0, 0(a2)
    addi a2, a2, 4
    li t1, 0                            /* the output's byte offset */
    slli t3, a6, 2
.Ldq_narrow_sum:
    add t0, a0, t1
    lw t0, 0(t0)
    fcvt.s.w fa4, t0, rne
    add t0, a1, t1
    flw fa5, 0(t0)
    fmul.s fa4, fa4, fa5, rne
    fmul.s fa4, fa4, fs0, rne
    add t0, a3, t1
    flw fa5, 0(t0)
    fadd.s fa4, fa4, fa5, rne
    add t0, a4, t1
    fsw fa4, 0(t0)
    addi t1, t1, 4
    bne t1, t3, .Ldq_narrow_sum
    addi a0, a0, 64
    add a4, a4, a7
    addi a5, a5, -1
    bnez a5, .Ldq_narrow

.Ldq_restore:
    flw fs0, 0(sp)
    flw fs1, 4(sp)
    flw fs2, 8(sp)
    flw fs3, 12(sp)
    flw fs4, 16(sp)
    addi sp, sp, 32
.Ldq_done:
    ret

    .option pop
    .size femtochess_pie_dequantize, .-femtochess_pie_dequantize
