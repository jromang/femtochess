<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/logo/femtochess-white.svg">
    <img src="docs/logo/femtochess.svg" width="128" height="128" alt="FemtoChess: a chessboard on a chip">
  </picture>
</p>

# FemtoChess

A small standalone chess computer for USB electronic chessboards, running on an ESP32-P4 microcontroller.

Plug it into the board and play against a human-like engine or a strong one, use the board with phone apps over
Bluetooth LE, or play online over Wi-Fi without a phone.

Status: early development, nothing usable yet.

## Install

`tools/installer/` is a web page (Chrome or Edge) that flashes the firmware to an M5Stack CoreP4X
over USB and prepares its SD card: Maia-3's weights, the voices, the opening names, PicoChess's
opening books. See its README.

## Development

Everything except the hardware drivers builds and runs on a PC.

```sh
cargo test --workspace                              # the logic
cargo run -p femtochess-sim                         # the device's screen and an emulated e-board
cargo run -p femtochess-sim -- --port /dev/ttyACM0  # with a real e-board on a serial port
cargo run -p femtochess-sim -- --snapshots DIR      # a scripted game, screens saved as PPM
cargo run -p femtochess-sim -- --vintage-demo DIR   # the vintage opponents' picker, walked through
```

In the emulated e-board's window, click a piece to lift it and a square to put it down; the
start position starts a new game (turned round: you play Black).

The simulator draws with Slint's software renderer, as the board does, and with the fonts the
board bundles (`sim/ui/fonts/`, made by `uv run tools/fonts/subset.py`). The scripted runs
(`--snapshots`, `--lichess-demo`, `--vintage-demo`) draw with no window, at 480 × 480 into a
16-bit RGB565 buffer like the board's: their snapshots are the board's pixels. They leave the
card as they found it.

Every game is saved as PGN in `games/` of the folder that stands for the SD card
(`~/.local/share/femtochess/sd`, or `--sd DIR`): when it ends, when a new game replaces it, and
when the simulator closes.

The New game button opens the choices (opponent, Elo, colour, time control); they are kept in
`config/settings.toml` on the card, which can also be edited by hand (a wrong value falls back to
its default).

Maia plays its own openings. The other engines play theirs from a Polyglot book in
`books/engine/` of the card, where the installer puts PicoChess's 40 books and their list,
`books.ini`. The default is `h-varied.bin`, as in PicoChess. The book is chosen in the settings
(Opening book, in the list's order), or on the board as in PicoChess: the starting position with
an extra black queen on a3 … h3 picks one of the first eight books, on a4 … h4 one of the next
eight. `--book FILE.bin` forces one until another is chosen.
`cargo run -p femtochess-engines --example book -- FILE.bin e2e4` lists a book's moves.

A computer of the local network can lend its engine, for deep analysis and a stronger opponent:
`femtochess-bridge` serves a UCI engine installed there (Gaia, Stockfish…) and announces itself
over mDNS (`_femtochess-uci._tcp`). It has no chess of its own, only a small window (egui): what
it serves and to whom, the boards asking to pair, the engine's program and options, the paired
boards. About 7 MB as handed out (`--profile bridge`).

    cargo build --profile bridge -p femtochess-bridge
    target/bridge/femtochess-bridge --engine /usr/bin/stockfish --option Threads=8 --option Hash=1024

The options are the computer owner's: a board sets only MultiPV and the like, never a file's
path. On the board, Settings › Computer engine lists the computers found. The first time, the
board shows a six-digit code and the bridge's window asks to accept it if it shows the same; the
board then keeps a token (in its encrypted secrets) and, on each connection, proves it holds it
(an HMAC of the bridge's nonce): the token never travels again. The computer's engine plays in
Gaia's place (strong opponent, analysis, hints, Brain); Gaia on the card takes over when the
computer does not answer, and the computer is tried again 30 s later. Never in an online game.
Without a display, or with `--no-gui`, the bridge asks in its terminal. `--boards` lists the
paired boards and `--forget ID` unpairs one; its configuration is
`~/.config/femtochess/bridge.toml`.
`cargo run -p femtochess-remote --example ask -- HOST PORT BOARD_ID TOKEN` asks a bridge's engine.

`--ble` makes the simulator a Pegasus board over Bluetooth LE (Linux, BlueZ): a phone app
(DGT Chess for Lichess, Chess.com on Android, White Pawn…) then plays with the e-board, and the
moves the app shows with the board's lights are drawn on the screen. `--ble-name NAME` changes the
advertised name.

Wi-Fi is set up from a phone, never typed on the screen (Settings › Wi-Fi). The board opens its
own network and shows a QR code that the phone's camera joins; a page then opens on the phone,
lists the networks the board sees and takes the password (`crates/wifi`). A PC opens no network
of its own, so the simulator pretends: its set-up page is at the PC's address on port 8646, for a
phone on the same network, and any password of 8 characters or more joins.

The game screen and the PGN name the opening (ECO code and name), from the CC0 list of
lichess-org/chess-openings: `tools/openings/fetch.sh ~/.local/share/femtochess/sd` puts it on the
card as `books/openings.tsv`.

In analysis, the moves players of your rating band played most from the position, and their
share, come from the card's opening tree, `books/tree/lichess.otree` (else from Lichess's
explorer when signed in). `femtochess-otree` builds it from PGN games, such as the Lichess
database (CC0): rapid and classical games by default, their first 24 plies, the moves played 10
times or more, each with its wins, draws and losses by rating band and its players' mean rating.
Lichess's monthly files are also on Hugging Face as parquet (`Lichess/standard-chess-games`),
which `tools/otree/parquet_to_pgn.py` turns into small PGN files of the games the tree keeps:

    uv run tools/otree/parquet_to_pgn.py games/ data/year=2025/month=09/*.parquet
    cargo run --release -p femtochess-sim --bin femtochess-otree -- games/*.pgn

Files (`.pgn`, or `.pgn.zst` through `zstd`) are read twice and every count is exact: the first
pass sketches how often each move was played in 2 GB (`--sketch-mb`), the second counts in full
the moves that may be kept. The standard input (`zstdcat FILE.pgn.zst | femtochess-otree -`) is
read once in bounded room (`--max-entries`); past it, the rarest moves are dropped and the tool
says how short their counts may be. About 120,000 games a second; `--plies`, `--min-games`,
`--speeds blitz,rapid,classical`, `--source`, `--out FILE` or `--sd DIR` change the rest.

Sounds are synthesised in code (`crates/audio`).

The moves are said aloud by the voices of [rookstudio](https://github.com/jromang/fastchess-gui)
(made with Qwen3-TTS, Apache-2.0): `tools/voices/import.sh ~/repos/rookstudio ~/.local/share/femtochess/sd`
copies them to the card as they are (`voices/en-m.opus` and its index, about 430 KB a voice), and
each sentence decodes only its clips (pure-Rust `opus-pure`); `--voice fr-m` picks one, and
`cargo run -p femtochess-sim --bin femtochess-sounds -- --say fr-m` lets you hear it. By default only what needs attention is heard
(the engine's move, check, a wrong board, the end of the game); `--sounds all` adds every move,
`--sounds off` silences them. `cargo run -p femtochess-sim --bin femtochess-sounds -- --play`
plays each sound in turn.

### Strong opponent

The New game screen's *Strong* opponent is Gaia, Jean-François Romang and David Rabel's engine
([gaiachess](https://github.com/jromang/gaiachess), GPL-3.0-or-later), at full strength, in the
same process as the rest (`crates/gaia`), built as for the board (its `embedded` option: tables
sized for the ESP32-P4, its protocol lines handed to FemtoChess). Its openings vary with the
Polyglot book chosen for the engines. In the simulator it needs its network on the card: `engines/gaia/gaianet-t7-t8.bin`
(113 MB, from [jromanghf/gaiachess-networks](https://huggingface.co/jromanghf/gaiachess-networks));
without it the button stays greyed. `--engine gaia` starts with it. The board will need a smaller
network and its own build (#81–#83).

### Vintage opponents

The New game screen's *Vintage* opponent is a historical program (`crates/retro`); tapping its
name goes to the next one (a machine whose ROM is not on the card is greyed, saying how to add
it), and − and + choose its level, shown with its pace on the
original machine ("Level 3 · 20 s a move"; the Mephisto machines' levels follow Randy's
catalogue for PicoChess; the others were measured on the emulator). `--engine` with a program's
name (`turochamp`, `microchess`, or a machine's MAME set: `sargon25`, `mm5`, `supercon`…) starts
with it.

- **Turochamp 1948**, the program Alan Turing and David Champernowne wrote on paper: a port of
  PyTuroChamp's reconstruction (public domain) that plays the same moves.
  `crates/retro/tests/turochamp.tsv` holds the reconstruction's choices on 150 positions, made by
  `tools/turochamp/golden.py`. No opening book, as the original had none.
- **MicroChess 1976**, Peter Jennings's program for the KIM-1: its original 6502 binary
  (`crates/retro/src/microchess/`, MIT licence, Copyright 1976 Peter Jennings, benlo.com) runs on
  an emulated KIM-1 (the `mos6502` crate), with its own opening book (a Giuoco Piano). The tests
  play games through the KIM's keypad, as the manual says, and check that FemtoChess's adapter
  makes the same moves. `cargo run --release -p femtochess-retro --example microchess_speed`
  measures it: here about 0.1 s a move at its strongest level, which took about 100 s on the
  1 MHz KIM-1.
- **Sargon 2.5 1980, Sargon 3.5 1983, Sargon 4.0**, Dan and Kathe Spracklen's Sargon on AVE
  Micro Systems' Auto Response Board, the first board to see its pieces by magnets, from **your
  own ROMs**: the modules `sargon25.zip` and `sargon35.zip`, and Steve Braid's ARB V2 with
  Sargon 4.0, `arbv2.zip`. MAME's driver (`chess/ave_arb.cpp`, BSD-3-Clause): a 6502 at 2 MHz
  (a W65C02S at 16 MHz on the V2) with a 6522 VIA whose timers give the interrupts, the module's
  ROM mirrored, the magnets read a file at a time, 8 × 8 LEDs and a row of status LEDs. Played
  as Ronco's interfaces play it: pieces lifted and put down, the move read on the squares' LEDs;
  Sargon 4.0 is started with Options, d8 and Clear, and its announcements (both long diagonals
  lit) cleared. Sargon 2.5 and 3.5 always take a queen for the player's promotion. `cargo test
  -p femtochess-retro --test sargon` plays games with the ROMs.
- **Rebel 5.0 1986, MM IV 1987, MM V 1990**, Ed Schröder's programs for Hegener + Glaser's
  Mephisto modular board, from **your own ROMs**: MAME's sets `rebel5.zip`, `mm4.zip`, `mm5.zip`
  in `engines/retro/` on the card (each program is found by its CRC-32). The installer and
  `cargo run -p femtochess-sim --bin femtochess-roms -- FILE|FOLDER|URL [--sd DIR]` put them
  there from whatever you have, a file, a folder or a link: a MAME set, a collection of sets, zips within zips.
  Only the programs FemtoChess knows are kept, each checked by its SHA-256
  ([`tools/installer/roms.json`](tools/installer/roms.json)). An R65C02 at
  4.9152 MHz with its 600 Hz tick, the sensor board, LEDs, keys and LCD follow MAME's drivers
  (BSD-3-Clause); moves are played on the emulated sensors and read from its LEDs, as Sandro
  Ronco's `mame-chessengine` does. A snapshot of the machine at each ply takes back moves.
  MM IV and MM V also play from their HG 440 and HG 550 opening library modules when
  `hg440.zip` and `hg550.zip` are on the card (16 KB at `$4000`, as MAME maps the slot). Their
  own promotions are read on the display after INFO 1 (`Pr` and the piece), as Ronco's interface
  reads them.
  `cargo run --release -p femtochess-retro --example mephisto_probe -- mm5 ROM.bin` shows it at
  work: here about 38 times the real machine's speed. With the ROMs, `cargo test -p
  femtochess-retro --test mephisto` plays games against them (`$FEMTOCHESS_ROMS` points
  elsewhere).
- **Super Sensor IV 1981, Constellation 1983, Constellation 3.6 1984, Constellation Quattro
  1986, Super Constellation 1984**, David Kittinger's programs for Novag, from **your own ROMs**:
  MAME's sets `ssensor4.zip`, `const.zip`, `const36.zip`, `constq.zip`, `supercon.zip`. The
  Super Constellation: a 6502 at 4 MHz with its 488 Hz interrupt,
  the pressure-sensory board, 16 keys and 24 multiplexed LEDs follow MAME's driver
  (`novag/const.cpp`, BSD-3-Clause). As on the real board, a move is two presses, on the
  piece's square and on its target; the machine shows its own move square by square with the
  LEDs beside and below the board. Its levels are Randy's catalogue for PicoChess, from 5 s a
  move to 40 moves in 2 h. The others differ in their CPU (NMOS 6502, G65SC02, R65C02), clock
  (2 to 4 MHz), memory and interrupt, as MAME's driver says; their levels are taken as the Super
  Constellation's. Super Sensor IV always promotes to a queen and moves a castling's rook by
  itself. `cargo test -p femtochess-retro --test supercon` plays games with the ROMs.

- **Excellence 1985, Excellence 1987, Par Excellence 1986**, Dan and Kathe Spracklen's programs
  for Fidelity, from **your own ROMs**: MAME's sets `fexcela.zip`, `fexcel.zip`, `fexcelp.zip`
  (the Excellences on a G65SC102 at 3 MHz). The Par Excellence: An R65C02 at 5 MHz with its 600 Hz interrupt, a 74259 latch
  driving a 7442 decoder for the board, keys and 16 LEDs, follows MAME's driver
  (`fidelity/excel.cpp`, BSD-3-Clause); it is played like the Super Constellation, a move as two
  presses (`retro::pressure`). Its levels are Randy's catalogue, the machine's 6 to 11: 5 s a move
  to 40 moves in 2 h; the 1987 Excellence's follow them, the 1985 one's run from 5 s a move
  (level 1) to 3 minutes (level 7). An announcement (a mate found) flashes the c- or g-file LED
  and waits for Clear, which is pressed. `cargo test -p femtochess-retro --test fexcelp` plays
  games with the ROMs.

- **Glasgow 1984**, Thomas Nitsche and Elmar Henne's world microcomputer champion, `glasgow.zip`:
  MAME's `hegenerglaser/glasgow.cpp`, its four ROMs, the I/O at `$10000`, the keys read through a
  mux, the wait states that bring it to about 9.5 MHz. Its promotion is asked with INFO INFO 1.
- **Dallas 68020 1986, Roma 68020 1987**, `dallas32.zip`, `roma32.zip`: a 68020 at 14 MHz on
  `rc-m68k`'s family engine, 64 KB of RAM, the interrupt at level 4.
- **Amsterdam 1985, Dallas 1986, Roma 1987**, Richard Lang's world microcomputer champions, on
  the Mephisto modular board with a 68000 at 12 MHz, from **your own ROMs**: MAME's sets
  `amsterd.zip`, `dallas16.zip`, `roma16.zip`. MAME's driver (`hegenerglaser/amsterdam.cpp`,
  BSD-3-Clause) on the `rc-m68k` 68000 core (GPL-3.0-or-later): the two ROMs interleaved, the 50 Hz
  interrupt at level 5, the sensor board and the LCD of the 6502 machines (`retro::sensors`
  plays them all). The machine's move is read on its display (`C2C4`), as Ronco's interface
  does; levels are typed after LEV as it does (`8 00:05:00`). Randy's catalogue gives 10 levels,
  5 s a move to 40 moves in 2 h. About 48 times the real machine's speed here. `cargo test -p
  femtochess-retro --test lang` plays games with the ROMs and types every level.

FemtoChess is not affiliated with the owners of the Mephisto, Novag and Fidelity names.

### Maia-3 weights

The human-like engine needs Maia-3 weights, converted to safetensors. The web installer
(`tools/installer/`) puts them on the card (`engines/maia3/`) with the voices and the opening
names, from [jromanghf/femtochess-maia3](https://huggingface.co/jromanghf/femtochess-maia3). To
convert them yourself (Python tooling managed by [uv](https://docs.astral.sh/uv/)):

```sh
cd tools/maia3
uv run python convert.py --model maia3-5m --out ~/.cache/femtochess/maia3-5m.safetensors
```

The simulator looks for them on its card, then in `~/.cache/femtochess` (or
`$FEMTOCHESS_MAIA3_DIR`, where the golden tests look); without them it plays a provisional engine.
`cargo run -p femtochess-sim -- --engine maia3-5m --elo 1100` chooses the engine and its level.

## License

FemtoChess is free software under the GNU General Public License, version 3 or (at your option)
any later version, like PicoChess: see [LICENSE](LICENSE).

The Maia-3 port (`crates/maia3`) follows its reference implementation, CSSLab/maia3, under the
GNU Affero General Public License 3.0 or later ([its LICENSE](crates/maia3/LICENSE)). The
programs that include it, the simulator and the firmware, are therefore distributed under the
AGPL's terms as a whole, which section 13 of both licences allows.

What FemtoChess uses from others keeps its own terms:

| What | From | Terms |
|---|---|---|
| Maia-3 weights | CSSLab, University of Toronto | as published by the authors |
| Slint (the screens) | SixtyFPS GmbH | GPL-3.0 |
| Screen fonts (`sim/ui/fonts/`) | Noto (Google Fonts), DejaVu | SIL OFL 1.1; Bitstream Vera licence |
| Voices | rookstudio, made with Qwen3-TTS | Apache-2.0 |
| Opening names | lichess-org/chess-openings | CC0 |
| Opening books | PicoChess | as distributed by PicoChess |

