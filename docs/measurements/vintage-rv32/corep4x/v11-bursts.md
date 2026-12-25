# Vector copy loops on the Fidelity 68040

On 2026-12-22 we compared four JIT modes on a 400 MHz CoreP4X
with 256 KiB L2. Each of three boots ran LongCounted, Stream, Burst
and CompactBurst in that order. Each V11 game started fresh in Fast mode at
the default level. The [capture](p4-229-bursts.csv) contains 48 first
replies and 144 phases. Every reply matched the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv)
and every emulated phase duration was within one microsecond of it.

## Physical measurements

Medians across three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs LongCounted | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | LongCounted | 6.5378 | 1.101× | — | 46,509,987 | 8.3770 |
| 1.Na3 | Stream | 6.4590 | 1.115× | -1.21% | 46,356,635 | 8.2838 |
| 1.Na3 | Burst | 6.4624 | 1.114× | -1.15% | 46,360,369 | 8.2790 |
| 1.Na3 | CompactBurst | 6.4857 | 1.110× | -0.80% | 46,757,192 | 8.3106 |
| 1.c3 | LongCounted | 6.5528 | 1.099× | — | 47,322,175 | 8.3714 |
| 1.c3 | Stream | 6.4597 | 1.115× | -1.42% | 47,190,586 | 8.2762 |
| 1.c3 | Burst | 6.4681 | 1.113× | -1.29% | 47,191,389 | 8.2878 |
| 1.c3 | CompactBurst | 6.4973 | 1.108× | -0.85% | 47,816,064 | 8.3182 |
| 1.h3 | LongCounted | 2.0489 | 1.074× | — | 13,829,209 | 3.9392 |
| 1.h3 | Stream | 2.0345 | 1.081× | -0.70% | 13,799,738 | 3.9203 |
| 1.h3 | Burst | 2.0307 | 1.083× | -0.89% | 13,795,612 | 3.9111 |
| 1.h3 | CompactBurst | 2.0331 | 1.082× | -0.77% | 13,922,123 | 3.9183 |
| 1.g4 | LongCounted | 0.2305 | 9.543× | — | 794,461 | 1.7675 |
| 1.g4 | Stream | 0.2319 | 9.489× | +0.57% | 787,594 | 1.7590 |
| 1.g4 | Burst | 0.2327 | 9.455× | +0.93% | 785,555 | 1.7598 |
| 1.g4 | CompactBurst | 0.2332 | 9.435× | +1.15% | 782,665 | 1.7609 |

**Stream became the baseline for [instruction scheduling](v11-schedule.md).**
It beat LongCounted on all
nine long searches, saving 78.8 ms after 1.Na3, 93.2 ms after 1.c3
and 14.4 ms after 1.h3 at the median. On 1.g4 the median search took
1.3 ms longer and the median total time fell by 8.5 ms. Other RV32
targets retain LongCounted.

Burst saved another 3.8 ms over Stream after 1.h3. Stream used a
single vector register and had the lowest sum of the three median
search times, 14.953 s against 14.961 s for Burst. This difference
is small relative to the variation between boots. The fixed order
of four modes across three boots also limits the precision of small
comparisons. The results describe first replies in the diagnostic
image. To reach 1.20× the V11 still needs a 7.1% reduction in search
time after 1.Na3 and 1.c3 and 9.9% after 1.h3.

## Shorter loops

[Unrolling the full 256-byte transfer](v11-memory.md) increased
instruction traffic on the P4. This experiment keeps the same bounds,
alignment, overlap and clock checks. Only the counted loop of four
iterations with 16 postincrementing longword moves per iteration
changes. Other shapes keep the LongCounted code.

Each new mode emits a loop of two 128-byte transfers. The scalar
fallback copies four words per iteration, preserving guest order.
The JIT still accounts for the original 69 guest instructions and
804 clocks. It reads the final source word before the first vector
load to set N and Z.

* **Stream** alternates loads and stores through q0.
* **Burst** loads q0 through q3 before storing those registers in
  order. The P4 transfers 64 bytes per group, two groups per iteration.
* **CompactBurst** performs the same operations as Burst. It adjusts
  both host pointers before the alignment and overlap checks. Stream
  and Burst move the adjustments into each branch. The common bias
  cancels in the distance check and is a multiple of 16.

A host test inspects the actual register encodings and compressed
block sizes for a synthetic copy. Stream and Burst occupy exactly
the same number of bytes as LongCounted. CompactBurst saves eight
bytes and executes the same number of pointer adjustments. Only
the P4 executes the vector instructions.

## Validation

Each boot ran all three new modes against a word-by-word reference
before the first game. Each mode passed 13 cases checking the full
RAM bank, registers, PC, cycle balance and condition codes. These
include overlapping, adjacent and unaligned spans and both sides of
the final clock guard.

All 160 QEMU games matched the reference reply and emulated phase
durations. These totals count RV32 instructions over all 20 opening
searches per machine. QEMU represents all three vector loops with
scalar operations, so Stream and Burst have identical totals.

| Set | LongCounted | Stream | Burst | CompactBurst |
|---|---:|---:|---:|---:|
| V11 | 9,187,523,454 | 9,190,256,813 | 9,190,256,813 | 9,190,251,738 |
| V10 | 3,856,507,387 | 3,857,398,287 | 3,857,398,287 | 3,857,398,167 |

All three modes passed the checked opcode suite under QEMU, each
covering 148,590 guest instructions across 137,301 region calls. We
also checked Stream and Burst against the interpreter on the four
hardware openings. Each matched across 314,424 region calls covering
798,756,550 guest instructions. A final run of all 40 games with the
non-P4 default retained the expected replies and phase durations.

The normal application image grew by 2,192 bytes to 11,161,024 bytes.
The new mode is enabled only on the ESP32-P4 build. The Fidelity fast
RAM allocation includes 15 bytes of padding to align the guest window
independently in each snapshot. We installed the normal image and
confirmed that FemtoChess 0.2.2 reached the first screen. Internal
RAM stayed at 33 KiB free through the next report 60 seconds later.

## Reproduction

Follow the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=13`. Check for `P4COPY verified` before the
first measurement on each boot. Keep the serial logs private.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --bursts \
  --out target/bursts.csv target/burst229/mem-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `longcounted`, `stream`, `burst` and `compactburst` in
turn. Use `JIT_OPCODES=1` with the checked build. QEMU models each 16-byte transfer
with scalar instructions. Only the CoreP4X executes Xespv.
