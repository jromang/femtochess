# LLVM and the 68k JIT on CoreP4X

## Physical board on 2026-12-20

The [four-machine diagnostic](llvm-68k.csv) ran on a 400 MHz P4.
Each cell gives guest seconds divided by wall seconds during search.
The [previous measurements](../../../../tools/vintage/rv32/corep4x/deadlines.csv) use the latest run for each
set, from three different diagnostic builds. Firmware layout and
run-to-run variation can affect these comparisons. This was one run
per opening on the new image.

| Set | Previous build | 1.Na3 before | After | 1.g4 before | After |
|---|---|---:|---:|---:|---:|
| V5 | deadline5 | 0.4785× | 0.4905× | 1.0733× | 1.1089× |
| V11 | deadline3 | 0.6822× | 0.7129× | 7.7498× | 8.2162× |
| V10 | deadline3 | 1.5875× | 1.6997× | 7.8435× | 8.0003× |
| Kasparov SPARC | deadline6c | 1.0003× | 1.0216× | 1.6602× | 1.6716× |

All eight replies and all 24 guest durations matched. The total wall
time for the eight searches fell from 47.271 to 45.791 seconds. On
1.Na3 the V5 still needs about 2.04× its measured throughput and V11
about 1.40×. SPARC finished with 212 ms to spare in a ten-second
search. It remains close to the limit. These openings do not establish
sustained speed for a complete game.

The diagnostic based on `6269fd3` occupied 10,951,264 bytes
(SHA-256 `b43944787f4b8fadb0486c0fedbf08d6c438f266d9f7d857af6bcffeca67d7d7`).
The regular game candidate passed image and bootloader compatibility
checks at 10,898,784 bytes
(SHA-256 `3ec06ae19af967b6d976d0c0644616a98da15140991bb1cb09c9976a97241c71`).
We verified the installed game before the test, restored that same
10,837,952-byte image and verified its flash digest. The game confirmed
startup at 77.325 s. The DGT board and Gaia were detected.

## What changed in the generated code

We profiled the 1.Na3 search under QEMU 11.1.3, disassembled the
frequently executed RV32 blocks and compared them with small
[C operations](../../../../tools/vintage/rv32/llvm-68k.c) compiled by Clang 23.1.5. The probes
assume that alignment and bounds have already been checked. The
firmware continues to generate its own code at runtime.

* Clang emits `lb` for a signed byte and `rev8` followed by `srai 16`
  for a signed big-endian word. The shared RV32 pass folds sign
  extensions into loads or shifts only if the intermediate value is
  dead and no independent label enters at the extension.
* For 68k memory-to-memory moves, the JIT copies the original bytes
  and converts only the value used to compute N and Z. It checks the
  destination before changing either address register. A MOVE.L that
  previously needed `lw, rev8, rev8, sw` can reduce to `lw, sw` when
  subsequent guest instructions overwrite the flags.
* A signed 12-bit literal can use ADDI and SLTIU. For a known increment
  the signed result decreases only on overflow, so SLT computes V.
  A decrement reverses the comparison. CMP preserves X. The fallback
  handles literals outside the range, including a subtraction of
  −2048 whose negation cannot be encoded.

One block in V11 ran 428,111 times in both profiles. It went from 39
to 28 instructions, including a changed block boundary at the end.
These are the instructions for the same byte increment inside it.
The next guest instruction overwrites N, Z, V and C. X remains live.

```asm
# Before                          # After
lbu    t2, 1694(t4)               lb     s0, 1694(t4)
li     ra, 1
sext.b s0, t2
sext.b ra, ra
add    t2, s0, ra                 addi   t2, s0, 1
sext.b a0, t2                     sext.b a0, t2
sltu   a4, a0, s0                 sltu   a3, a0, s0
mv     a3, a4
sb     t2, 1694(t4)               sb     t2, 1694(t4)
```

In the previous four-machine firmware (`deadline3`), LLVM generated a
128-byte stack frame for `Classic::run` and another 672 bytes for
`Linked::enter`. The latter saved ra and s0 through s11 on every call.
The V5 makes about 3.68 million calls during the 1.Na3 search in the
serial replay. Moving sampling and promotion out of line, inlining
the checked entry and separating display scans lets the normal path
use the original 128-byte frame alone. The tier selection, input checks
and 64-clock protocol still run. The firmware uses rustc nightly
2026-10-19 with LLVM 23.1.4.

## RV32 counts

The [phase counts](../llvm-68k.csv) give RV32 instructions per guest
second. Both builds use the same harness. The table shows millions
per guest second for search. The reference engine is from `e07fff9`.
QEMU runs the serial V5, while the physical board uses both cores.

| Set | 1.Na3 before | After | Reduction | 1.g4 before | After | Reduction |
|---|---:|---:|---:|---:|---:|---:|
| V4 | 63.399 | 62.805 | 0.94% | 192.485 | 192.397 | 0.05% |
| V5 | 316.500 | 298.816 | 5.59% | 302.908 | 285.231 | 5.84% |
| V10 | 132.289 | 129.039 | 2.46% | 28.208 | 28.140 | 0.24% |
| V11 | 330.327 | 321.237 | 2.75% | 30.094 | 30.055 | 0.13% |

## Validation

Checked RV32 replay compared 1,178,026,290 guest instructions with
the interpreters across both openings on the four hardware sets.
The opcode sweeps covered 33,814 MC68000 forms, 33,881 later 68k
forms, 55,979 H8, 46,949 H8S, 58,369 AVR and 6,324 SPARClite cases.
Additional 68040 checks exercise the signed literal limits, overflow,
X preservation, overlapping copies and rejected stores. All 84
release host test binaries passed, with 900 tests run and 25 ignored.

The full two-thread V5 run under QEMU returned 1...d5 after 1.Na3
with the same guest durations as the serial run. With instruction
replay enabled, the two-thread run reached the 300-second timeout
during input. The [short parallel test](../../../../tools/vintage/rv32/corep4x/tier2.md) with `NA3_MS=600`
completed and checked 4,617,649 instructions on the main CPU. Both
full V5 differential runs in the total above used the serial scheduler.

## Reproduction

Use the repository root with the private ROM directory in `ROM`.
The code log contains translated guest instructions. Keep it local.

```sh
tools=tools/vintage/rv32
work=$(mktemp -d)
clang -target riscv32 -march=rv32imafc_zba_zbb_zbs -mabi=ilp32f -O3 \
    -S "$tools/llvm-68k.c" -o "$work/reference.s"
mkdir "$work/ref"
git archive e07fff9 Cargo.toml Cargo.lock crates | tar -xf - -C "$work/ref"
BENCH_FEATURES=h8 bash "$tools/build.sh" "$work/base" "$work/ref"
BENCH_FEATURES=h8 bash "$tools/build.sh" "$work/final"
for build in base final; do
    for move in b1a3 g2g4; do
        python3 "$tools/run.py" "$work/$build" "$ROM" feagv11 feagv5 feagv10 feagv4 \
            --first-move "$move" > "$work/$build-$move.csv"
    done
    FIRST_MOVE=b1a3 qemu-riscv32 -d in_asm -D "$work/$build.asm" \
        "$work/$build/bench" feagv11 < "$ROM/feagv11.zip"
done
```

For the board, follow the [hardware procedure](../../../../tools/vintage/rv32/corep4x/README.md#reproduction)
with `FEMTOCHESS_BENCH_SETS="feagv5 osa_sparc feagv11 feagv10"`.
Use `llvm-nm -SnC` and `llvm-objdump -dC` on the unstripped board
ELF to inspect the Rust call path.
