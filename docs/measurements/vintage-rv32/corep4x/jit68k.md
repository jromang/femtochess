# 68k JIT measurements on CoreP4X

This follow-up to the [full run](../../../../tools/vintage/rv32/corep4x/README.md) covers the 19 sets that
published linked 68k regions during that run. It uses the same CoreP4X,
clock, SD card, default levels and opening moves. The reference is
[the original CSV](../../../../tools/vintage/rv32/corep4x/vintage.csv) from 2026-12-19. The development build
uses 727e37c plus the local startup, timing and JIT changes. Its
10,936,304-byte diagnostic application has SHA-256
`60b37392d13cbd2713e361aaa5b4cb3011631ba7122de3d67ae4a0ecc36c80fc`.

## What changed

- The compiler can keep register-indirect calls, PC-relative address
  pushes, data-register exchanges, test-and-set and immediate long
  rotates in native code. Nearby conditional branches now reach their
  targets directly. A final RV32C pass shortens common instructions
  and updates branch, jump and dispatch table offsets.
- The tournament machines can access the 2 or 8 MiB secondary RAM
  through a guarded window. The caller supplies the mapping on every
  entry. An absent, mirrored, overlapping or incompatible bank falls
  back to the bus. A split long write checks both halves before it
  modifies either. Scatter stores invalidate cached text.
- The first KiB beyond the polling page contains both polling and
  search code. A known region can resume there when no polling trace
  is active. Always compiling that range made London, Vancouver and
  the Berlin prototype slower during input and book replies. The
  separate policy for initial discovery keeps the polling loop fast.

[LLVM code layout](https://llvm.org/doxygen/CodeLayout_8cpp_source.html)
and [QEMU block chaining](https://www.qemu.org/docs/master/devel/tcg.html)
informed the focus on instruction locality and avoiding interpreter
round trips. [Amiberry](https://github.com/BlitterStudio/amiberry/wiki/GUI-CPU)
describes the tradeoff between direct and indirect memory accesses.
[Box64](https://box86.org/2024/07/revisiting-the-dynarec/) also uses
backward flag analysis. This compiler keeps the existing flag recovery
on side exits. No external runtime or compiler is needed on the device.

## Verification

The [RV32 comparison](jit68k-rv32.csv) reports host instructions per
guest second on Linux under QEMU, using the `sparc` feature set of the
RV32 harness. All 38 replies matched. On Portorose after 1.Na3 the
search dropped from 201.95 to 79.01 million instructions per guest
second. The extra code generation pass increases the cost of startup.
Use the hardware measurements below for actual speed.

The differential sweep tried all 65,536 first words. 33,423 ran
natively. Additional tests exercise calls through registers, failed
stack checks, text protection, secondary bank boundaries and
word-aligned long writes. The compressed code is checked against the
same interpreter as uncompressed code.

On Fidelity V11 after 1.Na3, replaying 7.5 guest seconds checked
345,450,001 instructions across 245,641 region calls against the
interpreter. The separate short traces covered 7,246,541 loop iterations.

## Hardware results

In the [new measurements](../../../../tools/vintage/rv32/corep4x/jit68k.csv), 18 of 19 ROM sets sustained
real time on both replies, up from 13. Sixteen reached 1.20× on both,
up from ten. All 38 replies and all 114 guest phase durations matched
the original CSV. Each opening was measured once per build. Small
changes may reflect run-to-run variation.

| Set | Slower search before | Slower search after | Speedup |
|---|---:|---:|---:|
| Portorose 68030 | 0.348× | 1.655× | 4.76× |
| TM Berlin prototype | 0.814× | 1.258× | 1.54× |
| TM Lyon 50 MHz | 0.834× | 1.270× | 1.52× |
| TM London 50 MHz | 0.832× | 1.127× | 1.35× |
| TM Vancouver 50 MHz | 0.856× | 1.174× | 1.37× |
| Fidelity Elite Avant Garde V11 | 0.591× | 0.645× | 1.09× |

Portorose took 7.370 seconds to answer 1.Na3, down from 35.104.
Its cold boot increased from 0.778 to 0.885 seconds. The linked
region shrank from 926,732 to 820,748 bytes. Berlin Professional
(`berlinp`) had a small drop in its slower search from 4.006× to 3.955×.

Substituting these 19 results into the original 413-set campaign
gives 403 sets at 1× and 383 at 1.20× for both searches. The other
394 results come from the earlier build. This pass targets the
68020–68040 region compiler. The dual 68000 V5 and SPARClite use
different execution paths.

## Portorose game

All 12 black replies in the [continuous game](port32t-game.csv) and
their emulated search times matched the reference RV32 build at
727e37c to the nearest microsecond. White castled on move 5. From that
move through move 12, the ratio of total guest search time to wall
time was **1.48×**. The slowest search was **1.32×** after 10.h3.
The full game including the first four faster replies averaged 1.61×.
These are search-only ratios at the default level for this line.

## Reproduction

Use the [board measurement procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction) with
these environment variables set before compiling the diagnostic build.

```sh
export FEMTOCHESS_BENCH_SETS="port32t lyon32t8 berl32t8p lyon32t lond32t8 van32t8 van32t lond32t feagv11 feagv10 feagv7 berlinpl fdes2325 berlinp feagv7a feagv7b feagv7c fex68km4 fex68km4a"
export FEMTOCHESS_BENCH_LINE="port32t e2e4 g1f3 f1c4 d2d3 e1g1 b1c3 c1e3 d1d2 a2a3 h2h3 a1e1 b2b3"
```

The optional line starts a fresh game after both opening measurements.
Only White's moves are supplied. The emulator chooses Black's moves and
keeps the game history. Decode the captured serial log with the same
two variables set.

```sh
python3 tools/vintage/rv32/board.py --out "$OUT" \
    --sets "$FEMTOCHESS_BENCH_SETS" --line "$FEMTOCHESS_BENCH_LINE" "$OUT/test.log"
```

The resulting `vintage.csv` covers the filtered run. Keep it separate
from the full reference. The file `line.csv` records the successive
searches during the game.
