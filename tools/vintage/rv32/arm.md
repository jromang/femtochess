# ARM2 and ARM60 on RV32

## Tasc R30 follow-up on 2026-12-21

The [previous board runs](corep4x/p4-229-vintage.csv) put King 2.23 and
2.20 below real time after 1.Na3. Both emulated 12.40 seconds of play.

### Physical CoreP4X results

All 48 replies matched QEMU across three independent boots. All 144
[phase timings and hardware counters](corep4x/p4-229-tasc.csv) passed
the checks for coverage, positive duration and complete counter records.
Each emulated duration matched the RV32 run within one microsecond.
The slowest individual reply ran at 1.289× real time. Boot and input
also exceeded 1× in every trial.

The first three columns after the program compare median reply time
in seconds after 1.Na3 against the earlier `armtest` campaign. The
remaining columns show median guest time divided by wall time for
each opening. The comparison includes all firmware changes between
the two campaigns. The short
1.g4 replies include book moves. These results cover the sampled
openings at the default level in Fast mode.

| Program | Previous (s) | New (s) | Time saved | 1.Na3 | 1.h3 | 1.c3 | 1.g4 |
|---|---:|---:|---:|---:|---:|---:|---:|
| King 2.23 | 13.484 | 9.620 | 28.7% | 1.289× | 1.391× | 1.388× | 33.063× |
| King 2.20 | 13.222 | 9.326 | 29.5% | 1.330× | 1.350× | 32.831× | 33.112× |
| King 2.50 | 9.484 | 7.251 | 23.5% | 1.483× | 1.544× | 1.609× | 7.574× |
| Gideon | 10.523 | 7.355 | 30.1% | 2.209× | 2.193× | 31.831× | 31.751× |

Build `6b81c41` used ESP-IDF 6.1.1 on an ESP32-P4 v3.2 at 400 MHz
with the standard 128 KiB L2. The diagnostic application was 10,931,040
bytes (SHA-256 `f297370f0cc4eed79a790ec12a51777fb97091857a464ddec3933c42145add04`).
Use the [board build instructions](corep4x/README.md#reproduction)
with `FEMTOCHESS_BENCH_SETS="tascr30 tascr30a tascr30b tascr30g"`
and `FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4 h2h3 c2c3"`.
Each game starts with a fresh engine. The ZIP is loaded from microSD
before timing. The reply phase excludes boot and input. For each set
and opening, compare the reply and all three phases with the RV32
speed build using `FIRST_MOVE` and the same local ROM.

### QEMU instruction counts

The following measurements compare a fresh build of `7ea4535` with
the [updated ARM run](arm-tasc.csv). Each row covers the reply to
1.Na3, including the board handshake. Counts are in millions for the
entire reply. The cache model uses 16 KiB, four ways, 64-byte lines
and LRU replacement.

| Program | RV32 before | RV32 after | Reduction | L1-I misses before | L1-I misses after |
|---|---:|---:|---:|---:|---:|
| King 2.23 | 1,622.5 | 1,396.8 | 13.9% | 43.55 | 32.53 |
| King 2.20 | 1,574.3 | 1,351.1 | 14.2% | 43.48 | 32.45 |
| King 2.50 | 1,485.6 | 1,289.2 | 13.2% | 27.56 | 20.42 |
| Gideon | 1,785.2 | 1,500.8 | 15.9% | 56.18 | 41.15 |

Two changes account for the difference.

* The ARM translator moves guard failures out of the usual instruction
  stream. Checks share recovery code only when both the retry address
  and clock refund match. This change alone brought King 2.23 down to
  32.48 million modeled misses and 1,608.2 million RV32 instructions.
* The SB30 scan accounted for 576,384 early exits at six instructions
  in King 2.23. The Tasc adapter now recognizes the seven-instruction
  loop in immutable ROM by its operations and register dependencies.
  It runs complete iterations while the slice can cover the longest path.
  Each bit still goes through the original port and memory handlers.
  The ordinary CPU path handles partial iterations. Total native calls
  during this reply fell from 729,817 to 156,435.

The speed build and interpreter-checked build both matched the reference
for all 40 replies and emulated phase durations at CSV precision.
The check build also passed all 1,920 synthetic block cases. A host test
compares the serial bus trace, FIQ, registers, RAM and clocks at scan
boundaries, including a budget one clock short of a full iteration.

Across the four Tasc sets, the instruction count fell by
15.3–16.2% on 2.d4 and 2.Nf3 after takeback, and by 31.4–62.6% on the
short 1.g4 reply. For the other six ARM machines, reply cost changed
by less than 0.5% in either direction. The Mephisto RISC modules used
about 2% more instructions during boot.

Six additional opening probes matched the original replies and guest
times exactly. After 1.h3 both Kings spent 12.95 guest seconds on 1...e5,
using 14.5% fewer RV32 instructions for 2.23 and 14.4% fewer for 2.20.
After 1.c3, King 2.23 played 1...Nf6 in 10.75 guest seconds (−13.9%).
King 2.20 played 1...d5 in 3.05 guest seconds (−62.7%). Both replies
to 1.e4 also took 3.05 guest seconds (−62.7%).

To reproduce the cache and exit counts, use the speed build from
[Reproduction](#reproduction) and local ROMs. Collect the exit counts
separately because profiling adds instructions to each call.

```sh
bench=tools/vintage/rv32
out=target/arm-speed
cc -O3 -fPIC -shared $(pkg-config --cflags glib-2.0) "$bench/icache.c" -o "$out/icache.so"
for set in tascr30b tascr30a tascr30 tascr30g
do
    FIRST_MOVE=b1a3 qemu-riscv32 -plugin "$out/icache.so" "$out/bench" "$set" < "$FEMTOCHESS_ROMS/$set.zip"
done
JIT_EXITS=1 FIRST_MOVE=b1a3 qemu-riscv32 "$out/bench" tascr30b < "$FEMTOCHESS_ROMS/tascr30b.zip"
```

For the extra probes, repeat the first-move command with `phases.so`
and `FIRST_MOVE` set to `c2c3`, `h2h3` or `e2e4` on each King build.
Subtract the fifth instruction counter from the sixth for the reply.

## Initial ARM campaign

The [2026-12-20 QEMU run](arm.csv) exercises ten local ROM sets at
their factory level. For each set, play 1.Na3, then 2.d4, take back
the second move and its reply, and play 2.Nf3. Start a fresh game
with 1.g4. All four replies go through the normal engine and board
interface. The harness checks legality. The CSV separates emulated
seconds and RV32 instructions per emulated second for each phase.
Empty boot fields mean that the game continued from a saved position.
Across all 40 replies, the moves and emulated phase durations match
the [previous campaign](arm-before.csv) at the recorded precision.
Running the optimized release campaign twice produced identical CSVs.
All 40 replies and their emulated durations also matched the differential
build with the interpreter enabled, including the ten takebacks.
The standard CoreP4X application image grew by 35,248 bytes, from
10,974,288 to 11,009,536 bytes (66.14% of its 16,646,144-byte partition).
The P4 was disconnected during these tests.

## Cost and speed target

Boot, input and reply show the maximum cost of each phase in millions of
RV32 instructions per emulated second. The reply includes waiting
for the original display and acknowledging the move on the board.
A book reply can be much cheaper than a full search.

| Program | Boot | Input | Reply before | Reply now | Reduction |
|---|---:|---:|---:|---:|---:|
| RISC 2500 1.04 | 27.4 | 125.9 | 62.3 | 46.7 | 24.9% |
| RISC 2500 1.03 | 27.4 | 126.2 | 62.3 | 47.3 | 24.1% |
| Montreux | 29.9 | 118.2 | 78.6 | 57.5 | 26.8% |
| R30 King 2.50 | 56.2 | 88.6 | 185.9 | 138.1 | 25.7% |
| R30 King 2.20 | 58.2 | 152.9 | 175.0 | 126.9 | 27.5% |
| R30 King 2.23 | 59.0 | 153.6 | 179.2 | 130.8 | 27.0% |
| R30 Gideon | 60.1 | 153.8 | 154.0 | 109.8 | 28.7% |
| Mephisto RISC 1.2 | 162.8 | 161.1 | 177.9 | 119.4 | 32.9% |
| Mephisto RISC 1.0 | 162.0 | 161.0 | 178.2 | 118.2 | 33.7% |
| Mephisto RISC II | 162.6 | 157.1 | 184.5 | 120.0 | 35.0% |

The worst reply needs 138.1 million RV32 instructions per emulated
second. At 400 MHz the break-even budget is 2.90 cycles per instruction
for 1× and 2.41 for 1.2×. Boot and input peak at 162.8 and 161.1 M/s,
so a 1.2× target would require about 2.05 and 2.07 cycles per instruction
respectively. These budgets assume comparable code and counts on the P4.

As a rough comparison, matching the [68k RV32 counts](corep4x/jit68k-rv32.csv)
to the [board runs](corep4x/jit68k.csv) by set, opening and reply
gives a median effective throughput of 199.6 M/s for the 19 replies
to 1.Na3. Multiply each `reply_after` by its `search_x`. At that rate
the slowest ARM reply would run at 1.45×. The middle half of the 68k
rates spans 151.8 to 212.4 M/s, equivalent to 1.10× to 1.54× for that
same reply. This illustrates the sensitivity to the instruction mix.
Only a [physical CoreP4X](corep4x/README.md) run can establish speed
including cache misses, PSRAM latency and other firmware tasks.

## Optimization passes

These development measurements use the reply to 1.Na3, in the same units.

| Pass | RISC 2500 1.04 | R30 King 2.50 |
|---|---:|---:|
| Interpreter | 1,147.8 | 2,000.3 |
| Initial linked JIT | 265.9 | 744.7 |
| Multiply, accumulate and user-mode returns | 65.3 | 211.6 |
| Exclude mixed pages and promote hot code | 63.7 | 183.9 |
| Before block budgeting | 62.3 | 185.9 |
| Current run | 46.7 | 138.1 |

One clock check now covers up to eight RAM instructions. The compiler
subtracts the fixed cost of the prefix and requires enough budget to
start the final instruction. Early exits refund all unexecuted cycles.
Direct targets start blocks. Indirect jumps can enter any suffix via
a separate entry that charges only that suffix. Pages discovered in
short serial slices retain per-instruction checks. An early version
without these safeguards increased Mephisto RISC II boot cost from
243 to 425 M/s.

Profiling also identified register copies at every JIT transition and
repeated updates of 128 page entries by the Mephisto panel. The CPU
now shares its registers with the native frame. The panel uses the
direct 65C02 bus with a banked ROM and rewrites the upper page offsets
only when the bank changes. Large RAM images on the serial module
accumulate more observations between rebuilds. The shared RV32C
packing pass reuses the encodings of position-independent instructions
when relocating branches.

The ARM26 translator reuses the 68k RV32 emitter, linking, RV32C
packing, profiling, SRAM promotion and protected PSRAM publisher.
R0 through R14 stay in host registers across branches. The last
flag-setting result supplies N and Z. Short immediates use the RV32
I format. The JIT folds literals only in immutable ROM. Native stores
check all affected code pages before writing. A write to translated
text retires the RAM mapping and marks that page for interpretation.
Takebacks share unchanged RAM pages and only resume a matching mapping.

The supervisor polling optimization checks a full iteration against
the register banks and all words written. External writes, a pending
FIQ, a full journal or changed state prevent skipping. Repeats stop
at the next slice boundary. The Mephisto host synchronizes the ARM2
before every latch access and carries instruction overshoot forward.
The 65SC02 and ARM2 run on one worker.

## Reproduction

Use the [RV32 toolchain](README.md) and a directory of local ZIPs.
Neither ROMs nor memory dumps are included.

```sh
bench=tools/vintage/rv32
BENCH_FEATURES=arm bash "$bench/build.sh" "$PWD/target/arm-speed"
python3 "$bench/arm.py" target/arm-speed "$FEMTOCHESS_ROMS" --compare "$bench/arm-before.csv" > /tmp/arm.csv
BENCH_FEATURES=arm-check bash "$bench/build.sh" "$PWD/target/arm-check"
ARM_BLOCKS=1 qemu-riscv32 target/arm-check/bench
for set in risc2500 risc2500a montreux tascr30 tascr30a tascr30b tascr30g mrisc mrisca mrisc2
do
    ARM_GAME=1 qemu-riscv32 target/arm-check/bench "$set" < "$FEMTOCHESS_ROMS/$set.zip" || exit 1
    FIRST_MOVE=g2g4 qemu-riscv32 target/arm-check/bench "$set" < "$FEMTOCHESS_ROMS/$set.zip" || exit 1
done
cargo test --release -p femtochess-retro --test arm -- --include-ignored
```

The synthetic block test covers 1,920 combinations of entry point, clock
budget, input and address, including writes to protected code.
The check build replays native runs and skipped waits in the interpreter.
It compares guest clocks and registers at exits, checks FIQ and the
module latch each slice, and compares RAM on slices of at least 1,024
clocks. Use the speed build for instruction counts. The host ROM test
also plays as White and checks a different opening with a takeback.

The shared packing change also passed the QEMU opcode tests for 68k,
H8, H8S and AVR, and the 6,324 SPARClite arithmetic cases. A separate
host test compares the banked G65SC02 bus to the original page table
across bank changes, held interrupts and an operand crossing $7FFF.

## Scope

The core models the 26-bit instructions used by these ROMs. Cycle
counts and ROM wait states are estimates. Only the factory level is available.
Long-game memory use and special-move sequences still need testing.
Saitek and Tasc move detection uses LEDs and assumes a queen when
the machine promotes without indicating the piece on the board.

Hardware references include MAME's [Saitek](https://github.com/mamedev/mame/blob/master/src/mame/saitek/risc2500.cpp),
[Tasc](https://github.com/mamedev/mame/blob/master/src/mame/tasc/tasc.cpp),
[SmartBoard](https://github.com/mamedev/mame/blob/master/src/devices/machine/smartboard.cpp),
[Mephisto](https://github.com/mamedev/mame/blob/master/src/mame/hegenerglaser/risc.cpp)
and [ChessMachine](https://github.com/mamedev/mame/blob/master/src/devices/machine/chessmachine.cpp)
drivers, plus the [ARM instruction and timing reference](https://wss.co.uk/pinknoise/ARMinstrs/ARMinstrs.html).
