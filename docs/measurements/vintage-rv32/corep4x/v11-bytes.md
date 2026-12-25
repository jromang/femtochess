# Indexed byte reads on CoreP4X

On 2026-12-21, Pairs improved search time over Reuse on all nine long
searches across three boots. The median reductions were 82.5 ms on
1.Na3, 101.8 ms on 1.c3 and 27.8 ms on 1.h3. On 1.g4 the median
increased by 4.8 ms for search and 10.9 ms for the complete call.

Use Pairs as the next experimental reference. It had the lowest median
search time on both 7.2 s openings. Fused saved a further 0.7 ms on
1.h3, within the variation across boots. It executed fewer instructions
in QEMU but generated more instruction requests to L2 than Pairs on
all three long searches. Reaching 1.20× still requires reductions of
12.0%, 12.4% and 14.3% in Pairs search time respectively. These
measurements cover first replies in Fast mode. Application defaults
are unchanged.

## Physical results

Each boot ran all four modes in the order shown, starting a fresh
game per opening. The P4 ran at 400 MHz with 256 KiB L2. All
[48 games and 144 phases](p4-229-bytes.csv) matched the reference
replies and guest durations within one microsecond. The table shows
medians. L1 reads count instruction requests from core 1 to L2.
L2 reads count instruction requests to external memory. The two
percentages compare search time and L1 reads with Reuse. The complete
call includes startup, input and diagnostic output.

| Move | Mode | Search (s) | Speed | Time change | L1 reads | Read change | L2 reads | Whole call (s) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1.Na3 | Reuse | 6.8991 | 1.044× | — | 50,504,579 | — | 91,480 | 8.7005 |
| 1.Na3 | Pairs | 6.8166 | 1.056× | -1.20% | 48,871,372 | -3.23% | 93,318 | 8.6276 |
| 1.Na3 | Delayed | 6.8991 | 1.044× | 0.00% | 50,560,217 | +0.11% | 94,159 | 8.7111 |
| 1.Na3 | Fused | 6.8177 | 1.056× | -1.18% | 49,554,935 | -1.88% | 94,853 | 8.6326 |
| 1.c3 | Reuse | 6.9500 | 1.036× | — | 52,375,116 | — | 89,007 | 8.7516 |
| 1.c3 | Pairs | 6.8482 | 1.051× | -1.46% | 50,478,723 | -3.62% | 89,165 | 8.6607 |
| 1.c3 | Delayed | 6.9359 | 1.038× | -0.20% | 52,225,084 | -0.29% | 91,471 | 8.7471 |
| 1.c3 | Fused | 6.8547 | 1.050× | -1.37% | 51,052,971 | -2.52% | 90,313 | 8.6533 |
| 1.h3 | Reuse | 2.1675 | 1.015× | — | 15,044,956 | — | 35,964 | 4.0316 |
| 1.h3 | Pairs | 2.1397 | 1.028× | -1.28% | 14,531,732 | -3.41% | 35,815 | 4.0102 |
| 1.h3 | Delayed | 2.1594 | 1.019× | -0.37% | 15,048,464 | +0.02% | 35,691 | 4.0314 |
| 1.h3 | Fused | 2.1391 | 1.028× | -1.31% | 14,705,853 | -2.25% | 36,022 | 3.9986 |
| 1.g4 | Reuse | 0.2264 | 9.719× | — | 765,407 | — | 2,977 | 1.7209 |
| 1.g4 | Pairs | 0.2311 | 9.518× | +2.12% | 762,610 | -0.37% | 3,013 | 1.7318 |
| 1.g4 | Delayed | 0.2307 | 9.535× | +1.93% | 762,798 | -0.34% | 3,052 | 1.7346 |
| 1.g4 | Fused | 0.2297 | 9.576× | +1.49% | 760,178 | -0.68% | 3,044 | 1.7401 |

The linked regions occupied 466,352, 466,072, 466,420 and 466,108
bytes respectively. The fixed order and three boots limit the
precision of small comparisons.

## Translator changes

The three variants extend [Reuse](v11-budget.md) with its 75% threshold
and 128-clock limit. Only the diagnostic builds expose these choices.
The compiler reads the instructions from the loaded program. Both
passes stop at internal control flow and run before RV32C relaxation.

* Pairs recognizes two indexed byte tests or moves using the same address
  register and signed word index. If the second offset is higher by
  `gap`, the first unsigned check uses `LIMIT - gap`. Both reads must fit
  in primary RAM. A miss returns to the interpreter before the first
  read, including for possible ROM references. A write to the index,
  base or temporary pointer between the reads invalidates the match.
  A branch between the two loads can still skip the second one.
* Delayed removes a mask and OR that write the low byte of a data
  register when a later mask discards that byte before it is read.
  If a guard fails in between, its exit reconstructs the register
  before restoring flags. The value must still be available at the
  guard. A ROM retry that rejoins the path bypasses this restoration.
* Fused applies both passes to the same paths.

## QEMU

All 160 replies and all three guest durations per game matched
[fidelity-exits.csv](../../../../tools/vintage/rv32/fidelity-exits.csv) exactly. These RV32 search
instruction counts cover all 20 legal first moves per machine.

| Mode | V11 1.Na3 | V11 total | V10 total |
|---|---:|---:|---:|
| Reuse | 1,908,227,838 | 9,696,222,626 | 4,033,255,619 |
| Pairs | 1,891,938,998 | 9,619,739,180 | 4,007,292,930 |
| Delayed | 1,901,029,560 | 9,662,545,842 | 4,021,821,039 |
| Fused | 1,884,740,695 | 9,586,061,843 | 3,995,857,630 |

For the first-move comparison, use the [phase counter procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md#rv32-checks-and-cache-model)
with V11_TRACES set to `reuse`, `pairs`, `delayed` and `fused`.
Run the checked opcode suite under each new mode. The added cases
cover both branches of a byte load, a negative word index and 37
clock budgets at each of three addresses. The last two addresses
put the second byte at the end of RAM and one byte past it.

All three new modes passed the checked opcode suite. Pairs and Fused
each matched the interpreter across 314,621 region calls and
798,756,353 guest instructions on the four board openings.

```sh
d=target/rv32-bytes-check
BENCH_FEATURES=h8-check bash tools/vintage/rv32/build.sh "$d"
for mode in pairs delayed fused; do
    V11_TRACES=$mode JIT_OPCODES=1 qemu-riscv32 "$d/bench"
done
for mode in pairs fused; do
    for move in b1a3 c2c3 h2h3 g2g4; do
        V11_TRACES=$mode FIRST_MOVE=$move qemu-riscv32 "$d/bench" feagv11 < rom/feagv11.zip
    done
done
```

## Cancellation and takeback

The `v11-state` bench asks the V11 for an answer to 1.Na3. Repeating
the position uses the post-input snapshot. Count stop polls on the
repeat, interrupt another search at half that count, then request the
reply again. Play 2.d4, take it back and replace it with 2.Nf3.

The default machine can retain the hash table across searches.
Compare complete transcripts against Baseline with the same table
policy. The second test isolates the table before each search and
also requires that the first reply survive replay and cancellation.
Use separate builds because the isolation switch is a compile-time
setting.

All five modes produced identical moves and guest times within each
policy. Cancellation occurred at poll 4,333. With the shared table,
the original answer was 1...e6, followed by 1...e5 on replay and
after cancellation. The V11 answered 2.d4 with 2...exd4 and 2.Nf3
with 2...e4. With isolation, the V11 consistently played 1...e6
and answered both second moves with 2...Nf6. These are QEMU tests.
The physical trials cover fresh first moves only.

```sh
set -eu
for policy in 0 1; do
    d=target/rv32-state-$policy
    FEMTOCHESS_BENCH_REPLAY=$policy BENCH_FEATURES=v11-state \
      bash tools/vintage/rv32/build.sh "$d"
    for mode in baseline reuse pairs delayed fused; do
        V11_TRACES=$mode qemu-riscv32 "$d/bench" feagv11 < rom/feagv11.zip \
          > "$d/$mode.txt"
        diff -u "$d/baseline.txt" "$d/$mode.txt"
    done
done
```

## Board reproduction

Use the [board setup and build command](../../../../tools/vintage/rv32/corep4x/v11-icache.md#reproduction-on-the-board)
with `FEMTOCHESS_BENCH_TRACES=5`. Keep the 256 KiB L2 setting,
the PSRAM engine stack, the V11 set and the same four openings.

```sh
python -B tools/vintage/rv32/cache_trials.py --bytes \
  --out target/bytes.csv target/corep4x-bench/hot-{1,2,3}.log
```

The measured diagnostic was 10,910,544 bytes with SHA-256
`d22b5da55193059394093920f7f3d5fef479c227b4fc2b6ff2d180d6cf4a12d8`.
