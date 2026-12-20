# Fidelity V5 and V11 on RV32, 2026-12-20

## Paired searches

The [raw results](fidelity-openings.csv) compare `f6e7fab` with this change
under qemu-riscv32 11.1.3. Each build started a fresh machine for every
opening. V5 and V11 replied as Black to each of White's 20 legal first
moves. The V4 and V10 controls used 1.Na3 and 1.g4. All 44
replies and 132 guest phase durations matched. Columns ending in `_s`
give guest seconds. Other numeric columns count RV32 instructions.
Percentages compare the sums within each phase, so longer searches
carry more weight. Negative values mean fewer instructions.

| Set | Cheaper searches | Boot | Move entry | Search | Search on 1.Na3 | Search on 1.g4 |
|---|---:|---:|---:|---:|---:|---:|
| V5 | 20/20 | −13.758% | −7.502% | −7.105% | −7.061% | −7.136% |
| V11 | 20/20 | +0.019% | −0.327% | −3.002% | −3.194% | −0.052% |
| V4 | 1/2 | +0.001% | −0.183% | −0.673% | −1.612% | +0.129% |
| V10 | 2/2 | +0.022% | −0.050% | −2.660% | −2.836% | −0.063% |

The counting run serializes the two emulated V5 CPUs to exclude host
spin waits. It also uses the Linux code publisher. It cannot measure
the changes to the P4 mailbox or instruction cache synchronization.
The last two runs of `openings.py` produced byte-identical CSV files.

## Changes

* The V5 still synchronizes the two 68000s every 64 guest clocks.
  The scheduler reuses the next timer and keyboard deadlines across
  handoffs, following the [QEMU timer budget approach](https://www.qemu.org/docs/master/devel/tcg-icount.html).
  It checks the interrupt level and cancellation at every boundary.
  Polls use a relaxed load followed by an acquire fence on success.
  An already available final request avoids a redundant partial run.
* Classic ROM blocks keep the read-only port snapshot in a register.
  Calls that require exact instruction counts use the interpreter.
  Checked builds retain step accounting for replay. A masked interrupt
  can remain pending while native code runs. Level seven always exits.
* The later 68k backend recognizes bounded `MOVEQ`, postincrement
  `MOVE.L` and `DBRA` copy loops. It checks the clock budget and both
  memory ranges before the first store, keeps overlapping transfers in
  order and retains independent entry points inside the loop. It also
  checks RAM first on common indexed byte loads and shortens immediate
  address arithmetic and memory-source AND.
* All P4 JITs now [synchronize instruction fetch](sram.md) on both cores
  at publication. The V5 retains one guest CPU per core. The UI, services
  and watchdog still get time on core 0.

## Validation and limits

The checked RV32 build replayed 552,309,327 translated 68k instructions
for 1.Na3 and 1.g4 on the four Fidelity sets. The opcode sweep covered
33,814 classic and 33,881 later forms. Eight copy-loop cases include
overlap, alignment, text protection, bank ends and clock boundaries.
A separate V5 run exercised the worker with replay enabled. An additional
Dallas 32 probe returned matching replies and guest durations but failed
the checked harness requirement for native execution on both moves.
It provides no evidence of JIT coverage on that machine.

The esp-emu 1.6 firmware scenarios used both P4 cores with radio off.
They played 1.Na3 and 2.d4, took back the second move, replaced it with
2.Nf3 and verified the saved game. This run preceded the final change
extending the V5 register optimization to other classic boards. The
paired counts above include that change.

| Set | Replies in order | Simulated speed on 1.Na3 | 2.d4 | 2.Nf3 |
|---|---|---:|---:|---:|
| V5 | d5, e6, e6 | 1.77× | 1.75× | 1.82× |
| V11 | e6, Nf6, Nf6 | 1.31× | 1.32× | 1.33× |

The [earlier physical runs](corep4x/block-flow.md) measured 0.4877× on
V5 and 0.7248× on V11 after 1.Na3. The board was disconnected for this
campaign. Repeat those searches on hardware to measure cache costs,
cross-core waits and wall time before claiming real time.

## Reproduction

Use the [RV32 toolchain](README.md), a separate checkout of `f6e7fab`
in `BEFORE` and a directory of user-supplied zip files in `ROM`.
The bench feature `h8` also enables the 68k JIT and opening harness.

```sh
bench=tools/vintage/rv32
BENCH_FEATURES=h8 bash "$bench/build.sh" target/fidelity-before "$BEFORE"
BENCH_FEATURES=h8 bash "$bench/build.sh" target/fidelity-after
python3 "$bench/openings.py" target/fidelity-before target/fidelity-after "$ROM" \
    feagv5 feagv11 --control feagv4 --control feagv10 > target/fidelity.csv

BENCH_FEATURES=h8-check bash "$bench/build.sh" target/fidelity-check
JIT_OPCODES=1 qemu-riscv32 target/fidelity-check/bench
for set in feagv4 feagv5 feagv10 feagv11
do
    for move in b1a3 g2g4
    do
        FIRST_MOVE="$move" qemu-riscv32 target/fidelity-check/bench "$set" < "$ROM/$set.zip"
    done
done
V5_PARALLEL=1 NA3_MS=600 qemu-riscv32 target/fidelity-check/bench feagv5 < "$ROM/feagv5.zip"
bash "$bench/test-publisher.sh"
for set in feagv5 feagv11
do
    python3 tools/esp-emu/run.py --scenario game --na3 --no-radio \
        --vintage "$ROM/$set.zip" --out "target/fidelity-$set"
done
```
