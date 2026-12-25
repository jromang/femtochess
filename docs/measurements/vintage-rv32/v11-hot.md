# Fidelity V11 hot paths on RV32, 2026-12-20

The reference is the local [V5 primary build](primary.md) on top of
`39b76c5`. The [paired results](../../../tools/vintage/rv32/fidelity-hot.csv) include all 62 cases from
[the previous run](fidelity-primary.csv). Their 186 reference counts
match that run's final counts exactly.
QEMU counts host instructions. The speed ratios below come from running
the firmware under esp-emu. The CoreP4X was disconnected.

## What changed on 1.Na3

Each row includes all previous changes. The V11 replied 1...e6 after
7.200000134 guest seconds in every run.

| Build | RV32 instructions during search | Reduction from preceding row |
|---|---:|---:|
| V5 primary reference | 2,172,768,702 | — |
| Strided AND.W loop | 2,103,516,984 | 69,251,718 |
| Zbs and 32-bit NEG / NOT | 2,085,077,803 | 18,439,181 |
| Unrolled display writes | 2,054,375,640 | 30,702,163 |
| Resume the JIT after the ROM probe | 2,042,490,317 | 11,885,323 |

* The counted loop masks one word per entry, leaving the other bytes
  intact. It requires an invariant mask, an even stride, a linear RAM
  window and enough clocks for whole iterations. A write that could
  change the loop body falls back to the interpreter.
* BEXT reads the original bit before BSET, BCLR or BINV changes it.
  The register index wraps at 32 bits and the byte index at eight.
  NEG.L and NOT.L on data registers add 16 native opcode forms on
  later CPUs.
* Two display sequences now check their full instruction stream,
  output port and final instruction start time before any output.
  Each device write still sees its original address, width, value
  and clock. The tests compare all 256 selector inputs with stepping.
* After a long ROM excursion, one retry can use the existing 68040
  translation if the probe returned to unchanged RAM. It retains
  elapsed clocks and the original deadline.

For the whole scenario, including boot and input, the 16 KiB region
went from 106,463 entries to 54,022. Entries that executed no native
instructions fell from 42,050 to 7,713. The indirect jump table still
runs about 5.69 million times during search. Its five instructions
account for about 1.4% of the remaining work.

## Opening comparisons

The change is computed from summed search instructions across all
20 legal first moves per machine. All 260 replies and 780 guest phase
durations matched. The two-thread V5 check also matched on all 20 moves.
The counts in the CSV use serial execution so scheduling differences
cannot change spin-wait costs.

| Set | Lower cost | Before | After | Change |
|---|---:|---:|---:|---:|
| feagv10 | 20/20 | 4,848,530,892 | 4,241,235,986 | −12.525% |
| feagv7 | 6/20 | 3,913,081,031 | 3,477,680,236 | −11.127% |
| feagv11 | 20/20 | 10,883,841,414 | 10,322,679,211 | −5.156% |
| fex68km4 | 10/20 | 8,631,507,931 | 8,615,539,158 | −0.185% |
| feagv4 | 20/20 | 10,166,573,009 | 10,162,710,933 | −0.038% |
| feagv4a | 20/20 | 10,165,473,609 | 10,161,723,721 | −0.037% |
| feagv4b | 20/20 | 10,158,581,117 | 10,154,895,154 | −0.036% |
| feagv5 | 6/20 | 16,974,643,898 | 16,971,951,154 | −0.016% |
| port32t | 6/20 | 4,803,700,473 | 4,803,460,494 | −0.005% |
| lyon32t8 | 6/20 | 6,182,005,037 | 6,181,717,745 | −0.005% |
| berl32t8p | 5/20 | 6,964,010,763 | 6,965,546,817 | +0.022% |
| lond32t8 | 8/20 | 6,285,348,680 | 6,290,375,503 | +0.080% |
| van32t8 | 5/20 | 6,835,236,952 | 6,841,501,370 | +0.092% |

All 20 V11 searches improved, from 2.37% on 1.h4 to 6.00% on 1.Na3.
Boot fell 2.09% and move entry fell 43.34%. On V7 six searches gained
11.86–28.46% while the other 14 cost up to 0.30% more. On the three
sets with a higher aggregate cost, 1.e4 produced the same counts
of native entries, early returns and interpreter steps at region exits
in both builds. For van32t8 on 1.e4 the RV32 profile shows one
extra stack load in a block executed 328,897 times. This accounts for
two thirds of the 494,792 extra instructions on that move. We have
not isolated the remaining differences.

## Correctness

Interpreter replay on 1.Na3 and 1.g4 checked 344,210,142 instructions
on V11, 126,824,111 on V10 and 52,509,641 on V7. The parallel 600 ms
V5 run checked 4,628,193 instructions on the reporting thread. The
opcode sweep covered 33,814 classic and 33,897 later native forms.
Additional cases exercise register aliasing, wraparound, NEG.L overflow,
device access, code overlap and resumption with elapsed clocks.

## Firmware in esp-emu 1.6

Both games ran on two simulated cores with radio off. After 2.d4 the
test took back the move, played 2.Nf3 and checked the saved game on
the card. The V11 played e6, Nf6 and Nf6. The V5 played d5, e6 and e6.

| Machine | Move | Before | After | Simulated speed after |
|---|---|---:|---:|---:|
| V11 | 1.Na3 | 5.418 s | 5.105 s | 1.41× |
| V11 | 2.d4 | 6.145 s | 5.836 s | 1.41× |
| V11 | 2.Nf3 | 5.352 s | 5.061 s | 1.42× |
| V5 | 1.Na3 | 2.015 s | 2.013 s | 3.83× |
| V5 | 2.d4 | 1.973 s | 1.972 s | 3.78× |
| V5 | 2.Nf3 | 1.315 s | 1.313 s | 4.15× |

The three V11 searches took 16.002 s in total, down 5.40% from
16.915 s. The V5 total changed from 5.303 s to 5.298 s, within
the variation between runs. The production image grew by 2,672
bytes to 11,027,264 bytes (66.25% of the application partition).

The [last physical measurement](corep4x/block-flow.md) on older
firmware was 0.7248× for V11 on 1.Na3. Repeat the same test on the
board to check real-time speed, cache behaviour and memory stalls.

## Reproduction

Use the [RV32 toolchain](../../../tools/vintage/rv32/README.md) and set `ROM` to the directory
containing the ROM archives. For an exact paired comparison, `REF`
points to the saved V5 primary benchmark directory. With only a new
build available, pass it as both arguments and compare its counts
with the archived CSV by set and move.

```sh
bench=tools/vintage/rv32
BENCH_FEATURES=h8 bash "$bench/build.sh" target/perf68
python3 "$bench/openings.py" "$REF" target/perf68 "$ROM" \
    feagv5 feagv11 feagv4 feagv10 feagv4a feagv4b feagv7 fex68km4 \
    port32t berl32t8p lyon32t8 lond32t8 van32t8 --check-v5 > target/fidelity-hot.csv
JIT_EXITS=1 FIRST_MOVE=b1a3 qemu-riscv32 target/perf68/bench feagv11 < "$ROM/feagv11.zip"
```

For replay and the firmware games, follow the [checked build and
esp-emu commands](fidelity.md#reproduction), including feagv7 in
the replay loop. The measured replay preceded a Clippy cleanup of
fixed-size slice iteration. The final build repeated the opcode sweep,
the opening campaign, the host tests and both esp-emu games.
