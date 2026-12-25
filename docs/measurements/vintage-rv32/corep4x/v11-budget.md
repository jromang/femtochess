# Sharing the V11 cycle budget on CoreP4X

On 2026-12-21 the Reuse diagnostic ran faster than real time on all
four V11 first replies on each of three boots. It won all nine long
searches. The median time after 1.Na3 fell by 741.6 ms, from 7.6468
to 6.9052 s for 7.2 guest seconds. The latter ranged from 6.9045 to
6.9068 s. The margin on 1.h3 was only 36.2 ms at the median. Reaching
1.20× would require another 13.1%, 13.7% and 15.3% reduction in search
time on 1.Na3, 1.c3 and 1.h3 respectively.

The short control 1.g4 cost an extra 4.4 ms in search and 38.1 ms for
the whole call. This is a tradeoff for longer searches. The application
still uses the ordinary translator.

## Physical results

The diagnostic runs each mode in the same order on every boot.
Each opening starts a fresh game. The 400 MHz P4 uses 256 KiB of L2
and the engine stack in PSRAM. All [48 games and 144 phases](p4-229-budget.csv)
matched the reference replies and guest durations within one microsecond.
Each row gives the medians across the three boots. The two percentages
compare search time and instruction requests from core 1 to L2 with
Combined. The L2 reads column counts instruction requests to external
memory. The complete call includes startup, input and diagnostic output.

| Move | Mode | Search (s) | Speed | Time change | L1 reads | Read change | L2 reads | Whole call (s) |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| 1.Na3 | Combined | 7.6468 | 0.942× | — | 61,491,180 | — | 76,660 | 9.4619 |
| 1.Na3 | Budget | 6.9589 | 1.035× | -9.00% | 50,455,258 | -17.95% | 93,314 | 8.7672 |
| 1.Na3 | Reuse | 6.9052 | 1.043× | -9.70% | 50,428,050 | -17.99% | 94,034 | 8.7153 |
| 1.Na3 | WideBudget | 7.1839 | 1.002× | -6.05% | 60,098,022 | -2.27% | 104,815 | 9.0126 |
| 1.c3 | Combined | 7.7146 | 0.933× | — | 64,034,811 | — | 73,376 | 9.5411 |
| 1.c3 | Budget | 7.0095 | 1.027× | -9.14% | 52,529,147 | -17.97% | 88,224 | 8.8186 |
| 1.c3 | Reuse | 6.9523 | 1.036× | -9.88% | 52,284,679 | -18.35% | 89,585 | 8.7603 |
| 1.c3 | WideBudget | 7.2500 | 0.993× | -6.02% | 62,585,994 | -2.26% | 101,525 | 9.0835 |
| 1.h3 | Combined | 2.3905 | 0.920× | — | 18,212,697 | — | 30,140 | 4.2497 |
| 1.h3 | Budget | 2.1803 | 1.009× | -8.79% | 15,005,133 | -17.61% | 35,067 | 4.0453 |
| 1.h3 | Reuse | 2.1638 | 1.017× | -9.48% | 15,012,462 | -17.57% | 35,930 | 4.0293 |
| 1.h3 | WideBudget | 2.2670 | 0.970× | -5.17% | 18,335,911 | +0.68% | 40,281 | 4.1594 |
| 1.g4 | Combined | 0.2258 | 9.745× | — | 761,079 | — | 2,901 | 1.6930 |
| 1.g4 | Budget | 0.2300 | 9.564× | +1.90% | 747,310 | -1.81% | 2,978 | 1.7273 |
| 1.g4 | Reuse | 0.2301 | 9.559× | +1.95% | 764,350 | +0.43% | 2,948 | 1.7311 |
| 1.g4 | WideBudget | 0.2304 | 9.549× | +2.06% | 760,839 | -0.03% | 2,962 | 1.7391 |

The linked region grew from 434,124 bytes for Combined to 466,796
for Budget, 466,352 for Reuse and 477,456 for WideBudget. The last
mode executed the fewest RV32 instructions under QEMU. It also sent
more instruction requests to L2 than Reuse on the three long searches
and ran slower on the physical P4. Use Reuse as the reference for
the next experiment.

The profile comes from 1.Na3 alone. Fixed mode order and three boots
limit the precision of small differences. The openings only exercise
the first reply on the P4. Test longer games, cancellations and takebacks
on hardware before enabling the optimization in the application. The new modes are
available only with the benchmark features.

## Translation

All four modes use the [Combined layout](../../../../tools/vintage/rv32/corep4x/v11-icache.md). A second
array from the same private 1.Na3 profile gives the smaller of the
forward and reverse shares of each edge in its chain. A score of 75
means that at least 75% of observed departures chose that successor
and at least 75% of arrivals came from that predecessor. Chain ends
have score zero. Regenerate both arrays with the block_order.py
command in the placement report.

* Combined retains a deadline check on each block.
* Budget shares one check across fixed-cost blocks on edges scoring at
  least 75. A group can reserve up to 128 clocks. The translator checks
  the actual control flow, the debit and uses of the clock register
  before extending a group. Flushing the batch of side exits ends it.
* Reuse also defers overwritten carry and overflow clears to side
  exits and reuses successful frame and RAM range checks. A change to
  the register invalidates its proof. ROM retries cannot prove a RAM hit.
* WideBudget applies the same transformations down to a score of 50.

The entry check reserves the entire group. If the remaining clocks
are insufficient, the guard refunds the reservation and runs a separate
copy of just the first ordinary block with its original check. On a
branch away from the prediction or a failed memory guard, the exit
refunds the unexecuted suffix. Other arrivals at an interior PC use
the regular entry table. No code bytes from the profile are needed.

## RV32 validation

With the h8 bench and phase counter, all 160 games matched the reply
and all three guest durations in fidelity-exits.csv. The table counts
RV32 search instructions. Each total covers all 20 legal first moves.
Only six searches per model used fewer instructions in each new mode.
The short games and the additional translation work matter when
comparing the complete call.

| Mode | V11 1.Na3 | V11 total | V10 total |
|---|---:|---:|---:|
| Combined | 2,016,562,759 | 10,200,112,940 | 4,199,221,629 |
| Budget | 1,934,622,538 | 9,819,184,812 | 4,073,867,463 |
| Reuse | 1,908,227,838 | 9,696,222,626 | 4,033,255,619 |
| WideBudget | 1,899,372,728 | 9,652,020,829 | 4,017,567,641 |

Use the [previous verification procedure](../../../../tools/vintage/rv32/corep4x/v11-icache.md) with
`combined`, `budget`, `reuse` and `wide-budget` for V11_TRACES.
The checked synthetic cases exercise every budget from 0 to 40 clocks,
all three entry PCs of a group, early branches and an address register
that advances beyond the last byte of RAM.

The three new modes each passed the checked opcode suite with 33,815
classic and 33,897 later native opcode forms. These counts cover the
entire suite. Only matching 68040 mappings use the new paths.
On the four hardware openings under QEMU, Reuse and WideBudget
each matched the interpreter across 314,621 region calls and
798,756,353 guest instructions. Budget also passed this comparison
on 1.Na3 with 337,197,189 guest instructions.

For a takeback, the RV32 bench played 1.Na3 e6 2.d4 Nf6, then
returned to the position after 1...e6 and played 2.Nf3 Nf6.
Combined and Reuse produced identical replies and guest durations.
The existing ARM_GAME switch enables the generic history test for
the selected set, here feagv11.

```sh
d=target/rv32-takeback
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh "$d"
for mode in combined reuse; do
    V11_TRACES=$mode ARM_GAME=1 qemu-riscv32 "$d/bench" feagv11 < rom/feagv11.zip \
      > "$d/$mode.log"
    grep -E '^move |^end ' "$d/$mode.log" > "$d/$mode.txt"
done
diff -u "$d/combined.txt" "$d/reuse.txt"
```

## Board reproduction

Use the [board setup and build command](../../../../tools/vintage/rv32/corep4x/v11-icache.md#reproduction-on-the-board)
with `FEMTOCHESS_BENCH_TRACES=4`. Keep the 256 KiB L2 setting,
the PSRAM engine stack, the V11 set and the four openings. Capture
one complete log per boot. The decoder checks the mode order, game
set, replies, guest times and counter availability.

```sh
python -B tools/vintage/rv32/cache_trials.py --budget \
  --out target/budget.csv target/corep4x-bench/budget-{1,2,3}.log
```

The measured diagnostic was 10,907,824 bytes with SHA-256
`35f0d33e9bf4e392cde779d9507dd14fe3759ec4f8cf507191caeaa16d4da7d6`.
