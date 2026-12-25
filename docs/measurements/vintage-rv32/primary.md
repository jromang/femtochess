# Fidelity V5 primary CPU on RV32, 2026-12-20

The reference is `39b76c5`, which already keeps the [secondary
CPU](rendezvous.md) in generated code. Both CPUs can now exchange
messages without saving their register files on every 64-clock slice.

## Scheduling and recovery

* The primary charges the instruction crossing the boundary before it
  sends the final duration. It promises a further 64 clocks only when
  the timer, keyboard and end of the run leave enough time.
* A changed latch or a new idle period returns to the scheduler before
  the next instruction. During an established idle period the primary
  can omit messages up to the worker's conservative deadline.
* The scheduler checks cancellation after at most 1,024 clocks of
  completed exchanges plus one final slice and its instruction overrun.
  Active CPUs still synchronize at each slice.
* When a guard fails, the interpreter or display scan starts at the
  failed instruction with the elapsed clocks of the current slice.
  Retrying the same native entry first cost 75,977 extra calls on 1.Na3.

## Two-thread probe

The [QEMU probe](../../../tools/vintage/rv32/v5-events.c) distinguishes requests and replies by
the RV32 stores after the release fences. The table gives medians of
three runs per build. Both openings produced 1...d5 and identical
guest durations.

| Move | Primary entries before | After | Change | Native requests after | Native replies after |
|---|---:|---:|---:|---:|---:|
| 1.Na3 | 1,924,386 | 479,940 | −75.06% | 1,098,200 | 1,188,548 |
| 1.g4 | 679,069 | 124,124 | −81.72% | 9,759 | 515 |

Either side can handle an exchange in Rust while the other stays in
generated code. During idle periods both sides can skip the exchange.

## Firmware under esp-emu 1.6

The three V5 searches took 5.303 s in total, down 36.57% from 8.361 s.
The V11 control changed by 1 ms in total. Both games used two cores
with radio off and replaced 2.d4 with 2.Nf3 after takeback.

| Set | Move | Before | After | Simulated speed after |
|---|---|---:|---:|---:|
| V5 | 1.Na3 | 3.159 s | 2.015 s | 3.82× |
| V5 | 2.d4 | 3.052 s | 1.973 s | 3.78× |
| V5 | 2.Nf3 | 2.150 s | 1.315 s | 4.15× |
| V11 | 1.Na3 | 5.418 s | 5.418 s | 1.33× |
| V11 | 2.d4 | 6.146 s | 6.145 s | 1.33× |
| V11 | 2.Nf3 | 5.352 s | 5.352 s | 1.35× |

One earlier V11 run loaded Turochamp because two simultaneous card
builds shared a generated settings file. We discarded that run.
Each card now uses a private temporary directory for settings and pack
records. The measurements above use the rerun after checking both ROM
selections in the card images and the search logs.

The production image grew by 2,592 bytes to 11,024,592 bytes (66.23%
of the application partition). The CoreP4X was disconnected. Repeat
the [physical tests](corep4x/block-flow.md) to assess real-time speed
and cross-core synchronization costs on the board.

## Correctness

The [paired results](fidelity-primary.csv) cover 62 openings on 13 ROM
sets. All 62 moves and 186 guest phase durations matched the reference.
All 20 V5 openings also matched with two threads. The CSV counts RV32
instructions in serial execution to avoid counting host-dependent spin
waits. Total serial search counts fell 0.548% on V5 and 0.005% on V11.

Replay against the interpreter checked 64,732,649 instructions on V5
for 1.Na3 and 1.g4 and 4,628,193 on the reporting thread of the parallel
600 ms test. The synthetic primary cases cover both epochs, exact
deadlines, overshoot, quiet intervals, a new interrupt and peer shutdown.

The state test compares serial and parallel V5 instances after boot,
move entry, three search intervals, cancellation and resumption. It
checks the two CPU states, memories, latches, clocks, timer and reset
deadlines, display outputs and LED on-times.

## Reproduction

Use the [expanded campaign](fidelity.md) and the [two-thread probe
commands](rendezvous.md#reproduction) with `BEFORE` pointing to
`39b76c5`. For the state comparison run the following in a fresh
process. The test starts its worker after creating the serial reference.

```sh
bench=tools/vintage/rv32
BENCH_FEATURES=v5-state bash "$bench/build.sh" target/v5-state
env -u V5_PARALLEL -u INTERPRET qemu-riscv32 target/v5-state/bench feagv5 < "$ROM/feagv5.zip"
```
