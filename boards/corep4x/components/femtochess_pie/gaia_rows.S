/*
 * Gaia's accumulator rows on the ESP32-P4's PIE (#83): gaiachess's `nnue_p4::scalar::add_sub`,
 * `add_sub2`, `add_row` and `sub_row` (the reference of the kernels gaiachess's hook takes under
 * `embedded`, `nnue_p4::hook`), bit for bit, for its network P4-B.
 *
 *     void femtochess_pie_gaia_add_sub(int16_t *dst, const int16_t *src, const int8_t *a,
 *                                      const int8_t *s);
 *     void femtochess_pie_gaia_add_sub2(int16_t *dst, const int16_t *src, const int8_t *a,
 *                                       const int8_t *s0, const int8_t *s1);
 *     void femtochess_pie_gaia_add_row(int16_t *v, const int8_t *row);
 *     void femtochess_pie_gaia_sub_row(int16_t *v, const int8_t *row);
 *
 * - 256 lanes each, P4-B's accumulator width: `dst`, `src` and `v` are 256 int16 (512 bytes),
 *   `a`, `s`, `s0`, `s1` and `row` 256 int8 (a row of the feature transformer, 256 bytes). Every
 *   pointer 16-byte aligned. Each reads exactly those bytes and writes exactly the 512 bytes of
 *   `dst` or `v`; `dst` may be `src`.
 * - add_sub: dst[i] = src[i] + (a[i] − s[i]); add_sub2: dst[i] = src[i] + (a[i] − s0[i] − s1[i]);
 *   add_row: v[i] = v[i] + row[i]; sub_row: v[i] = v[i] − row[i]; each result saturated to the
 *   int16 range. The reference wraps instead (`wrapping_add`, `wrapping_sub`): the two agree
 *   wherever a result is within the int16 range, which every sum of P4-B's is (below).
 *
 * The caller (src/ffi/pie.rs) checks the alignments: the PIE's 128-bit loads and stores clear an
 * address's low four bits (CFG.mis_ld and mis_st are 0, as at reset), so a misaligned pointer
 * would read and write the wrong bytes. gaiachess aligns every array it hands these kernels under
 * `embedded` (its #502).
 *
 * Why they equal the reference
 *
 * - `esp.vldext.s8.ip qu, qz, rs1, 16` loads 16 int8 and sign-extends them to int16, lanes 0–7
 *   into qu and 8–15 into qz (ESP32-P4 TRM v1.0, 4.7.2.293): the reference's `as i16`.
 * - `esp.vadd.s16` and `esp.vsub.s16` (and their `.ld.incp` and `.st.incp` forms) add or subtract
 *   each lane's int16 values exactly, then saturate the result to the int16 range (TRM 4.7.2.92,
 *   4.7.2.179 and following; GAS sets their sat bit). a − s ∈ [−255, 255] and a − s0 − s1 ∈
 *   [−383, 382] are exact, as the reference computes them in i16, left to right, as here; then the
 *   sum with `src` (or `v`) is the reference's `wrapping_add` (sub_row's difference its
 *   `wrapping_sub`) whenever it is within the int16 range, where neither saturation nor wrapping
 *   happens.
 * - P4-B's sums always are: an accumulator holds the feature transformer's bias and the rows of
 *   at most 32 pieces, and on the way from one board to the next (a move, a castling's two rows
 *   added before its two removed, a refresh from the Finny table, which removes then adds the
 *   pieces that differ kind by kind) at most 64 rows: |sum| ≤ |bias| + 64 · 128 = |bias| + 8 192,
 *   within the int16 range for biases within ±24 575 (gaiachess's n3200 network: −74 to 281).
 *   Beyond, where the reference's wrapped sums are meaningless, these saturate.
 * - (Each instruction has a sat bit: with it at 0, GAS's `trunc` operand, a lane keeps its low 16
 *   bits and wraps like the reference (TRM 4.4.4). esp-emu 1.6.0 does not run those forms, so
 *   the kernels keep GAS's default, which it runs and which ESP-DL uses.)
 * - Every lane is independent: the order of the lanes' work does not matter.
 *
 * The loops
 *
 * 16 elements a step, in a hardware loop of 16 steps (`esp.lp.setup`, no branch): the int8 rows'
 * 16 bytes in one load, the int16 arrays' 32 bytes in two. A load and a store ride on the
 * arithmetic where an instruction allows it (`.ld.incp`: the source's next 16 bytes loaded while
 * the rows are subtracted; `.st.incp`: the first 8 sums stored while the last 8 are made).
 * Instructions a step: add_sub 7, add_sub2 10, add_row and sub_row 6; with the set-up and the
 * return, 115, 163, 100 and 100 for 256 lanes (about 0.45, 0.64 and 0.39 an element).
 *
 * Registers: the PIE's address registers are x8–x15 and x24–x31 (a0–a5, s0–s1, s8–s11, t3–t6):
 * the pointers are a0–a4, the hardware loop's count t3. Only caller-saved registers, the PIE's
 * q0–q7 and the hardware loop 0 are used (no caller runs in a hardware loop: Rust's code has
 * none).
 */

    .section .text.femtochess_pie_gaia_rows, "ax", @progbits
    /* 32-bit instructions only, as in ESP-DL's kernels, so that the hardware loops' bodies and
     * ends are plain 4-byte instructions. */
    .option push
    .option norvc

/* add_sub: a0 dst, a1 src, a2 a, a3 s. */
    .global femtochess_pie_gaia_add_sub
    .type femtochess_pie_gaia_add_sub, @function
    .balign 4
femtochess_pie_gaia_add_sub:
    li t3, 16
    esp.lp.setup 0, t3, 1f
    esp.vldext.s8.ip q0, q1, a2, 16           /* a: lanes 0–7, 8–15 */
    esp.vldext.s8.ip q2, q3, a3, 16           /* s */
    esp.vsub.s16.ld.incp q4, a1, q0, q0, q2   /* q4 = src 0–7;  q0 = a − s, 0–7 */
    esp.vsub.s16.ld.incp q5, a1, q1, q1, q3   /* q5 = src 8–15; q1 = a − s, 8–15 */
    esp.vadd.s16 q4, q4, q0                   /* sums 0–7 */
    esp.vadd.s16.st.incp q4, a0, q5, q5, q1   /* dst 0–7 stored; sums 8–15 */
1:  esp.vst.128.ip q5, a0, 16                 /* dst 8–15 */
    ret
    .size femtochess_pie_gaia_add_sub, .-femtochess_pie_gaia_add_sub

/* add_sub2: a0 dst, a1 src, a2 a, a3 s0, a4 s1. */
    .global femtochess_pie_gaia_add_sub2
    .type femtochess_pie_gaia_add_sub2, @function
    .balign 4
femtochess_pie_gaia_add_sub2:
    li t3, 16
    esp.lp.setup 0, t3, 1f
    esp.vldext.s8.ip q0, q1, a2, 16           /* a */
    esp.vldext.s8.ip q2, q3, a3, 16           /* s0 */
    esp.vldext.s8.ip q4, q5, a4, 16           /* s1 */
    esp.vsub.s16 q0, q0, q2                   /* a − s0 */
    esp.vsub.s16 q1, q1, q3
    esp.vsub.s16.ld.incp q6, a1, q0, q0, q4   /* q6 = src 0–7;  q0 = a − s0 − s1 */
    esp.vsub.s16.ld.incp q7, a1, q1, q1, q5   /* q7 = src 8–15 */
    esp.vadd.s16 q6, q6, q0
    esp.vadd.s16.st.incp q6, a0, q7, q7, q1
1:  esp.vst.128.ip q7, a0, 16
    ret
    .size femtochess_pie_gaia_add_sub2, .-femtochess_pie_gaia_add_sub2

/* add_row: a0 v (written), a1 row; a2 v again (read). */
    .global femtochess_pie_gaia_add_row
    .type femtochess_pie_gaia_add_row, @function
    .balign 4
femtochess_pie_gaia_add_row:
    mv a2, a0
    li t3, 16
    esp.lp.setup 0, t3, 1f
    esp.vldext.s8.ip q0, q1, a1, 16           /* row */
    esp.vld.128.ip q2, a2, 16                 /* v 0–7 */
    esp.vld.128.ip q3, a2, 16                 /* v 8–15 */
    esp.vadd.s16 q2, q2, q0
    esp.vadd.s16.st.incp q2, a0, q3, q3, q1
1:  esp.vst.128.ip q3, a0, 16
    ret
    .size femtochess_pie_gaia_add_row, .-femtochess_pie_gaia_add_row

/* sub_row: a0 v (written), a1 row; a2 v again (read). */
    .global femtochess_pie_gaia_sub_row
    .type femtochess_pie_gaia_sub_row, @function
    .balign 4
femtochess_pie_gaia_sub_row:
    mv a2, a0
    li t3, 16
    esp.lp.setup 0, t3, 1f
    esp.vldext.s8.ip q0, q1, a1, 16
    esp.vld.128.ip q2, a2, 16
    esp.vld.128.ip q3, a2, 16
    esp.vsub.s16 q2, q2, q0                   /* v − row */
    esp.vsub.s16.st.incp q2, a0, q3, q3, q1
1:  esp.vst.128.ip q3, a0, 16
    ret
    .size femtochess_pie_gaia_sub_row, .-femtochess_pie_gaia_sub_row

    .option pop
