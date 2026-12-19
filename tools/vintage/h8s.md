# H8S/2000 and the Novag Star Diamond

The Star Diamond V1.04 (2003) is playable as `sdiamond`. The installer
recognizes the original 512 KiB chip in a user-supplied MAME archive.
The menu offers eleven level keys. B2 is the default when no key is set.

The Star Sapphire V1.01 is a startup test only. Its H8S program runs the
I/O initialization routine and polls P3 in a loop around 0001ec–000204
with the input pins high. Its second controller communicates over SCI0.
The controller firmware is undumped, and the protocol still needs traces
or documentation. The program is excluded from the playable catalogue.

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

The pressure-board follower drives the keys and squares, observes LED
duty cycles and reads promotion icons from LCD common 0. A referee game
checks the ROM's serial printout for en passant, castling, two knight
promotions and subsequent knight moves. Snapshots at both promotions
also check the machine's own choice of a queen via the LCD.

## Reproducing the checks

Set `FEMTOCHESS_ROMS` to a directory with the local archives. ROM tests
skip missing sets. The optional decoder test reads a local MAME
`src/devices/cpu/h8/h8.lst` through `H8_LST`. It expands the opcode masks
with zero extension data. It checks acceptance of 108,383 encodings
with the tested table. Separate tests check arithmetic flags, register
aliases, memory, stack frames, timers and serial transfers.

```sh
cargo test --release -p femtochess-retro --lib -- h8s sdiamond
cargo test --release -p femtochess-retro --test machines star_diamond
cargo test --release -p femtochess-app h8s_menu_levels
H8_LST="$MAME/src/devices/cpu/h8/h8.lst" cargo test --release \
    -p femtochess-retro --lib mame_h8s_encodings_decode -- --ignored --nocapture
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

The `h8-jit` feature, included in `vintage-jit`, enables both H8 cores.
Use the [protected firmware configuration](rv32/sram.md). The H8S backend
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
python3 tools/esp-emu/run.py --scenario game --no-radio --na3 --vintage-jit \
    --seconds 600 --vintage "$FEMTOCHESS_ROMS/sdiamond.zip" --out target/esp-emu/sdiamond
```

## References

The [Renesas H8S/2000 CPU description, section 2.4](https://www.renesas.com/en/document/mah/h8s2218-group-h8s2212-group-hardware-manual#page=95)
covers the register model. The part-specific map and vector assignments
come from [MAME's H8S/2312 implementation](https://github.com/mamedev/mame/blob/master/src/devices/cpu/h8/h8s2319.cpp).
The [Star Diamond](https://github.com/mamedev/mame/blob/master/src/mame/novag/sdiamond.cpp)
and [Star Sapphire](https://github.com/mamedev/mame/blob/master/src/mame/novag/ssapphire.cpp)
drivers document the hardware, chip layout and remaining controller gap.
