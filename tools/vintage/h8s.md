# H8S/2000 in the Novag Star Diamond and Star Sapphire

The installer recognizes the original 512 KiB program in a user-supplied
`sdiamond.zip` (Star Diamond V1.04) or `ssapphire.zip` (Star Sapphire V1.01).
Both machines offer eleven level keys. B2 is the default when no key is set.

## Execution and board model

The emulator runs the H8S/2312 in advanced mode at a nominal 25 MHz.
The eight ER registers expose overlapping byte and word views. Addresses
wrap at 24 bits on the bus. The H8/300 and H8S interpreters share branch
predicates, CCR bits and bit operations. Their RV32 translators share the
register frame, dispatch table, linker, timing guards and flag handling.

| Address range | Mapping |
|---|---|
| 000000–07ffff | Program in CPU word order, shared across snapshots |
| 400000–43ffff | 256 KiB external RAM, zeroed at cold start |
| ffdc00–fffbff | 8 KiB internal RAM |
| fffe00–ffffff | On-chip I/O window |

The device model covers the two timers used by the ROM (channels 4 and 5),
interrupt priorities, NMI, GPIO and byte transfers on SCI0 and SCI1.
Timing uses a clock per fetch or data word, without external wait states.
There is no full-chip peripheral model or battery-backed save file.
A polling shortcut retires whole MOV.B and conditional branch pairs
only in immutable code reading internal RAM, up to the next event.

The Star Diamond follower drives the keys and squares, observes LED
duty cycles and reads promotion icons from LCD common 0. A referee game
checks the ROM's serial printout for en passant, castling, two knight
promotions and subsequent knight moves. Snapshots at both promotions
also check the machine's own choice of a queen via the LCD.

## Star Sapphire touchscreen

The auxiliary MCU under the epoxy remains unidentified and its firmware
is undumped. [The panel model](../../crates/retro/src/machines/novag/ssapphire.rs) implements
the exchanges observed from the H8S side in V1.01. The H8S program handles
move entry, legality, time control, the opening book and search. FemtoChess
reads move commands sent to the LCD. It does not render the original LCD.

See the [panel protocol and debugger checkpoints](ssapphire.md) for reset
pin transitions, SCI0 exchanges, the input byte sweeps and raw display
frames for a short game.

Pin transitions and byte spacing are inferred from the ROM. The model
leaves 10,000 guest clocks between input bytes and 200 ms after each
touch. At 100 ms the ROM sometimes missed a touch. These timings have
not been measured on a physical Star Sapphire. The tests check the SCI1
startup message, starting as White, ordinary replies and a referee game
with castling, en passant and all four promotion choices for each colour.

## Reproducing the checks

Set `FEMTOCHESS_ROMS` to a directory with the local archives. ROM tests
skip missing sets. The optional decoder test reads a local MAME
`src/devices/cpu/h8/h8.lst` through `H8_LST`. It expands the opcode masks
with zero extension data. It checks acceptance of 108,383 encodings
with the tested table. Separate tests check arithmetic flags, register
aliases, memory, stack frames, timers and serial transfers.

```sh
cargo test --release -p femtochess-retro-cpu -p femtochess-retro --lib -- h8s sdiamond ssapphire
cargo test --release -p femtochess-retro --test machines -- star_diamond star_sapphire
cargo test --release -p femtochess-app h8s_menu_levels
H8_LST="$MAME/src/devices/cpu/h8/h8.lst" cargo test --release \
    -p femtochess-retro-cpu --lib mame_h8s_encodings_decode -- --ignored --nocapture
python3 tools/vintage/h8s.py "$FEMTOCHESS_ROMS"
```

The Python probe independently inspects the startup instructions and
tables using the chip size and CRC, then swaps each byte pair.

| Checkpoint (hex addresses) | Star Diamond V1.04 | Star Sapphire V1.01 |
|---|---|---|
| Program CRC32 | ee9a4fee | 3854c8cb |
| Reset PC, initial ER7 | 0001c4, fffc00 | 0001c4, fffc00 |
| First transfer | JMP 001758 | JSR 005232 |
| I/O routine | 005004 | 005232 |
| I/O table | 0050c8, 20 distinct destinations | 005344, 20 distinct destinations |
| Timer channels 4, 5 (vectors 56, 60) | 005158, 005210 | 005410, 00542e |
| SCI0 handlers other than immediate RTE | 80, 81, 82 | 80, 81 |
| SCI1 handlers other than immediate RTE | none | 84, 85, 86 |

## Native execution

The [CoreP4X firmware](rv32/sram.md) enables both H8 translators. The H8S backend
targets the 512 KiB ROM and 8 KiB internal RAM map above. The search
profile concentrated on the first 40 KiB of ROM. Translating 48 KiB
keeps the dispatch table and code within the 2 MiB publication pool.
The measured image occupied 1,296,768 bytes in PSRAM. Snapshots share
the linked image, with independent RAM and CPU state.

Native registers retain all 32 bits of each ER. Loads and stores wrap
addresses to 24 bits and check the whole access before changing guest
state, including stack and postincrement operations. Internal RAM and
the entire ROM are directly accessible. External RAM, peripheral I/O,
unsupported instructions and out-of-region code use the interpreter.
Each guest instruction checks the device deadline. If compilation or
publication fails, execution continues in the interpreter.

## Performance

### Star Sapphire

The [RV32 runs at B2](rv32/ssapphire-openings.csv) start from a cold boot
for each legal first move. All 20 replies matched the host interpreter
within one microsecond of guest time. Cold boot took 2.322 guest seconds
and entering a move took 0.4008. In the takeback test, 1.Na3 d5 2.d4 e6
used 1.25 and 6.15 guest seconds for the replies. Replacing the second
move pair with 2.Nf3 Nf6 used 8.50 guest seconds for the new reply.
The times include the wait for the display to settle. The H8S differential
build checked 162,516,984 guest instructions against the interpreter
during this takeback game.

The [esp-emu firmware test](rv32/ssapphire-esp-emu.csv) verified all
three replies, takeback and the saved PGN with radio disabled. At full
speed the simulator reported 10.94× for the opening reply and 2.98× and
2.87× for the following searches. These values depend on the simulator.

```sh
work=$(mktemp -d)
tools=tools/vintage/rv32
BENCH_FEATURES=arm bash "$tools/build.sh" "$work/release"
moves=$(PYTHONPATH="$tools" python3 -c 'from run import MOVES; print(*MOVES)')
python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" ssapphire --references --openings "$moves"
python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
    --seconds 600 --vintage "$FEMTOCHESS_ROMS/ssapphire.zip" --out target/esp-emu/ssapphire
```

#### CoreP4X

The physical ESP32-P4 ran at 400 MHz with 128 KiB of L2 cache and
200 MHz PSRAM. Each boot ran 20 fresh games at level B2, followed by
a separate game of 15 moves per side. The continuous game keeps the H8S
and display state between replies. It exercises longer searches than
the opening book does. The search ratio divides guest seconds by elapsed
wall seconds after move entry. Boot and input have separate timings.

All 105 replies matched the references across three boots. For the fresh
games, guest times for all three phases matched QEMU within one microsecond.
For the continuous game each search matched the host interpreter to the
same tolerance. The lowest ratio occurred on move 15 after d5xc6. The ROM
replied h5g3 in 5.950 guest seconds, taking 4.027, 4.022 and 4.019 seconds
on the board. All measured searches cleared 1.20×.

| Searches across three boots | Count | Minimum | Median | Total guest time / total wall time |
|---|---:|---:|---:|---:|
| Fresh openings | 60 | 7.550× | 7.724× | 7.988× |
| Continuous game, moves 1–15 | 45 | 1.477× | 1.646× | 1.633× |
| Same game excluding the opening reply | 42 | 1.477× | 1.642× | 1.612× |

| Boot | Fresh games | Continuous game |
|---|---|---|
| 1 | [20 openings](rv32/corep4x/p4-229-ssapphire-openings.csv) | [15 replies](rv32/corep4x/p4-229-ssapphire-line.csv) |
| 2 | [20 openings](rv32/corep4x/p4-229-ssapphire-openings-2.csv) | [15 replies](rv32/corep4x/p4-229-ssapphire-line-2.csv) |
| 3 | [20 openings](rv32/corep4x/p4-229-ssapphire-openings-3.csv) | [15 replies](rv32/corep4x/p4-229-ssapphire-line-3.csv) |

Use the [board procedure](rv32/corep4x/README.md#reproduction) with
`ssapphire.zip` on the SD card. Set these variables before building.

```sh
export FEMTOCHESS_BENCH_SETS=ssapphire
export FEMTOCHESS_BENCH_OPENINGS="$(PYTHONPATH=tools/vintage/rv32 python3 -c 'from run import MOVES; print(*MOVES)')"
export FEMTOCHESS_BENCH_LINE="ssapphire b1a3 g1f3 b2b3 c2c3 d2d3 e2e3 g2g3 h2h3 b3b4 e1e2 f2f3 b4a5 c3c4 c4d5 d5c6"
```

Save each boot to its own log. Decode the board measurements and check
the same game against the host interpreter with the local ROM.

```sh
for n in 1 2 3; do
    python3 tools/vintage/rv32/board.py --sets "$FEMTOCHESS_BENCH_SETS" \
        --openings "$FEMTOCHESS_BENCH_OPENINGS" --line "$FEMTOCHESS_BENCH_LINE" \
        --out "$OUT/run-$n" "$OUT/boot-$n.log"
done
cargo test -p femtochess-retro --test machines star_sapphire_follows_the_corep4x_game
```

### Star Diamond

The [RV32 interpreter](rv32/h8s.csv) and [JIT](rv32/h8s-jit.csv) runs
count host instructions per guest second in QEMU. Search after 1.Na3
went from 1,209.9 to 148.1 million, and after 1.g4 from 1,210.8 to
148.5 million. Both runs answered 1...d5.

The [firmware interpreter](rv32/h8s-esp-emu.csv) and
[JIT](rv32/h8s-jit-esp-emu.csv) runs used esp-emu 1.6.0 with radio
disabled and vintage speed set to fast. The table covers search only.
The emulator verified the three replies, takeback and saved PGN.

| Player move | ROM reply | Guest time | Interpreter | JIT | JIT speed |
|---|---|---:|---:|---:|---:|
| 1.Na3 | d5 | 5.000 s | 15.108 s | 1.844 s | 2.71× |
| 2.d4 | e6 | 5.000 s | 16.394 s | 1.963 s | 2.55× |
| Takeback, 2.Nf3 | Nf6 | 11.750 s | 42.825 s | 5.001 s | 2.35× |

Combined simulated search time fell from 74.327 s to 8.808 s
(8.44× faster). The [first interpreter](rv32/h8s-esp-emu-baseline.csv)
took 79.222 s. Cache latency and sustained speed on a physical P4
remain unmeasured.

The separate differential build replayed 270,878,661 native guest
instructions through the interpreter in the takeback game. It compared
PC, ER, CCR, internal RAM and elapsed clocks at every return to Rust.
The one-instruction sweep exercised 46,949 first-word encodings with
native execution for at least one of three register and flag patterns.
The other cases include I/O, guard exits and unsupported forms.

```sh
work=$(mktemp -d)
tools=tools/vintage/rv32
BENCH_FEATURES=avr bash "$tools/build.sh" "$work/release"
for move in b1a3 g2g4; do
    python3 "$tools/run.py" "$work/release" "$FEMTOCHESS_ROMS" sdiamond --first-move "$move"
done
BENCH_FEATURES=h8-check bash "$tools/build.sh" "$work/check"
H8_OPCODES=1 qemu-riscv32 "$work/check/bench"
H8S_OPCODES=1 qemu-riscv32 "$work/check/bench"
H8S_GAME=1 qemu-riscv32 "$work/check/bench" sdiamond < "$FEMTOCHESS_ROMS/sdiamond.zip"
H8S_GAME=1 qemu-riscv32 "$work/check/bench" ssapphire < "$FEMTOCHESS_ROMS/ssapphire.zip"
python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
    --seconds 600 --vintage "$FEMTOCHESS_ROMS/sdiamond.zip" --out target/esp-emu/sdiamond
```

## References

The [Renesas H8S/2000 CPU description, section 2.4](https://www.renesas.com/en/document/mah/h8s2218-group-h8s2212-group-hardware-manual#page=95)
covers the register model. The part-specific map and vector assignments
come from [MAME's H8S/2312 implementation](https://github.com/mamedev/mame/blob/master/src/devices/cpu/h8/h8s2319.cpp).
The [Star Diamond](https://github.com/mamedev/mame/blob/master/src/mame/novag/sdiamond.cpp)
and [Star Sapphire](https://github.com/mamedev/mame/blob/e26608f19f9c8bf268453f40ec58982c82cb5cdc/src/mame/novag/ssapphire.cpp)
drivers document the hardware, chip layout and remaining controller gap.
The [Star Sapphire manual](https://s3.chesshouse.com/manuals/novag-star-sapphire-chess-computer-manual.pdf#page=12)
describes the level keys and move entry.
