# Counted longword copies on the Fidelity 68040

On 2026-12-22 we compared four JIT modes on a 400 MHz CoreP4X
with 256 KiB L2. Each of three boots ran LongCounted, Packed, Paired
and Vector in that order. Each V11 game started fresh in Fast mode at
the default level. The [capture](p4-229-memory.csv) contains 48 first
replies and 144 phases. Every reply matched the [reference](../../../../tools/vintage/rv32/fidelity-exits.csv)
and every emulated phase duration was within one microsecond of it.

## Physical measurements

Medians across three boots. Speed covers the search alone. Total time
includes boot, input, search and diagnostic output. Reads count
[core 1 instruction requests to L2](v11-cache.md#what-the-counters-measure).

| Opening | Mode | Search (s) | Speed | Time vs LongCounted | Reads | Total (s) |
|---|---|---:|---:|---:|---:|---:|
| 1.Na3 | LongCounted | 6.5370 | 1.101× | — | 46,522,316 | 8.3690 |
| 1.Na3 | Packed | 6.5665 | 1.096× | +0.45% | 47,699,127 | 8.3915 |
| 1.Na3 | Paired | 6.6076 | 1.090× | +1.08% | 49,040,439 | 8.4323 |
| 1.Na3 | Vector | 6.5532 | 1.099× | +0.25% | 49,337,932 | 8.3852 |
| 1.c3 | LongCounted | 6.5609 | 1.097× | — | 47,331,060 | 8.3924 |
| 1.c3 | Packed | 6.5818 | 1.094× | +0.32% | 48,808,846 | 8.4055 |
| 1.c3 | Paired | 6.6143 | 1.089× | +0.81% | 49,984,964 | 8.4418 |
| 1.c3 | Vector | 6.5871 | 1.093× | +0.40% | 50,933,244 | 8.4159 |
| 1.h3 | LongCounted | 2.0543 | 1.071× | — | 13,833,695 | 3.9394 |
| 1.h3 | Packed | 2.0708 | 1.062× | +0.80% | 14,172,296 | 3.9627 |
| 1.h3 | Paired | 2.0704 | 1.063× | +0.78% | 14,560,248 | 3.9637 |
| 1.h3 | Vector | 2.0581 | 1.069× | +0.18% | 14,784,113 | 3.9467 |
| 1.g4 | LongCounted | 0.2289 | 9.612× | — | 747,619 | 1.7583 |
| 1.g4 | Packed | 0.2306 | 9.540× | +0.75% | 751,513 | 1.7645 |
| 1.g4 | Paired | 0.2312 | 9.516× | +1.01% | 769,454 | 1.7544 |
| 1.g4 | Vector | 0.2323 | 9.469× | +1.51% | 755,018 | 1.7641 |

LongCounted had the fastest median on all four openings. Unrolling
the full transfer with Xespv increased median search time by 0.18%
to 0.40% on the three long openings. Instruction reads from core 1
to L2 rose by 6.1% to 7.6%. To test whether the extra code affected
the result, we ran a [second experiment](v11-bursts.md) with a shorter
loop. All modes ran in a fixed order on three boots, so small
differences can include placement and timing noise.

## Copy strategies

With [LongCounted](v11-deadlines.md) under QEMU, one 256-byte copy
ran 300,662 times from power-on through the first V11 reply to 1.Na3.
The inner loop issued 38,484,736 RV32 word loads and stores in
1,202,648 iterations. Both guest pointers were 16-byte aligned each
time. That observation motivated the experiment. The translator
still checks the actual pointers on every transfer.

All four modes use the same guards and cycle accounting. The JIT
recognizes a MOVEQ followed by identical postincrementing MOVE.L
instructions and a DBRA back to the first move. It checks the entire
transfer before changing memory, including the executable bank boundary
and the clocks needed to start the final DBRA. The 256-byte example
needs 797 clocks to start and consumes 804. Entering inside the loop
still runs the ordinary translation.

* **LongCounted** copies each longword in guest order with a scalar
  load and store, looping over the MOVE.L body.
* **Packed** removes the RAM pointer bias once before the loop so
  the offsets fit compressed RV32C word loads and stores.
* **Paired** unrolls aligned copies, loading two words before storing
  either. This separates each load from its first use.
* **Vector** uses one ESP32-P4 Xespv load and one store per 16 bytes.
  Each advances its pointer by 16. The JIT reads the last source
  longword before the first transfer to set N and Z. The ESP toolchain
  assembles `esp.vld.128.ip q0,a5,16` and `esp.vst.128.ip q0,a3,16` to
  `0313809f` and `8312809f`. The P4 backend uses those encodings
  with the dense assignment of a5 and a3 to the host pointers.

The unrolled paths accept whole groups spanning 64 to 256 bytes.
They require both host addresses to be aligned to the group size,
including after a snapshot restore. Paired can safely handle
overlap because distinct aligned addresses differ by at least two words.
Vector checks that the two spans are disjoint before taking the fast
path. Other word-aligned copies use Packed. The scalar guards still
reject transfers outside RAM, text writes and partial budgets.

The first version allowed aligned overlaps and loaded the final
destination word immediately after the vector stores. It passed under
QEMU but failed the hardware check with N set instead of clear. We
excluded that image from the measurements. The revised path avoids
both kinds of read-after-write dependency. The test did not isolate
which dependency caused the discrepancy.

## Validation

At each boot the P4 ran a synthetic 68040 program before the games.
It compared the full RAM bank, guest registers, PC, cycle balance
and condition codes against a word-by-word reference on 13 inputs.
These covered both sides of the deadline, a zero final word, the
end of RAM, touching spans, aliasing in both directions and addresses
aligned to four or eight bytes only.

Under QEMU all 160 combinations of two machines, 20 legal first
moves and four modes gave exactly the expected reply and emulated
boot, input and search durations. The table counts RV32 instructions
across the 20 searches for each machine. QEMU models Vector with scalar
instructions, so the counts exclude the hardware savings.

| Set | LongCounted | Packed | Paired | Vector model |
|---|---:|---:|---:|---:|
| V11 | 9,187,523,454 | 9,190,199,020 | 9,172,933,092 | 9,178,297,022 |
| V10 | 3,856,507,387 | 3,857,394,989 | 3,851,634,298 | 3,853,409,522 |

Each new mode passed the checked opcode suite under QEMU, covering
148,590 guest instructions across 137,301 region calls.
For the four hardware openings the Vector model also matched the
interpreter on 314,424 region calls covering 798,756,550 guest
instructions. All 300,662 transfers in the 1.Na3 profile took the
disjoint fast path.

## Reproduction

Follow the [CoreP4X procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
`FEMTOCHESS_BENCH_SETS=feagv11`,
`FEMTOCHESS_BENCH_OPENINGS='b1a3 c2c3 h2h3 g2g4'` and
`FEMTOCHESS_BENCH_TRACES=12`. Check for `P4COPY verified` before the
first measurement on each boot. Keep the serial logs private.

```sh
python3 -B tools/vintage/rv32/cache_trials.py --memory \
  --out target/memory.csv target/blit229/mem-{1,2,3}.log
```

For the [RV32 runs](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model),
set `V11_TRACES` to `longcounted`, `packed`, `paired` and `vector` in
turn. Use `JIT_OPCODES=1` with the checked build. On QEMU, Vector uses
four scalar loads followed by four scalar stores per group. Only the
CoreP4X executes the Xespv pair.
