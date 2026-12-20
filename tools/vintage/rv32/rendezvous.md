# Fidelity V5 dual-core execution, 2026-12-20

The baseline is `c0bb226`, the [second Fidelity pass](fidelity.md).
The [next campaign](primary.md) extends this work to the primary CPU.
The V5 still synchronizes the two 68000s every 64 guest clocks during
active computation. The secondary CPU can now answer from generated RV32
code and keep the guest registers live for the next slice.

## What the secondary CPU can do

The primary promises another full slice only after checking cancellation
and upcoming events. The secondary finishes any extra cycles used by the
primary's last instruction before publishing a reply. A reply still uses
the same release and acquire ordering and alternating epoch.

Port actions, a reset, a pending interrupt, an unsupported instruction
or a missing promise return control to the scheduler. Each chain reserves
space before the next timer tick and can acknowledge up to 4,096 clocks.
The worker also returns at the ROM's polling loop so the scheduler can
check the two RAM bytes and skip idle laps. Without that check the first
prototype spent 173,359 native replies on 1.g4.

## Two-thread QEMU probe

These are median counts for the search phase of three runs of each build.
Both returned 1...d5 for both moves, with identical guest times. The probe
counts entry jumps and replies in the generated V5 code. Spin waits
depend on host scheduling, so they are excluded.

| Move | Primary entries in either build | Secondary before | Secondary after | Replies from generated code after |
|---|---:|---:|---:|---:|
| 1.Na3 | 1,924,386 | 1,925,360 | 236,195 | 1,188,548 |
| 1.g4 | 679,069 | 15,499 | 15,444 | 515 |

On 1.Na3 this saves 87.73% of secondary entries. The primary still
enters its JIT almost two million times. On 1.g4 the existing idle
optimization already avoids most secondary work.

## Opening checks

The [62 paired runs](fidelity-rendezvous.csv) cover 13 ROM sets. All
baseline instruction counts match the preceding campaign. Every reply
and all 186 guest phase durations matched. A second run of all 20 V5
openings with two threads agreed with the serial reference.

The CSV counts instructions with both guest CPUs on one thread. This
measures the shared dispatch changes, including removal of a duplicate
PC check. The linked entry still validates alignment and bounds.

| Set | Searches | Before | After | Change |
|---|---:|---:|---:|---:|
| V5 | 20 | 17,581,565,073 | 17,068,205,876 | −2.920% |
| V11 | 20 | 10,883,863,366 | 10,884,380,550 | +0.005% |
| V4 | 2 | 1,032,446,563 | 1,025,517,750 | −0.671% |
| V10 | 2 | 942,290,603 | 942,394,590 | +0.011% |

Replay against the interpreter checked 64,732,649 instructions for V5
on 1.Na3 and 1.g4 and 4,628,193 on the reporting thread of the parallel
600 ms test. The synthetic worker test uses both epochs, including STOP,
port actions, missing promises, timer limits and instruction overruns.
One case requests 98 clocks from a 96-clock native fragment. The remaining
two clocks must return to the scheduler without an early reply.

## CoreP4X firmware under esp-emu 1.6

The firmware used both cores with the radio off. Each game included a
takeback of 2.d4 and a replacement move of 2.Nf3. Times cover searches
only. V5 took 8.361 s in total, down 22.41% from 10.776 s. The V11
control differed by 1 ms in total.

| Set | Move | Before | After | Simulated speed after |
|---|---|---:|---:|---:|
| V5 | 1.Na3 | 4.049 s | 3.159 s | 2.44× |
| V5 | 2.d4 | 3.942 s | 3.052 s | 2.44× |
| V5 | 2.Nf3 | 2.785 s | 2.150 s | 2.54× |
| V11 | 1.Na3 | 5.418 s | 5.418 s | 1.33× |
| V11 | 2.d4 | 6.145 s | 6.146 s | 1.33× |
| V11 | 2.Nf3 | 5.352 s | 5.352 s | 1.35× |

The production image grew by 4,112 bytes to 11,022,000 bytes, or
66.21% of the application partition. The physical board was disconnected.
The [earlier board measurements](corep4x/block-flow.md) after 1.Na3
were 0.4877× for V5 and 0.7248× for V11. Repeat the 1.Na3 and 1.g4
tests on the board to measure the effect of cross-core waits and caches.

## Reproduction

Follow the [build instructions](fidelity.md#reproduction) with `BEFORE`
pointing to `c0bb226`. Use the expanded control list from the second pass
with `--check-v5`. The two-thread probe uses the QEMU 11.1.3 plugin API.
Its instruction signatures depend on the V5 dispatch table sizes, the
mailbox stores and the bench's phase markers. Check them if any of these
change.

```sh
bench=tools/vintage/rv32
cc -O2 -Wall -Werror -fPIC -shared $(pkg-config --cflags glib-2.0) \
    "$bench/v5-events.c" -o target/v5-events.so
for trial in 1 2 3
do
    for move in b1a3 g2g4
    do
        for build in before after
        do
            V5_PARALLEL=1 FIRST_MOVE="$move" qemu-riscv32 -plugin target/v5-events.so \
                "target/fidelity-$build/bench" feagv5 < "$ROM/feagv5.zip" \
                > "target/v5-$build-$move-$trial"
        done
        cmp "target/v5-before-$move-$trial" "target/v5-after-$move-$trial"
    done
done
```
