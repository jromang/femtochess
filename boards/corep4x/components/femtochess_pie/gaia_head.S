/*
 * Gaia's output on the ESP32-P4's PIE (#83): gaiachess's `nnue_p4::scalar::activate` (the
 * pairwise product of the accumulators) and `nnue_p4::scalar::forward` (the head), bit for bit,
 * for its network P4-B. The hook gaiachess takes under `embedded` (`nnue_p4::hook`) calls them
 * in turn, its `output` (src/ffi/pie.rs).
 *
 *     void femtochess_pie_gaia_activate(const int16_t *first, const int16_t *second, uint8_t *out);
 *
 * - `first`, `second`: a perspective's 256 int16 sums each, the side to move's first; `out`: 256
 *   bytes, written. Every pointer 16-byte aligned.
 * - out[h·128 + i] = (min(max(v[i], 0), 255) · min(max(v[i + 128], 0), 255)) >> 9 with v =
 *   first (h = 0) then second (h = 1), i < 128. The reference clamps the left half to 0…255 and
 *   the right one to …255 only, then the product's shift to 0…255; a right half below 0 gives a
 *   product of at most 0, so a result of 0 once clamped, which the right half clamped at 0 gives
 *   too. Every result is at most (255 · 255) >> 9 = 127.
 *
 *     int32_t femtochess_pie_gaia_forward(const uint8_t *ft, const struct gaia_head *head);
 *
 *     struct gaia_head {                 // one head (stack) of P4-B, as gaiachess lays it out
 *         const int8_t *l1_weights;      // [64 groups][32 outputs × 4 inputs]
 *         const int32_t *l1_biases;      // [32]
 *         const int8_t *l2_weights;      // [16 groups][64 outputs × 4 inputs]
 *         const int32_t *l2_biases;      // [64]
 *         const int8_t *l3_weights_a;    // [64]
 *         const int32_t *l3_weights_h;   // [32]
 *         int32_t l3_bias;
 *     };
 *
 * - `ft`: the 256 activations, each at most 127 (what `activate` makes); 16-byte aligned, as are
 *   every array of `head` but `l3_weights_h` (4 bytes). Returns the head's output, unit 2⁻¹⁴:
 *   - L1: l1[o] = l1_biases[o] + Σᵢ ft[i] · l1_weights[i / 4][o · 4 + i % 4], o < 32;
 *   - a1[o] = min((l1[o]²) >> 21, 127), a1[32 + o] = min(max(l1[o] >> 7, 0), 127);
 *   - L2: l2[o] = l2_biases[o] + Σᵢ a1[i] · l2_weights[i / 4][o · 4 + i % 4], o < 64;
 *   - out = l3_bias + Σᵢ a1[i] · l3_weights_a[i] + Σⱼ ((g² · v) >> 14) · l3_weights_h[j]
 *     + l1[30] − l1[31], with g = min(max(l2[j] >> 6, 0), 127) and v = min(max(l2[32 + j] >> 6,
 *     −127), 127), j < 32.
 *   The int32 sums are the reference's (a release build's, whose sums wrap) wherever L1's and
 *   L2's stay within the int32 range, which a P4-B head's always do (below): the order of the
 *   additions then does not matter, and the zero groups of four inputs the reference skips add 0
 *   here. Reads exactly the 256 bytes of `ft` and the head's arrays, nothing past their ends.
 *
 * The caller (src/ffi/pie.rs) checks the alignments: the PIE's 128-bit loads and stores clear an
 * address's low four bits, its 32-bit ones the low two (CFG.mis_ld and mis_st are 0, as at
 * reset). gaiachess aligns them under `embedded` (its #502).
 *
 * Why they equal the reference
 *
 * activate, 16 outputs a step: two vectors of 8 int16 from each half; `esp.vmax.s16` with 0 and
 * `esp.vmin.s16` with 255 clamp them (exact); `esp.vmul.u16` multiplies them as unsigned 16-bit
 * lanes into 32 bits and shifts the products right by SAR, 9, keeping the low 16 bits (TRM
 * 4.7.2.155): both factors are 0…255, the product at most 65 025, exact, and so is the shift
 * once rounded toward −∞: `esp.vmul.u16`'s rounding mode is the dynamic one, CFG.vxrm (GAS
 * encodes rm 7), which the kernel sets to 0, FLOOR (TRM 4.4.5, table 4.4-3), restoring CFG on
 * the way out (FreeRTOS does not save CFG with a task's PIE registers); a logical shift of a
 * non-negative product rounded down is the reference's `>>`. `esp.vunzip.8` then takes the low
 * byte of each 16-bit lane of the two vectors, in order (TRM 4.7.2.254): the 16 results, each at
 * most 127.
 *
 * forward's products, one pass of the inputs for each 16 bytes of a group's weights: a group's
 * 16 bytes j = 4·o + i hold the weights from its 4 inputs i to its 4 outputs o (T7's layout).
 * `esp.vldbc.32.ip` loads the group's 4 inputs and repeats them in the 4 words of a register
 * (TRM 4.7.2.287), so that lane j holds input i = j % 4; `esp.vmulas.s8.qacc` adds each lane's
 * product of the two (int8 × int8: the inputs are at most 127, exact as int8) to that lane's
 * 32-bit sum in QACC (lane j: QACC_L or QACC_H, 32 bits each; TRM 4.7.2.23), saturated to the
 * int32 range. After a pass over the groups, lane 4·o + i holds output o's products from the
 * inputs i, i + 4, i + 8…: `esp.st.qacc.*.128.ip` store the 16 lanes in order (TRM
 * 4.7.2.306–309), four vectors are loaded back (output o's four lanes in vector o), and a 4 × 4
 * transposition by `esp.vunzip.32` (TRM 4.7.2.253) with `esp.vadd.s32` (saturated too) adds
 * each output's four lanes: (o0 o1 o2 o3) in one vector, to which the 4 biases are added. L1: 8
 * passes of 64 groups; L2: 16 passes of 16 groups. No saturation happens in a P4-B head: a lane
 * sums at most 64 products of 127 by ±128 (1 040 384), an output at most 256 (4 161 536), so
 * only a bias within 4 161 536 of an end of the int32 range could take a sum out of it, where
 * the reference's would wrap (trained biases are some thousands; gaiachess's tests of its AVX2
 * kernels draw them within ±2²⁰). (As for the rows, the instructions' sat bit at 0, `trunc`,
 * would wrap like the reference; esp-emu 1.6.0 does not run those forms.)
 *
 * The rest in the core's integer instructions (Zbb's `min`, `max`, `minu`), as the reference:
 * - a1's square: with t = |l1[o]| as an unsigned number (`max(−x, x)`: 2³¹ for −2³¹) limited to
 *   16 383, (t · t) >> 21 is the reference's min((x² as i64) >> 21, 127): below 16 384, t² < 2³¹
 *   is exact in 32 bits and its shift at most 127; from 16 384 up the reference's is 127, and so
 *   is (16 383²) >> 21;
 * - the linear half, the gate and L3 instruction for instruction as the reference's (`srai` for
 *   its `>>` on i32, `mul` and `add` for its wrapping `*` and `+`); a1 · l3_weights_a by
 *   `esp.vmulas.s8.qacc` on the 64 bytes of a1 (each at most 127: at most 1 040 384 in all), its
 *   16 lanes added up.
 *
 * Instructions: activate 16 a step of 16 outputs, 256 and 12 more; forward's L1 2 a group and
 * pass and 25 a pass (8 × 153), L2 the same (16 × 57), a1 13 an output (416), the gate and L3
 * 16 a pair (512) and some 40 more: about 3,300 for an output, and 3,600 with activate.
 *
 * Registers: the PIE's address registers are x8–x15 and x24–x31 (a0–a5, s0–s1, s8–s11, t3–t6).
 * Only caller-saved registers, q0–q7, QACC, SAR, the hardware loop 0, and CFG (restored) are
 * used; forward keeps 512 bytes on the stack (16-byte aligned, as the ABI keeps sp).
 */

    .section .text.femtochess_pie_gaia_head, "ax", @progbits
    .option push
    .option norvc

/* activate: a0 first, a1 second, a2 out. One half: a0 its left 128 sums, a3 its right 128. */
    .global femtochess_pie_gaia_activate
    .type femtochess_pie_gaia_activate, @function
    .balign 4
femtochess_pie_gaia_activate:
    esp.movx.r.cfg t4                   /* CFG, restored at the end */
    li t5, 0xffffff0f
    and t5, t4, t5
    esp.movx.w.cfg t5                   /* vxrm (bits 7:4) = 0: shifts rounded toward −∞ */
    li t3, 9
    esp.movx.w.sar t3                   /* the products' shift */
    esp.zero.q q6                       /* 0 in every lane */
    li t3, 0x00ff00ff
    esp.movi.32.q q7, t3, 0             /* 255 in every 16-bit lane */
    esp.movi.32.q q7, t3, 1
    esp.movi.32.q q7, t3, 2
    esp.movi.32.q q7, t3, 3
    li t6, 2                            /* two halves */
2:  addi a3, a0, 256
    li t3, 8
    esp.lp.setup 0, t3, 1f
    esp.vld.128.ip q0, a0, 16           /* left 0–7 */
    esp.vld.128.ip q1, a0, 16           /* left 8–15 */
    esp.vld.128.ip q2, a3, 16           /* right 0–7 */
    esp.vld.128.ip q3, a3, 16           /* right 8–15 */
    esp.vmax.s16 q0, q0, q6
    esp.vmax.s16 q1, q1, q6
    esp.vmax.s16 q2, q2, q6
    esp.vmax.s16 q3, q3, q6
    esp.vmin.s16 q0, q0, q7
    esp.vmin.s16 q1, q1, q7
    esp.vmin.s16 q2, q2, q7
    esp.vmin.s16 q3, q3, q7
    esp.vmul.u16 q0, q0, q2             /* (left · right) >> 9, 0–7 */
    esp.vmul.u16 q1, q1, q3             /* 8–15 */
    esp.vunzip.8 q0, q1                 /* their low bytes, 0–15, in q0 */
1:  esp.vst.128.ip q0, a2, 16
    mv a0, a1                           /* the second half */
    addi t6, t6, -1
    bnez t6, 2b
    esp.movx.w.cfg t4
    ret
    .size femtochess_pie_gaia_activate, .-femtochess_pie_gaia_activate

/* The stack frame of forward. */
    .equ PARTIAL, 0                     /* a pass's 16 lanes of QACC, int32 */
    .equ L1S, 64                        /* L1's 32 sums */
    .equ A1, 192                        /* a1's 64 bytes */
    .equ L2S, 256                       /* L2's 64 sums */
    .equ FRAME, 512
    .equ SKIP_POS, L1S + 4 * 30         /* l1[30], added straight to the output */
    .equ SKIP_NEG, L1S + 4 * 31         /* l1[31], subtracted */

/* One layer's products, its sums to \out: \passes passes of \groups groups, a group's weights
 * \stride bytes. a0 the inputs (kept), a2 the weights, a3 the biases, a4 the sums (both moved on
 * by the passes), t6 \stride; uses t2, t3, t4, t5, a5, q0–q5, QACC. */
.macro layer groups, passes, stride
    li t6, \stride
    li t2, \passes
3:  esp.zero.qacc
    mv t4, a0                           /* the inputs, from the first */
    mv t5, a2                           /* this pass's 16 bytes of the first group */
    esp.vld.128.xp q0, t5, t6           /* loaded; t5 to the next group's */
    li t3, \groups - 1
    esp.lp.setup 0, t3, 4f
    esp.vldbc.32.ip q1, t4, 4           /* the group's 4 inputs, in each word */
4:  esp.vmulas.s8.qacc.ld.xp q0, t5, t6, q0, q1 /* += weights · inputs; the next group's */
    esp.vldbc.32.ip q1, t4, 4           /* the last group, without a load past it */
    esp.vmulas.s8.qacc q0, q1
    addi a5, sp, PARTIAL
    esp.st.qacc.l.l.128.ip a5, 16       /* lanes 0–3: output 0's four sums */
    esp.st.qacc.l.h.128.ip a5, 16       /* 4–7: output 1's */
    esp.st.qacc.h.l.128.ip a5, 16       /* 8–11: output 2's */
    esp.st.qacc.h.h.128.ip a5, 16       /* 12–15: output 3's */
    addi a5, sp, PARTIAL
    esp.vld.128.ip q2, a5, 16           /* (A0 A1 A2 A3) */
    esp.vld.128.ip q3, a5, 16           /* (B0 B1 B2 B3) */
    esp.vld.128.ip q4, a5, 16           /* (C0 …) */
    esp.vld.128.ip q5, a5, 16           /* (D0 …) */
    esp.vunzip.32 q2, q3                /* q2 (A0 A2 B0 B2), q3 (A1 A3 B1 B3) */
    esp.vunzip.32 q4, q5                /* q4 (C0 C2 D0 D2), q5 (C1 C3 D1 D3) */
    esp.vadd.s32 q2, q2, q3             /* (A01 A23 B01 B23) */
    esp.vadd.s32 q4, q4, q5             /* (C01 C23 D01 D23) */
    esp.vunzip.32 q2, q4                /* q2 (A01 B01 C01 D01), q4 (A23 B23 C23 D23) */
    esp.vadd.s32 q2, q2, q4             /* (A B C D) */
    esp.vld.128.ip q3, a3, 16           /* their biases */
    esp.vadd.s32 q2, q2, q3
    esp.vst.128.ip q2, a4, 16
    addi a2, a2, 16                     /* the next 16 bytes of each group */
    addi t2, t2, -1
    bnez t2, 3b
.endm

/* forward: a0 ft, a1 head. */
    .global femtochess_pie_gaia_forward
    .type femtochess_pie_gaia_forward, @function
    .balign 4
femtochess_pie_gaia_forward:
    addi sp, sp, -FRAME

    /* L1: 256 inputs (ft) → 32 sums. */
    lw a2, 0(a1)                        /* l1_weights */
    lw a3, 4(a1)                        /* l1_biases */
    addi a4, sp, L1S
    layer 64, 8, 128

    /* a1: 32 squares, then 32 linear, as bytes. */
    addi t4, sp, L1S
    addi t5, sp, A1
    li a6, 16383
    li a7, 127
    li t3, 32
    esp.lp.setup 0, t3, 5f
    lw t0, 0(t4)                        /* x = l1[o] */
    addi t4, t4, 4
    neg t1, t0
    max t1, t1, t0                      /* |x|, unsigned (2³¹ for −2³¹) */
    minu t1, t1, a6                     /* at most 16 383 */
    mul t1, t1, t1
    srli t1, t1, 21                     /* min(x² >> 21, 127) */
    sb t1, 0(t5)
    srai t1, t0, 7
    max t1, t1, zero
    min t1, t1, a7                      /* min(max(x >> 7, 0), 127) */
    sb t1, 32(t5)
5:  addi t5, t5, 1

    /* L2: 64 inputs (a1) → 64 sums. */
    addi a0, sp, A1
    lw a2, 8(a1)                        /* l2_weights */
    lw a3, 12(a1)                       /* l2_biases */
    addi a4, sp, L2S
    layer 16, 16, 256

    /* out = l3_bias + l1[30] − l1[31] … */
    lw a6, 24(a1)                       /* l3_bias */
    lw t0, SKIP_POS(sp)
    lw t1, SKIP_NEG(sp)
    add a6, a6, t0
    sub a6, a6, t1

    /* … + a1 · l3_weights_a: 64 bytes by 64, in the 16 lanes of QACC, then added up. */
    lw a2, 16(a1)                       /* l3_weights_a */
    addi t4, sp, A1
    esp.zero.qacc
    esp.vld.128.ip q0, t4, 16
    esp.vld.128.ip q1, a2, 16
    esp.vmulas.s8.qacc q0, q1
    esp.vld.128.ip q0, t4, 16
    esp.vld.128.ip q1, a2, 16
    esp.vmulas.s8.qacc q0, q1
    esp.vld.128.ip q0, t4, 16
    esp.vld.128.ip q1, a2, 16
    esp.vmulas.s8.qacc q0, q1
    esp.vld.128.ip q0, t4, 16
    esp.vld.128.ip q1, a2, 16
    esp.vmulas.s8.qacc q0, q1
    addi a5, sp, PARTIAL
    esp.st.qacc.l.l.128.ip a5, 16
    esp.st.qacc.l.h.128.ip a5, 16
    esp.st.qacc.h.l.128.ip a5, 16
    esp.st.qacc.h.h.128.ip a5, 16
    addi a5, sp, PARTIAL
    esp.vld.128.ip q0, a5, 16
    esp.vld.128.ip q1, a5, 16
    esp.vld.128.ip q2, a5, 16
    esp.vld.128.ip q3, a5, 16
    esp.vadd.s32 q0, q0, q1
    esp.vadd.s32 q2, q2, q3
    esp.vadd.s32 q0, q0, q2
    addi a5, sp, PARTIAL
    esp.vst.128.ip q0, a5, 16
    lw t0, PARTIAL(sp)
    lw t1, PARTIAL + 4(sp)
    lw t2, PARTIAL + 8(sp)
    lw t3, PARTIAL + 12(sp)
    add t0, t0, t1
    add t2, t2, t3
    add a6, a6, t0
    add a6, a6, t2

    /* … + Σⱼ ((g² · v) >> 14) · l3_weights_h[j]. */
    lw a3, 20(a1)                       /* l3_weights_h */
    addi t4, sp, L2S
    li a7, 127
    li a5, -127
    li t3, 32
    esp.lp.setup 0, t3, 6f
    lw t0, 0(t4)                        /* l2[j] */
    lw t1, 128(t4)                      /* l2[32 + j] */
    addi t4, t4, 4
    srai t0, t0, 6
    max t0, t0, zero
    min t0, t0, a7                      /* g */
    srai t1, t1, 6
    max t1, t1, a5
    min t1, t1, a7                      /* v */
    mul t0, t0, t0
    mul t0, t0, t1
    srai t0, t0, 14
    lw t1, 0(a3)
    addi a3, a3, 4
    mul t0, t0, t1
6:  add a6, a6, t0

    mv a0, a6
    addi sp, sp, FRAME
    ret
    .size femtochess_pie_gaia_forward, .-femtochess_pie_gaia_forward

    .option pop
