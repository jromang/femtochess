# Vintage machines: the manifest and its tools

Each machine is described once, in [`catalogue/`](../../catalogue):

- [`machines.toml`](../../catalogue/machines.toml): the machines in the order the player sees them
  (names, year, maker, author, Elo, family, keys), the sockets and the cartridges. Its header says
  what each field means.
- [`levels.toml`](../../catalogue/levels.toml): the lists of levels, which machines share.
- [`roms.toml`](../../catalogue/roms.toml): the files of each ROM set, with their hashes.

`cargo xtask generate` writes from them `crates/core/src/vintage/programs.rs`,
`crates/romset/src/catalogue.rs` and `tools/installer/roms.json`, which nobody edits. `cargo xtask
policy` checks the manifest (each reference leads somewhere, nothing is left over) and compares the
three files.

See [cartridges, tapes and ARM images](home-computers.md) for the Atari 2600,
Master System and home computer drivers, their input devices, system ROM
requirements and limitations.

## Adding a machine

1. `fetch.sh DIR` downloads MAME's chess drivers and cartridge lists (`mame-files.sha256`) and
   Randy's `retro.ini` (levels and Elo ratings), each at a pinned commit and checked by its hash. To
   read a later MAME, change the commit in the script, then the hashes.
2. `python3 romsets.py DIR/src ROMS SET…` writes the set's entry for `roms.toml`, its files in MAME's
   `ROM_START` order with the hashes of yours, found by their CRC in `ROMS`, a folder of MAME zips.
   Cartridges use their software-list names. Leave the display artwork and speech samples out. Keep
   both chips for `ivanto`, since its banked sound ROM also holds executable code. The Blitz and
   Regency aliases use their parents' dumps.
3. Write its entry in `machines.toml`, at its place in the list, with a list of `levels.toml`: a new
   one, or that of a machine with the same levels. Then run `cargo xtask generate`.
4. Give its driver the set: a line in its family's `models!`, or a new module and its line in
   `FAMILIES` (`crates/retro/src/machines.rs`). The tests of `machines.rs` say what is missing.
5. Say what it is, `vintage-about-<set>`, in the six languages of `crates/i18n/locales`, and add a new
   family to a line of `tools/installer/vintage/history.txt`.
6. Record its games: `crates/retro/tests/it/golden.rs` says how.

`cargo test --release -p femtochess-retro --test it machines -- --include-ignored` then checks that every
machine of the registry answers from its set.

## Checking the H8 and cartridge boards

Set `FEMTOCHESS_ROMS` to a directory of per-machine ZIPs. Check the count printed by
`machines` because missing archives skip their games. To include the H8 instruction
tests, both colours, castling, en passant and promotion lines, run

```sh
cargo test --release -p femtochess-retro-cpu -p femtochess-retro --lib --test machines --test gk2000 \
  --test mm6 --test ivan --test novagh8 --test master_excalibur --test ggm --test intel02
```

The MM VI starts with an erased [93C56](https://github.com/mamedev/mame/blob/master/src/devices/machine/eepromser.cpp).
Takebacks restore the contents. Writes complete immediately and no EEPROM file is
saved on the card. The H8 machines play with the serial port disconnected and speech
disabled. The Grandmaster's two timed levels were measured with its own program.

The H8/300 core averaged 62 RV32 instructions per H8 instruction in a synthetic loop
of 16 instructions (44 states) compiled with `rustc -O` for `riscv32imafc-unknown-none-elf`.
The difference between 2,000 and 1,000 iterations under `qemu-riscv32 -one-insn-per-tb`
was 987,318 instructions.

For two ROM searches, we counted RV32 instructions under QEMU between 0.35 and
1.75 seconds of emulated time, using `opt-level=s`, fat LTO and `+zba,+zbb,+zbs`.
The GK 2000 (10 MHz, after 1.Na3) used 189 million instructions per emulated
second, down from 309 million. The Obsidian (16 MHz, after 1.g4 d5 2.f3,
simplified board I/O) used 310 million, down from 487 million. At 400 MHz,
real time requires an average of 0.47 and 0.77
instructions per clock respectively with a dedicated core. Actual throughput
depends on cache misses, branch stalls and other tasks on the P4.

The GK 2000 also polls the board using a stopped timer as scratch storage.
Over the same interval following entry of 1.e4, avoiding redundant timer
updates reduced the cost from 1,056 to 218 million instructions per emulated
second. This path matters even when the opening move comes from the book.

For the cross-machine RV32 measurements, the complete CSV and instructions
to repeat the experiments, see [the vintage benchmarks](rv32/README.md).

## Fidelity Elite Avant Garde 2265 and 2325

The [Elite 2265 measurements](rv32/corep4x/elite2265.md) compare the V2
and V3 with the 1 MiB versions using the same two pairs of ROM chips.
Keep the archive names `feagv4b.zip` and `feagv4a.zip`, respectively.

The [Elite 2325 measurements](rv32/corep4x/elite2325.md) compare the
68020 V6 and V7 at 20 MHz and the faster profiles from CB-Emu.
The [Elite V9 measurements](rv32/corep4x/elitev9.md) cover all four
programs running on the 68030 at 32 and 40 MHz.

## Mephisto Genius, 32 Bit modules and Berlin

The [Genius 68030 measurements](rv32/corep4x/genius66.md) cover v4.01, v4.00
and London at 33 and 66 MHz.

The [Mephisto 68020 measurements](rv32/corep4x/modular24.md) cover all three
Portorose revisions, Lyon, Vancouver and London at both clock speeds.

The [Berlin 68000 measurements](rv32/corep4x/berlin24.md) compare the
interpreter and RV32 compiler on three programs at both clock speeds.

## Fidelity Chess Challenger 1

The [CC1 measurements](rv32/corep4x/cc1.md) cover the original and
modified programs. The original shows 4G4E for d7d5. The modified
version displays the same move as d7d5 on the four digits.

## Conic Computer Chess 7012

The [7012 measurements](rv32/corep4x/conic.md) cover the original and
modified programs. Both use a chip called `c11485.u2`. The installer
identifies the image by its contents and keeps the archives separate.

## Saitek Corona II and Turbo King II

The [D++ measurements](rv32/corep4x/saitek-dpp.md) compare the modified
programs in CB-Emu with the original sets. Each pair shares one 32 KiB ROM.
The installer needs both chips of a version to offer it.

## Mephisto Milano and Nigel Short

The [accelerated CB-Emu profiles](rv32/corep4x/milano.md) use four
separate archives. Both 10 MHz Milano sets contain a file named
`milano10.bin`. The installer distinguishes v1.01 from v1.02 by content.

## Conchess Plymate Amsterdam

The [Amsterdam measurements](rv32/corep4x/conchess.md) cover the A2/4,
A2/5.5 and CB-Emu A2/8 profiles. The A2/8 set uses the single 32 KiB
image from MAME 0.254. Current MAME releases omit this set.

## Saitek OSA

The parallel Open Systems Architecture bus connects a second processor to
the Leonardo, Galileo or Renaissance. Import the host and module archives
together. The installer puts the 32 KiB host ROM first in each complete set.

- Analyst B uses Renaissance (OSA 1.5, `renaissa.zip`). On Galileo it
  replies as Black but stalls when asked to open as White at level E1.
- All other modules use Galileo (OSA 1.4, `galileo.zip`).

| Module | Set | Module ROM revision | Processor | Menu levels |
| --- | --- | --- | --- | ---: |
| Maestro A | `osa_maestroa`, `osa_maestroa2` | A1, A2 | R65C02 at 6 MHz | 9 |
| Maestro B | `osa_maestrob1`, `osa_maestrob2`, `osa_maestrob3` | B1, B2, B3 | R65C02 at 8 MHz | 9 |
| Maestro C | `osa_maestroc1`, `osa_maestroc2`, `osa_maestroc3` | C1, C2, C3 | R65C02 at 8 MHz | 9 |
| Maestro D | `osa_maestro`, `osa_maestrod2`, `osa_maestrodp`, `osa_maestrodpp` | D1, D2, D+, D++ | R65C02 at 8 MHz | 9 |
| Analyst B | `osa_analystb` | B | R65C02 at 8 MHz | 9 |
| Analyst C | `osa_analystc1`, `osa_analystc2`, `osa_analystc3` | C1, C2, C3 | R65C02 at 8 MHz | 9 |
| Analyst D | `osa_analystd1`, `osa_analyst`, `osa_analystdp`, `osa_analystdpp` | D1, D2, D+, D++ | R65C02 at 8 MHz | 9 |
| Brute Force | `osa_bforce` | SM18 B16 | H8/325 at 10 MHz (20 MHz crystal) | 1 |
| [Kasparov SPARC](sparclite.md) | `osa_sparc`, `osa_sparc512a` | 518, 512A | Fujitsu MB86930 at 20 MHz | 9 |

[Maestro A](https://github.com/mamedev/mame/blob/master/src/devices/bus/saitek_osa/maestroa.cpp)
uses 8 KiB of RAM and a single 32 KiB chip. [The later revisions](https://github.com/mamedev/mame/blob/master/src/devices/bus/saitek_osa/maestro.cpp)
use 16 KiB of RAM and two banked 32 KiB chips in U2, U3 order. D+ and D++
are post-production revisions.

Analyst B has a distinct U2 chip. The other seven Analyst versions use
the same ROMs as their Maestro counterparts. Each shared ZIP enables
both machines. Analyst C1–C3, D1, D+ and D++ read the corresponding
Maestro archives (D1 uses `osa_maestro.zip`). Both D2 modules read
`osa_analyst.zip`. Only the Analyst hardware maps the LCD controller.

Maestro, Analyst and SPARC use the PicoChess level charts. Brute Force offers
only E1, about five seconds per move in the timed test. The adapter checks
the level LEDs and the module's transfer requests during startup. This
detects a host that starts playing on its own. Optional book and endgame
cartridges are unsupported. The Analyst's LCD
controller is emulated internally. Moves come from the host board.

`leonardo::Machine::with_module` also accepts separate host and module
ROMs. The HD6303Y shares port 6 between the board sensors and module data.
Port 5 controls the strobe gate, acknowledgement latch and interrupt line.
Each access synchronizes both processors. The scheduler preserves short
strobe pulses and fractional cycles across slices. A takeback restores both
processors, the game state and the bus. SPARC can keep more recent entries
in its transposition table. The original serial OSA link
remains available separately.

With `FEMTOCHESS_ROMS` pointing to the installed sets, the following tests
exercise the menu levels, the three hosts and snapshot replay for every
available revision. Selected programs also exercise castling, en passant
and all four promotion choices. The [firmware measurements](rv32/README.md#saitek-osa)
include a takeback and a replacement move. The [Maestro trials](rv32/corep4x/maestro.md)
measure all twelve revisions on a physical CoreP4X. The [Analyst trials](rv32/corep4x/analyst.md)
cover all eight LCD modules. The [SPARC trials](rv32/corep4x/sparc.md)
compare revisions 512A and 518.

```sh
cargo test --release -p femtochess-app osa_menu_levels
cargo test --release -p femtochess-retro --lib --test leonardo --test machines osa
cargo test --release -p femtochess-retro-cpu -p femtochess-retro --all-features --lib --test machines sparclite
for set in osa_maestroa osa_maestro osa_analyst osa_bforce osa_sparc osa_sparc512a; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --out "target/esp-emu/$set"
done
```

## HMCS45, HMCS46 and HMCS47

The HMCS40 interpreter covers Pocketchess (`pchess`), Computachess II
(`cpchess2`), Electronic Trio (`electrio`), Kasparov Mk 12 (`mk12`) and
Pocket Micro De-Luxe (`pmicrodx`). Computachess II accepts all four
promotion choices. The other four adapters reject user underpromotions
before touching the board. Electronic Trio and Mk 12 select the chess
level via their RAM nibble at 0x18 after startup.

## HMCS400

The CXG Sphinx Junior (`sjunior`) runs on a Hitachi HD614140 at 8 MHz
with a keypad and a four-digit LCD. The Sphinx Royal (`sroyal`),
Granada (`granada`) and Supra (`supra`) share the same 8 KiB HD614042
dump. They use the 1988 4 MHz clock, a pressure board and coordinate
LEDs. The Royal has the second clock panel enabled on D12. The
installer can build all three sets from the Royal chip.

The interpreter models the two timers, interrupts, standby, the
memory-mapped stack and the ports used for play. External interrupt
inputs stay high. Serial transfers, sound and the separate chess clocks
are outside this implementation. All four adapters reject user
underpromotions before entering a move. See the [RV32 and firmware
measurements](rv32/README.md#hmcs400).

## Testing the Hitachi 4-bit machines

With `FEMTOCHESS_ROMS` pointing to the local sets, run the following
checks for 24 HMCS40 and 13 HMCS400 level options, special moves and takeback.

```sh
cargo test --release -p femtochess-app hmcs_menu_levels
cargo test --release -p femtochess-retro --test machines
for set in cpchess2 pchess electrio mk12 pmicrodx sjunior sroyal granada supra; do
    python3 tools/esp-emu/run.py --scenario game --no-radio --na3 \
        --vintage "$FEMTOCHESS_ROMS/$set.zip" --out "target/esp-emu/$set"
done
```

The [H8S/2000 notes](h8s.md) cover the Novag Star Diamond pressure board,
the Star Sapphire touchscreen protocol and the tests for both ROMs.
