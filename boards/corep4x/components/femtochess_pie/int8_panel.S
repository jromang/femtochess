/*
 * The int8 panel product on the ESP32-P4's PIE (#155): crates/nn's `int8::panel_reference` (the
 * `PanelKernel` contract), bit for bit, for Maia-3 in int8.
 *
 *     void femtochess_pie_panel_s8(const int8_t *x, const int8_t *panel, int32_t *sums,
 *                                  uint32_t rows, uint32_t blocks);
 *
 * - `x`: `rows` rows of `blocks` × 16 int8 values (a row's inputs, padded with zeros), back to
 *   back; 16-byte aligned.
 * - `panel`: `blocks` × 16 rows of 16 int8 weights: row k holds the weights from input k to the
 *   panel's 16 outputs (lane c, output c); 16-byte aligned.
 * - `sums`: `rows` × 16 int32, written: sums[r][c] = Σₖ x[r][k] · panel[k][c], the products added
 *   in increasing k, each sum saturated to the int32 range; 16-byte aligned.
 * - `blocks` ≥ 1 (`rows` or `blocks` 0: nothing is read nor written). Reads exactly
 *   rows × blocks × 16 bytes of `x` and blocks × 256 bytes of `panel` (never past their ends),
 *   writes exactly rows × 64 bytes of `sums`.
 *
 * The caller (src/ffi/pie.rs) checks the alignments and the lengths: the PIE's 128-bit loads and
 * stores clear an address's low four bits (CFG.mis_ld and mis_st are 0, as at reset), so a
 * misaligned pointer would read and write the wrong bytes.
 *
 * Why it equals the reference
 *
 * One row at a time, its 16 sums in the PIE's accumulator QACC: lane c is QACC_L[32c+31:32c] for
 * c < 8 and QACC_H[32(c−8)+31:32(c−8)] for c ≥ 8, a 32-bit lane per output for int8 operands
 * (ESP32-P4 TRM v1.0, 4.3.4.1).
 *
 * - `esp.zero.qacc` sets the 16 sums to 0.
 * - `esp.vsmulas.s8.qacc[.ld.incp] qw, qx, j` adds to every lane c the signed product
 *   qw[c] × qx[j] (8 × 8 bits, exact), then saturates the lane to [−2³¹, 2³¹ − 1] (TRM 4.7.2.59,
 *   4.7.2.60). GCC encodes these instructions with their `sat` bit set (bit 23 of the .ld.incp
 *   form, bit 20 of the other: see the disassembly), the saturating form the TRM's operation
 *   shows. With qw the panel's row k (lane c: the weight to output c) and qx[j] the row's input
 *   k = 16b + j (lane j of its block b), each instruction is one step k of the reference's
 *   `acc[c] = acc[c].saturating_add(x[k] · w[k][c])`, for the 16 outputs at once; the
 *   instructions run in increasing k, as the reference adds. Below 131 072 inputs no sum from 0
 *   reaches the saturation and the sums are exact, as the reference's exact path computes them.
 * - `esp.st.qacc.l.l/.l.h/.h.l/.h.h.128.ip` store QACC_L[127:0], QACC_L[255:128], QACC_H[127:0],
 *   QACC_H[255:128] (TRM 4.7.2.306 to 4.7.2.309): lanes 0–3, 4–7, 8–11, 12–15 as little-endian
 *   int32, the row's 64 bytes of sums in order.
 *
 * The loads
 *
 * The panel streams through two registers, q0 (its even rows) and q1 (its odd rows): the
 * instruction for row k multiplies the register holding row k and, in the same instruction
 * (`.ld.incp`), loads row k + 2 into it and moves the pointer on 16 bytes, so that each row is
 * loaded two instructions before it is used (ESP-DL's pattern in its attention kernel). The last
 * two rows of a row's pass use the form without a load: nothing is read past the panel. A block's
 * 16 inputs sit in q2 or q3, in turn: the next block's are loaded into the other register in the
 * middle of the block, eight instructions before their first use; the last block loads none, so
 * nothing is read past the row. The blocks go two at a time in a hardware loop (`esp.lp.setup`,
 * no branch), the q2 block then the q3 one; an odd block left over before the last runs after it.
 *
 * Instructions: per row and panel, `blocks` × 17 − 1 (16 multiply-accumulates of 16 lanes, and
 * the next block's inputs loaded but for the last block) and 14 or 15 more (the zeroing, three
 * loads ahead of the first multiply-accumulate, the hardware loop's set-up and branches, the four
 * stores, the row's count): at 256 inputs, 286 instructions for 4096 multiply-accumulates, 1.12
 * per 16.
 */

    .section .text.femtochess_pie_panel_s8, "ax", @progbits
    /* 32-bit instructions only, as in ESP-DL's kernels, so that the hardware loop's body and its
     * end are plain 4-byte instructions (and the alignment needs no 2-byte padding). */
    .option push
    .option norvc
    .global femtochess_pie_panel_s8
    .type femtochess_pie_panel_s8, @function
    .balign 4

/* Registers (the PIE's address registers are x8–x15 and x24–x31: a0–a5, s0–s1, s8–s11, t3–t6).
 *   a0  the inputs, row after row (rows are back to back: the end of one is the next's start)
 *   a1  the panel's start
 *   a2  the sums, 64 bytes a row
 *   a3  the rows left
 *   a4  the blocks of a row
 *   a5  the panel's next row to load, from a1 at each row
 *   t3  the pairs of blocks before the last one, (blocks − 1) / 2: the hardware loop's count
 *   t4  whether one block is left over before the last one, (blocks − 1) % 2
 *   q0, q1  the panel's rows, even and odd
 *   q2, q3  a block's 16 inputs, in turn
 */

/* Multiply-accumulate j of a block whose inputs are in \qx, loading the panel's row two ahead:
 * even j in q0, odd j in q1 (a block's 16 rows start on an even row). */
.macro mac qx, j
    .if (\j & 1) == 0
        esp.vsmulas.s8.qacc.ld.incp q0, a5, q0, \qx, \j
    .else
        esp.vsmulas.s8.qacc.ld.incp q1, a5, q1, \qx, \j
    .endif
.endm

/* A block that is not the row's last: its 16 multiply-accumulates with their loads, and the next
 * block's inputs into \qn after the eighth. Its last instruction is written by the caller (it
 * carries the hardware loop's end label). */
.macro block_head qx, qn
    .irp j, 0, 1, 2, 3, 4, 5, 6, 7
        mac \qx, \j
    .endr
    esp.vld.128.ip \qn, a0, 16
    .irp j, 8, 9, 10, 11, 12, 13, 14
        mac \qx, \j
    .endr
.endm

/* The row's last block: no inputs loaded, and its last two rows multiplied without a load. */
.macro block_last qx
    .irp j, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13
        mac \qx, \j
    .endr
    esp.vsmulas.s8.qacc q0, \qx, 14
    esp.vsmulas.s8.qacc q1, \qx, 15
.endm

femtochess_pie_panel_s8:
    beqz a3, .Ldone
    beqz a4, .Ldone
    addi t3, a4, -1
    andi t4, t3, 1
    srli t3, t3, 1

.Lrow:
    esp.zero.qacc
    mv a5, a1
    esp.vld.128.ip q2, a0, 16           /* the row's first block of inputs */
    esp.vld.128.ip q0, a5, 16           /* the panel's rows 0 and 1 */
    esp.vld.128.ip q1, a5, 16
    beqz t3, .Lpairs_done
    esp.lp.setup 0, t3, .Lpair_end      /* the next instruction to .Lpair_end, t3 times */
    block_head q2, q3
    esp.vsmulas.s8.qacc.ld.incp q1, a5, q1, q2, 15
    block_head q3, q2
.Lpair_end:
    esp.vsmulas.s8.qacc.ld.incp q1, a5, q1, q3, 15
.Lpairs_done:
    beqz t4, .Llast_in_q2
    block_head q2, q3                   /* the odd block left over, then the last one */
    esp.vsmulas.s8.qacc.ld.incp q1, a5, q1, q2, 15
    block_last q3
    j .Lstore
.Llast_in_q2:
    block_last q2
.Lstore:
    esp.st.qacc.l.l.128.ip a2, 16       /* lanes 0–3 */
    esp.st.qacc.l.h.128.ip a2, 16       /* lanes 4–7 */
    esp.st.qacc.h.l.128.ip a2, 16       /* lanes 8–11 */
    esp.st.qacc.h.h.128.ip a2, 16       /* lanes 12–15 */
    addi a3, a3, -1
    bnez a3, .Lrow
.Ldone:
    ret

    .option pop
    .size femtochess_pie_panel_s8, .-femtochess_pie_panel_s8
