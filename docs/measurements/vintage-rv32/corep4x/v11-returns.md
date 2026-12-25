# Guarded 68040 returns and jumps on CoreP4X

On 2026-12-21, Multi was fastest on each of the nine long searches
across three boots. Compared with Pairs, median search time dropped by
17.5 ms on 1.Na3, 28.6 ms on 1.c3 and 20.7 ms on 1.h3. On the short
1.g4 control the median increased by 1.7 ms. Multi is the next
experimental reference. Application defaults are unchanged.

The improvement is modest. To reach 1.20× on the three long searches,
Multi still needs to cut wall time by 11.6%, 12.1% and 13.7%
respectively. Fanout eliminated a further 731,311 dispatcher visits
on the full 1.Na3 run in QEMU but saved only 381,108 RV32 search
instructions. It increased instruction requests to L2 and was slower
than Multi on all nine long searches on the P4.

## Physical results

Each boot ran all four modes in the order shown. Every opening started
a fresh game in Fast mode at 400 MHz with 256 KiB L2 and the engine
stack in PSRAM. All [48 games and 144 phases](p4-229-returns.csv)
matched the reference replies and guest durations within one microsecond.
The table reports medians. L1 reads count instruction requests from
core 1 to L2. L2 reads count instruction requests to external memory.
Both percentages compare against Pairs. The complete call includes
startup, input and diagnostics.

| Move | Mode | Search (s) | Speed | Time change | L1 reads | Read change | L2 reads | Whole call (s) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1.Na3 | pairs | 6.8086 | 1.057× | — | 48,750,591 | — | 92,099 | 8.6143 |
| 1.Na3 | mono | 6.8017 | 1.059× | -0.10% | 50,919,001 | +4.45% | 93,052 | 8.6099 |
| 1.Na3 | multi | 6.7911 | 1.060× | -0.26% | 51,406,569 | +5.45% | 93,483 | 8.5907 |
| 1.Na3 | fanout | 6.8191 | 1.056× | +0.15% | 51,986,304 | +6.64% | 93,649 | 8.6201 |
| 1.c3 | pairs | 6.8551 | 1.050× | — | 50,329,928 | — | 90,928 | 8.6560 |
| 1.c3 | mono | 6.8463 | 1.052× | -0.13% | 52,992,407 | +5.29% | 87,029 | 8.6568 |
| 1.c3 | multi | 6.8265 | 1.055× | -0.42% | 53,026,332 | +5.36% | 89,576 | 8.6288 |
| 1.c3 | fanout | 6.8566 | 1.050× | +0.02% | 53,634,266 | +6.57% | 90,311 | 8.6596 |
| 1.h3 | pairs | 2.1453 | 1.025× | — | 14,494,913 | — | 36,805 | 4.0006 |
| 1.h3 | mono | 2.1387 | 1.029× | -0.31% | 15,218,314 | +4.99% | 35,731 | 4.0015 |
| 1.h3 | multi | 2.1246 | 1.035× | -0.97% | 15,251,634 | +5.22% | 34,997 | 3.9795 |
| 1.h3 | fanout | 2.1337 | 1.031× | -0.54% | 15,414,475 | +6.34% | 35,209 | 3.9942 |
| 1.g4 | pairs | 0.2277 | 9.663× | — | 742,744 | — | 2,998 | 1.7230 |
| 1.g4 | mono | 0.2286 | 9.625× | +0.40% | 737,491 | -0.71% | 2,987 | 1.7223 |
| 1.g4 | multi | 0.2293 | 9.594× | +0.73% | 748,968 | +0.84% | 3,033 | 1.7243 |
| 1.g4 | fanout | 0.2296 | 9.580× | +0.86% | 751,524 | +1.18% | 3,031 | 1.7281 |

The linked regions occupied 466,072, 466,328, 466,792 and 466,864 bytes
respectively. The fixed order and three boots limit the precision of
small differences. Multi increased instruction requests to L2 by
5.22% to 5.45% on the long searches despite a smaller dynamic RV32
instruction count. A useful next experiment is to move the code for
prediction misses out of the frequently executed blocks.

## How the links work

All three variants use the [Pairs](v11-bytes.md) layout, byte checks and
cycle budgets. Only the diagnostic builds expose these choices. During
translation, the ordered copy of a block can acquire a short list of
[relative destination offsets](../../../../crates/retro/src/jit68k/region/emit/returns.rs).
The translator still decodes the instruction from the current image.

* For RTS, check the guest stack and load the complete return address.
  Compare it in host byte order to each candidate address. On equality,
  advance A7 by four and jump to the ordinary entry for that guest PC.
* For JMP, compute the guest address as usual and compare its full
  offset from the region base. Nearby candidates can share the high
  bits of the constant. JSR still uses the original call sequence.
* Only even offsets in the current text can receive links. Every miss
  uses the original validation and dispatch. A rejected address leaves
  the stack unchanged. These shortcuts require a prepaid block. The
  destination still checks its own budget.

## Choosing the candidates

A local QEMU profile of the Baseline V11 search after 1.Na3 recorded
5,694,233 transfers via the indirect dispatcher. For each visit, count
the pair of RV32 translation blocks immediately before and after the
dispatcher. Map the source to the preceding native label, including an
exact match, and the destination to its exact label using the live
8,192-entry table. Only relative guest offsets enter the translator.

Among entries in the [ordered pass](../../../../tools/vintage/rv32/corep4x/v11-icache.md#training) with at
least 15,000 transfers, Mono selects the most frequent destination when
its share reaches 75%. Multi adds sites where the top three together
reach 85%, retaining targets above 10% at those sites. Fanout adds the
six most frequent destinations of the jump in the block at 0x0f14.
These choices cover 2,781,914, 4,090,338 and 4,794,962 transfers in the
training sample. The counts estimate opportunity. They include visits
that can take an unmodified fallback in the ordered build.

## RV32 measurements

All 160 QEMU games reproduced the replies and all three guest durations
from [the reference](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly. Dispatcher visits
count executions of the shared table lookup across the entire V11
1.Na3 run, including input and startup. Instruction counts cover search
only. Totals include all 20 legal first moves per machine.

| Mode | V11 1.Na3 visits | V11 1.Na3 instructions | V11 total | V10 total |
|---|---:|---:|---:|---:|
| pairs | 5,892,085 | 1,891,938,998 | 9,619,739,180 | 4,007,292,930 |
| mono | 3,238,483 | 1,874,234,096 | 9,537,567,641 | 3,981,012,423 |
| multi | 1,908,866 | 1,868,185,127 | 9,509,743,962 | 3,971,737,894 |
| fanout | 1,177,555 | 1,867,804,019 | 9,508,121,059 | 3,971,443,152 |

For the first moves, use the [phase counter procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model)
with V11_TRACES set to `pairs`, `mono`, `multi` and `fanout`.

All three new modes passed the checked opcode suite. Synthetic cases
exercise first and later candidates, misses, odd and out-of-range PCs,
stack alignment, the end of RAM and the clock boundary. A separate
host test checks that these instructions gain links while substituting
JSR at the same sites leaves the Pairs image unchanged.

On the four physical openings, QEMU checked 314,621 region calls and
798,756,353 guest instructions per mode against the interpreter for
both Multi and Fanout. Both runs matched.

Use the [checked build and state replay procedure](v11-bytes.md)
with the following mode lists.

* Run JIT_OPCODES for `mono`, `multi` and `fanout`.
* Compare `multi` and `fanout` against the interpreter for each of
  `b1a3`, `c2c3`, `h2h3` and `g2g4`.
* Compare `baseline`, `pairs`, `mono`, `multi` and `fanout` under
  each search table policy with the v11-state build.

All five modes produced identical moves and guest times within each
policy under QEMU. Cancellation occurred at poll 4,333. With the
shared table the V11 played 1...e6 initially, then 1...e5 on replay
and after cancellation. With isolation it repeated 1...e6. The second
moves after 2.d4 and 2.Nf3 matched the corresponding baseline too.
The physical measurements cover fresh first replies only.

## Board reproduction

Use the [board build procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#reproduction-on-the-board)
with `FEMTOCHESS_BENCH_TRACES=6`, 256 KiB L2, the V11 set and the
same four openings. Collect one complete log per boot.

```sh
python -B tools/vintage/rv32/cache_trials.py --returns \
  --out target/returns.csv target/corep4x-bench/returns-{1,2,3}.log
```

The measured diagnostic was 10,911,264 bytes with SHA-256
`3460d57c4a72e243e1f84e0ef6d64d8797cfeb9a7cf5032d91b67068625b33a6`.
