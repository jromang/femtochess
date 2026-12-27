# Vintage machines

- **The emulation** follows MAME's drivers (BSD-3-Clause) and plays each machine as Sandro
  Ronco's `mame-chessengine` interfaces do (BSD-3-Clause): pieces lifted and put down or squares
  pressed on the emulated board, keys typed, the machine's move read on its LEDs or display, a
  snapshot of the machine at each ply for takebacks. The CPU cores, in `crates/retro-cpu/src/`,
  follow MAME's: 6502 family (NMOS, M6504, G65SC02, R65C02, W65C02S), RCA COSMAC, Fairchild F8,
  Intel MCS-48, 8080 and 8086/V20, Zilog Z8 and Z80, Hitachi HD6301/6303, HMCS40 and HMCS400,
  DEC T-11, Atmel AVR and Fujitsu SPARClite. The 68000 family runs on `rc-m68k`
  (GPL-3.0-or-later). Every CoreP4X firmware build includes the
  [RV32 JIT](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/sram.md) for the 68000 family, H8, H8S, AVR8, SPARClite
  and [ARM2/ARM60](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/arm.md).
  The CPU cores are written for the
  ESP32-P4's RV32IMAFC (no allocation, no 64-bit division or double-precision arithmetic per
  instruction).
- **A game taken up again** (after a power cut, a change of level or of opponent) has to be gone
  through on the machine from the starting position, and nobody can make its own moves for it. It
  thinks over each of them (`crates/retro/src/follow/take_up.rs`). When it finds another move, it goes
  back to a copy, and the player's move is entered a little later, or its own is asked for before the
  end of its thinking: the move of a live machine depends on when the player made theirs. The session
  asks for this (`Effect::TakeUp`) before the search, the machine's clock stopped. A move not found
  is told (`EngineError::OtherGame`), and the game waits for another opponent or for moves taken back.
- **The registry**: `femtochess_retro::machines` builds any machine from its set, `rom::load_set`'s
  files checked against the catalogue. Each family of machines that share a driver is one line of
  its `FAMILIES`. The family's module declares its models with their MAME sets (`models!`), builds
  the hardware (`new`), says how it is played (`follow::Hands`), and what its levels are and how
  a game begins on it (`opponent::Program`, with `insert` for a machine that takes cartridges).
  One engine, `opponent::Opponent`, plays them all.
- **The chips and the hands**: a machine wires the chips of `crates/retro-devices/src/` (LED
  matrices, 6821, 6522, 6530, 8255, Z80 PIO, HD44780, PCF2112, boards of buttons or magnets, periodic
  interrupts, 7-segment digits) and holds no model of its own of them. How its moves are played and
  read is one of the four traits of `crates/retro/src/player/`, by the kind of board it has.
- **A new machine** of a known family is a line of its `models!`, and what sets its hardware apart.
  A new family is a module and a line of `FAMILIES`. The tests of `machines.rs` need no ROM: they
  check that each set is in one family, is in the catalogue, builds, and takes the
  levels offered to the player. What is said of the machine (its names, year, maker, levels,
  cartridges and ROM files) is written once, in the
  [manifest](https://github.com/jromang/femtochess/blob/main/catalogue/machines.toml) from which
  `cargo xtask generate` makes the tables of `core`, `romset` and the installer.
  [tools/vintage](https://github.com/jromang/femtochess/blob/main/tools/vintage/README.md) gives the
  steps; the last records the machine's games (`tests/it/golden.rs`).
- **Levels** are Randy's catalogue for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), measured
  on the emulator where it has none.
- **Tests**: `cargo xtask test --full` plays games with every machine whose ROMs
  are on the card (`$FEMTOCHESS_ROMS` points elsewhere): both sides, every level, takebacks,
  and promotions. `tests/it/machines.rs` checks the reply to 1. e4 for every set. For the SC6, Challenger
  Advanced Chess, the three Sensor Chess cartridges, Companion III and Team-Mate it also checks
  both castlings, en passant and promotions. Only the last two accept a player's choice of rook,
  bishop or knight here. The other five adapters stop following the game on an underpromotion.
  The four [HMCS400 Sphinx machines](https://github.com/jromang/femtochess/blob/main/tools/vintage/README.md#hmcs400) promote to queens.
  Their tests cover castling, en passant and promotion on the keypad and pressure board.
- **Turochamp 1948** is a port of PyTuroChamp's reconstruction (public domain) that plays the same
  moves (`crates/retro/tests/it/turochamp.tsv`, made by `tools/turochamp/golden.py`); **MicroChess
  1976** is Peter Jennings's original KIM-1 binary (MIT licence, Copyright 1976 Peter Jennings,
  benlo.com) on an emulated KIM-1.
