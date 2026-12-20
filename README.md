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
cargo run -p femtochess-sim -- --port /dev/ttyACM0  # with a real board on a serial port
cargo run -p femtochess-sim -- --board certabo      # the first Certabo plugged in (eboard, certabo, chesslink, chessnut)
cargo run -p femtochess-sim -- --snapshots DIR      # a scripted game, screens saved as PPM
cargo run -p femtochess-sim -- --vintage-demo DIR   # the vintage opponents' picker, walked through
cargo run -p femtochess-sim -- --capabilities-demo DIR --without wifi,audio  # a device without them
cargo run -p femtochess-sim -- --time-demo DIR      # the time: unknown, set by hand, at rest, its settings
cargo run -p femtochess-sim -- --screens-demo DIR   # the rarer screens: the board's link, the game's buttons, pairing, Lichess's failures
cargo run -p femtochess-sim -- --tutor-demo DIR     # the tutor: a blunder taken back, a mistake kept, the game's PGN with its comments
cargo run -p femtochess-sim -- --update-demo DIR    # an update found, downloaded and installed, from a server on this PC
```

`--without wifi,ble,audio,eboard,card` gives the simulator a device that lacks these parts, and
`--failed …` one that has them but whose drivers did not start: the screens grey what needs them,
with the reason ("No Wi-Fi on this device", "The radio module did not start"), as on a board.

In the emulated e-board's window, click a piece to lift it and a square to put it down; the
start position starts a new game (turned round: you play Black). Unplug pulls its cable out, as
a board that drops: the game's clock waits until it is plugged back in, and the game goes on from
what the board then shows (a move made meanwhile is played). A real board unplugged is looked
for again every second.

Besides the USB e-board, FemtoChess reads Certabo's boards (and the occupancy-only boards that
speak their protocol, such as Tabutronic's Sentio), Millennium's ChessLink module and Chessnut's
boards. Their protocols are ported from PicoChess (`crates/eboard-proto`: `certabo`, `chesslink`,
`chessnut`), each behind one interface: the application gets the same whole positions from all,
and asks for the same lights. A board is recognised by its USB IDs (`crates/platform/src/usb.rs`);
when they are a USB-serial chip's own (Silicon Labs' CP210x, FTDI's, WCH's CH34x), the reader
probes it as PicoChess does: it listens (a Certabo talks by itself), then asks a ChessLink for
its version and an e-board for its trademark. A Certabo first learns its pieces' RFID chips on the
starting position (its lights show where the pieces go; extra queens on d3 and d6 if you have
them), then reports positions once the starting position is seen. A board that senses occupancy
only has its game followed from the occupied squares and the legal moves, as PicoChess does (its
pawns promote to a queen). The boards' lights show the engine's move to play, the squares of a
board shown wrong, the hint, and, with the Pegasus emulation, what the phone app asks to light.

In the simulator, `--port` opens a serial port at the line its USB IDs call for (a port of unknown
IDs is taken for an e-board at 9600 baud), and `--board KIND` names the board instead; `--board`
alone opens the first one plugged in. A Chessnut is a HID device: on Linux its `/dev/hidrawN`,
readable by the user (Chessnut's EasyLinkSDK gives a udev rule in `fix_permissions_linux`).

The application itself is one crate for the boards and the simulator, `crates/app`: the e-board's
events and the screen's touches given to the game's session, the engines and their books, the
endgame tables, the voices and sounds, the preferences, the games saved and the game in progress
kept, Lichess, Wi-Fi and the computers of the network. It knows the hardware only through the
traits of `crates/platform`, and does without what a board declares it lacks (no e-board link:
the board is lost; no Wi-Fi: no Lichess); the screens grey what needs it, saying why, and the
preferences that need it (the computer of the network, the strong opponent it plays) are kept as
they are, for another device or for when it comes back (Wi-Fi up late starts its services). The
simulator is one more board: its own parts are the PC's (folders for the SD card, the NVS and the
secrets, the sound card, BlueZ, serial ports and the emulated e-board, the windows), its command
line and its scripted runs.

The device's screen is one crate for the boards and the simulator, `crates/ui`: its Slint UI, the
model's views drawn on it, its touches turned into commands, and the drawing into memory with
Slint's software renderer. Its glyphs are rendered when it is built, from the fonts it bundles
(`crates/ui/ui/fonts/`, made by `uv run tools/fonts/subset.py`): every character of the text
fonts, as signed distance fields, so that nothing is rasterised at run time, on the board or on
the PC. The simulator's scripted runs (`--snapshots`, `--lichess-demo`, `--vintage-demo`,
`--capabilities-demo`, `--time-demo`, `--screens-demo`, `--tutor-demo`, `--update-demo`) draw with no window, at 480 × 480 into a
16-bit RGB565 buffer like the board's: their snapshots are the board's pixels. They leave the card
as they found it.
`cargo run --release -p femtochess-ui --example start_screen` draws the board's boot screen and
prints its time and checksum.

Every game is saved as PGN in `games/` of the folder that stands for the SD card
(`~/.local/share/femtochess/sd`, or `--sd DIR`): when it ends, when a new game replaces it, and
when the simulator closes. Its file name and its `Date` are the local date and time in the time
zone of the settings (Settings › Date and time, Europe/Paris by default), with the standard
`UTCDate` and `UTCTime` tags; the board's clock keeps UTC. The zones are a table of common cities,
each with its POSIX rule, read in Rust (`femtochess_core::zones`), never from the host's zone.

The device starts on Home, its root whenever no game is in progress: after a game, and when the
clock at rest wakes. Its Play card opens New game (the opponent and the clock it would start are
written on it), its tiles Gaia's analysis (for once: back on Home, the mode is as it was; the
board's white queen on c5 and Settings › Mode choose it for good), Lichess, the puzzles (not yet)
and the settings, each greyed with the reason when the device lacks what it needs. The board
stays the main command: the starting position set up starts a game, a move played shows it, the
board's settings apply from Home too. Home's top bar shows the time and the date ("--:--" until the clock is set: by the
network's time on the board, or by hand in the settings). Out of a game, after 2 minutes without a
touch or a piece moved (1, 2, 5 minutes or never in the settings), the clock at rest shows the time
in large type. Touch it to return to Home or move a piece to play.

After 10 minutes of inactivity the CoreP4X turns off its backlight. The simulator shows a black
screen. The first touch only wakes the screen. A move on the board wakes it and is played normally.
Settings › Date and time › Turn screen off sets the delay independently of the clock at rest.
Both timers start at the last interaction. Choose Never to leave the screen on, or set
`screen_off` under `[device]` in `settings.toml` to 1–60 minutes or `"never"`.
Games in progress, active analysis and updates keep the display on.

The simulator's clock is the PC's, or an offset over
it once set by hand (`--clock unset` starts without a time).

The game in progress is also kept after each move where a power cut cannot lose it (the board's
NVS; on the PC, `~/.local/share/femtochess/state/`). Switched on again, the game goes on if the
board shows it; otherwise the screen offers to resume it (the pieces to put back are then shown)
or to start a new game.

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

The moves are said aloud by the voices of [PicoChess](https://github.com/JohanSjoblom/picochess),
recorded by its contributors in Dutch, English, German, Spanish, French and Italian.
`tools/voices/convert.py` makes them into packs (`voices/nl-dirkjan.opus` and its index, about
800 KB a voice: see [tools/voices](tools/voices/README.md)) and `tools/voices/import.sh PACKS
~/.local/share/femtochess/sd` copies them to the card; each sentence decodes only its clips
(pure-Rust `opus-pure`). Settings › Voice lists the card's voices of the screens' language by
their names, and the voice follows the language; `--voice nl-dirkjan` picks one (an older `en-m`
or `fr-f` becomes the card's first voice of that language and gender), and
`cargo run -p femtochess-sim --bin femtochess-sounds -- --say nl-dirkjan` lets you hear it. By default only what needs attention is heard
(the engine's move, check, a wrong board, the end of the game); `--sounds all` adds every move,
`--sounds off` silences them. `cargo run -p femtochess-sim --bin femtochess-sounds -- --play`
plays each sound in turn.

### Strong opponent

The New game screen's *Strong* opponent is Gaia, Jean-François Romang and David Rabel's engine
([gaiachess](https://github.com/jromang/gaiachess), GPL-3.0-or-later), at full strength, in the
same process as the rest (`crates/gaia`), built as for the board (its `embedded` option: tables
sized for the ESP32-P4, its protocol lines handed to FemtoChess) and with the board's network,
GaiaNet P4-B (its `nnue-p4` option: 16 mirrored king buckets of 768 inputs, a first layer 256 wide
in 8-bit weights, 3.2 MB; its plain-Rust kernels, the P4's, on the PC too). Its openings vary with
the Polyglot book chosen for the engines. It needs its network on the card, in the simulator as on
the board: `engines/gaia/gaianet-p4b-n3200.bin` (3.2 MB, trained for 3,200 superbatches; it
replaced n800, the first network trained for the board); without it, or with a file that is not a
P4-B network, the button stays greyed. `--engine gaia` starts with it. Kernels for the P4's SIMD
instructions: #83.

Gaia uses an 8 MiB transposition table in the simulator. The CoreP4X release reserves
[PSRAM for compressed resources](boards/corep4x/README.md#compressed-resources) and uses
4 MiB for Gaia's table alongside the 2 MiB vintage JIT arena. Gaia also needs about
4.5 MiB of histories and search data, a 3.1 MiB network and its stack. Maia uses about
21 MiB in f32 or 6 MiB in int8, the board's format (#155, `crates/maia3/README.md`). A
board says whether they fit together (`Capabilities::maia_and_gaia`): the PC and the CoreP4X do,
the CoreP4X since its Maia is in int8; Maia then stays beside the analysing Gaia (a hint, the
analysis modes, Home's Analyse, the tutor's judge), and a Maia of the tutor's own beside a Gaia
opponent. Gaia is built and searches on a thread of its own (`gaia`), whose stack the board sizes
and places in PSRAM: Gaia builds its search's data on the stack (375 KB) and searches deep (up to
320 KB measured). On a board where they would not fit, **one big engine at a time**: the
analysing Gaia takes Maia's place during a game against Maia, Maia dropped before Gaia is built
and read again from the card once Gaia is done (the hint given, the engine no longer watching) or
when it must play, Gaia dropped first. A change of opponent drops the old engine before it builds
the new one, and one Gaia is never built beside another. A Gaia opponent is its own analyst; the
vintage machines and the provisional engine are small and stay. On the PC Maia reads in 4 to 8 ms
and Gaia builds in 1 to 6 ms; on the board the card's SPI link makes it seconds
(`boards/corep4x/README.md`, "The engines: memory, stacks and load times").

### The tutor

Settings › Tutor (off by default, as PicoChess's tutor) watches the player's moves and judges them
as PicoChess's PicoTutor does: a move far worse than the best is a mistake (`?`, more than 1.5
pawns lost) or a blunder (`??`, more than 2.5), and stops the game on the tutor's screen: the
evaluation before and after, a small board with the threat or the better move, why the move is
bad ("loses a piece", "allows mate"…), how many players of your rating play it, and *Take back*
(the game's takeback, the board then set back) or *Keep it*. The voice says it with PicoChess's
tutor clips. A dubious move (`?!`) is only said and shown in the game's news; the good marks
(`!!`, `!`, `!?`) only go into the saved game. Its second level adds, after each of your moves,
the share of players of your rating who play it, in the game's news. Every saved game gets the
marks as NAGs and short comments (the evaluation, the better move, the players' share) with the
better line as a variation, which Lichess's import reads. Never in an online game, nor while a
phone app uses the board, nor while Gaia shows its own view (the analysis, kibitz and ponder
modes); in Observe it judges both players.

The judge is Gaia (or the computer of the network in its place): it analyses your position while
you think (three lines, to depth 14), never while the opponent searches, and judges a move among
its lines at once; one outside them by the score after it, from the opponent's own search when
Gaia plays, else from a short search of its own once the opponent has answered. The players'
share comes from the card's opening tree (your rating's band) while it knows the position, else
from Maia (its probabilities for your rating against your opponent's). The PC and the CoreP4X
hold Maia and Gaia together (Maia in int8 on the board), so the tutor is whole on both. On a board
where they would not fit, there is no verdict against Maia (but a computer of the network's), and
against the others the share comes from the tree only: Settings › Tutor says what is missing.
`--tutor-demo DIR` plays a game with a blunder taken back and a mistake kept, and writes its PGN.

### Updates

With Wi-Fi up and out of a game, FemtoChess looks for a new release once a day; Settings › Updates
looks at once, and shows the firmware's version. A release is a signed manifest (`crates/sdpack`),
compared with the card's record (`femtochess/pack.json`, which the web installer writes). Nothing
is downloaded or installed without the player's yes (`crates/update`): the firmware's image goes
to `update/femtochess.bin`; the card's new and changed files take their places once every one of
them is checked; the items new in a release are offered, never imposed; the player's own files
(games, settings, ROMs, endgame tables) are never touched. The card's files are used from the
next start, and the firmware is installed as the board restarts (on the CoreP4X, the next step
of #58). The simulator pretends the install: it logs it, and its next run has the new version.
`--update-base URL --update-test-key` takes releases from a test server, and `--update-demo DIR`
runs a whole update against a server of its own, on a scratch card.

### Vintage opponents

The New game screen's *Vintage* opponent is one of about 350 historical chess programs
(`crates/retro`): Turochamp (1948) and MicroChess (1976) built in, and the dedicated chess
computers of 1977–2009 from **your own ROMs**. A card opens the picker: *Recent* (the last
machines and the starred ones), *Strength* (− and + around an Elo, the nearest machines first)
and *Maker*; one row per program, its versions a level down. − and + choose the level, shown with
its pace on the original machine ("Level 3 · 30 s a move"), and the clocks follow that pace, as
on the machine. `--engine` with a MAME set (`mm5`, `supercon`, `fexcelp`…) starts with it;
`--vintage-demo DIR` walks through the picker.

- **The machines**: Mephisto (Hegener + Glaser: the first Mephistos, MM I to MM V, B&P, Rebel,
  Mondial, Polgar, Academy, Milano, Monte Carlo, Europa, Lang's Amsterdam to London on the
  modular boards, Berlin, Genius and the tournament machines), Fidelity (Chess Challenger 1 to
  10, Sensory 6 and 8 to 12, Champion, Prestige, Elite, Excellence, Par Excellence, Designer, Elegance,
  Excel 68000, Elite Avant Garde up to the V11, Chesster), Novag (Super Sensor IV,
  Constellations, Super Expert and Forte, Savant, Primo, VIP, Diablo, Scorpio, the Robot
  Adversary), SciSys and Saitek (Boris Master's Delta-1, Chess Traveler, Mark V and VI, Super
  System, Superstar, Turbostar, Leonardo, Galileo, Renaissance, Stratos, Turbo King, Simultano,
  Corona), CXG and Newcrest (Sphinx, Galaxy, Dominator, Commander, Chess 2001), Applied
  Concepts' Boris and Prodigy, AVE's ARB with Sargon 2.5 to 4.0, Conchess, the GDR's
  Chess-Master and SC 2, the Soviet Elektronika IM-01 to IM-05 and Debut-M, Elektor's AVR-Max,
  and more. `preferences::VINTAGE` lists them all; `femtochess_core::vintage` gives each one's
  maker, author, year and Elo (Randy's catalogue for PicoChess).
- **Your ROMs**: MAME's sets in `engines/retro/` on the card. The web installer and
  `cargo run -p femtochess-sim --bin femtochess-roms -- FILE|FOLDER|URL [--sd DIR]` put them
  there from whatever you have (a set, a collection, zips within zips); only the files FemtoChess
  knows are kept, each checked by its SHA-256 ([`tools/installer/roms.json`](tools/installer/roms.json)).
  For Sensor Chess, import the base ROM with the Strong Play, Classical Style Super Strong or
  Hyper Modern Super Strong cartridge. The SC6 and Challenger Advanced Chess cartridges each
  work on their own. Importing the Turbo 16K and Conquistador ROMs also installs the 8 MHz
  Companion III and Team-Mate respectively. One CXG Sphinx Royal chip supplies the Royal,
  Supra and Granada sets. The Sphinx Junior needs its own ROM. For the [Saitek OSA
  modules](tools/vintage/README.md#saitek-osa), import Galileo together with Maestro A,
  Maestro D, Analyst D, Brute Force or [Kasparov SPARC](tools/vintage/sparclite.md).
  No ROM is in this repository.
- **The emulation** follows MAME's drivers (BSD-3-Clause) and plays each machine as Sandro
  Ronco's `mame-chessengine` interfaces do (BSD-3-Clause): pieces lifted and put down or squares
  pressed on the emulated board, keys typed, the machine's move read on its LEDs or display, a
  snapshot of the machine at each ply for takebacks. The CPU cores, in `crates/retro/src/cpu/`,
  follow MAME's: 6502 family (NMOS, M6504, G65SC02, R65C02, W65C02S), RCA COSMAC, Fairchild F8,
  Intel MCS-48, 8080 and 8086/V20, Zilog Z80, Hitachi HD6301/6303, HMCS40 and HMCS400,
  DEC T-11, Atmel AVR and Fujitsu SPARClite. The 68000 family runs on `rc-m68k`
  (GPL-3.0-or-later). Every CoreP4X firmware build includes the
  [RV32 JIT](tools/vintage/rv32/sram.md) for 68020–68040, H8, H8S, AVR8 and SPARClite.
  The CPU cores are written for the
  ESP32-P4's RV32IMAFC (no allocation, no 64-bit division or double-precision arithmetic per
  instruction); `femtochess_retro::machines` builds any machine from its set.
- **Levels** are Randy's catalogue for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), measured
  on the emulator where it has none.
- **Tests**: `cargo test --release -p femtochess-retro` plays games with every machine whose ROMs
  are on the card (`$FEMTOCHESS_ROMS` points elsewhere): both sides, every level, takebacks,
  and promotions. `--test machines` checks the reply to 1. e4 for every set. For the SC6, Challenger
  Advanced Chess, the three Sensor Chess cartridges, Companion III and Team-Mate it also checks
  both castlings, en passant and promotions. Only the last two accept a player's choice of rook,
  bishop or knight here. The other five adapters stop following the game on an underpromotion.
  The four [HMCS400 Sphinx machines](tools/vintage/README.md#hmcs400) promote to queens.
  Their tests cover castling, en passant and promotion on the keypad and pressure board.
- **Turochamp 1948** is a port of PyTuroChamp's reconstruction (public domain) that plays the same
  moves (`crates/retro/tests/turochamp.tsv`, made by `tools/turochamp/golden.py`); **MicroChess
  1976** is Peter Jennings's original KIM-1 binary (MIT licence, Copyright 1976 Peter Jennings,
  benlo.com) on an emulated KIM-1.

Names and brands (Mephisto, Fidelity, Novag, Saitek, SciSys, CXG and the others) belong to their
owners; FemtoChess is not affiliated with them.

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

Maia also runs in int8 (#155), for the ESP32-P4's PIE: a quarter of the memory (5.1 MiB of weights
instead of 19.9), matching the human moves as well as in f32. `femtochess-maia3 quantize` makes its
weights file (5.4 MB) from the f32 one; `--engine maia3-5m-int8` plays it (that file, else the f32
one quantized at load). The f32 network stays the default. Its arithmetic, accuracy, memory and
speed: [crates/maia3/README.md](crates/maia3/README.md).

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
| The translations' engine (`crates/i18n`): `fluent-bundle`, `fluent-syntax`, `fluent-langneg`, `intl-memoizer`, `intl_pluralrules` (CLDR's plural rules), `unic-langid` | Project Fluent (Mozilla), Zibi Braniecki and contributors | Apache-2.0 OR MIT |
| Screen fonts (`crates/ui/ui/fonts/`) | Noto (Google Fonts), DejaVu | SIL OFL 1.1; Bitstream Vera licence |
| Voices (`tools/voices` makes them into packs) | PicoChess, recorded by its contributors (Alan Cooper, Christina ten Thij-Mucciaccio, Jan-Niclas Hartl, Luigi Vogliobene, Santiago Torres, DirkJan Dekker and others) | as distributed by PicoChess |
| Opening names | lichess-org/chess-openings | CC0 |
| Opening books | PicoChess | as distributed by PicoChess |
| The CoreP4X's power management and I/O expander drivers (`boards/corep4x/components/m5stack_chips/`), I2C bus tools and clock driver (`boards/corep4x/components/m5stack_tools/`), its bring-up sequence (`boards/corep4x/src/board.rs`), its LCD's and touch panel's set-up (`boards/corep4x/components/m5stack_display/femtochess_display/shim.c`), its sound's set-up (`boards/corep4x/components/femtochess_audio/shim.c`, from the factory firmware's audio tools), and its C6 module's reset (`boards/corep4x/components/femtochess_net/shim.c`) | M5Stack: M5PM1, M5IOE1, the board's factory firmware (M5CoreP4X-UserDemo) | MIT |
| The I2C bus component the CoreP4X's tools use (fetched at build time) | Espressif: esp-iot-solution's `i2c_bus` | Apache-2.0 |
| The CoreP4X's LCD and touch panel drivers (`boards/corep4x/components/m5stack_display/`: `esp_lcd_st7102` with the panel's initialisation sequence, `esp_lcd_touch_cst3xx`) | M5Stack, the board's factory firmware (M5CoreP4X-UserDemo), from Espressif's ST7102 driver and Waveshare's CST3xx driver | Apache-2.0 |
| The touch panel component those drivers use (fetched at build time) | Espressif: esp-bsp's `esp_lcd_touch` | Apache-2.0 |
| The CoreP4X's USB host library and its class and chip drivers (fetched at build time) | Espressif: esp-usb's `usb`, `usb_host_cdc_acm`, `usb_host_cp210x_vcp`, `usb_host_ch34x_vcp`, `usb_host_ftdi_vcp`, `usb_host_hid` | Apache-2.0 |
| The CoreP4X's audio codec driver (the ES8311's, and its I2C and I2S interfaces; fetched at build time) | Espressif: esp-adf's `esp_codec_dev` | Apache-2.0 |
| The CoreP4X's link to its C6 module, the Wi-Fi API over it, and mDNS (fetched at build time) | Espressif: `esp_hosted` (esp-hosted-mcu), `esp_wifi_remote` with `wifi_remote_over_eppp`, `eppp_link` and `esp_serial_slave_link`, `mdns` | Apache-2.0 |
| The CoreP4X's Bluetooth LE host (built with ESP-IDF: its `bt` component, host only, over `esp_hosted`'s HCI transport) | Apache Mynewt NimBLE, as Espressif maintains it in ESP-IDF | Apache-2.0 (with parts under the 3-clause BSD licence, its `NOTICE`) |
| The Chessnut boards' Bluetooth name and characteristics (`crates/eboard-proto`'s `chessnut`), and how a board is found, connected and subscribed to (`boards/corep4x/components/femtochess_ble/shim.c`) | PicoChess (`eboard/chessnut/protocol.py`, `eboard/ble_transport.py`); Chessnut's description of its boards' Bluetooth interface (Chessnut_eBoards) | GPL-3.0; the maker's documentation |
| The e-boards' USB IDs and serial settings (`crates/platform/src/usb.rs`) | PicoChess; Chessnut's EasyLinkSDK; cer2nut | GPL-3.0; MIT; GPL-3.0 |
| The Certabo, ChessLink and Chessnut protocols (`crates/eboard-proto`), the move debouncer and the occupancy-only boards' game (`crates/core`: `debounce`, `sentio`), and their tests' recordings | PicoChess (`eboard/`), itself partly from Dominik Schlösser's python-mchess; checked against Chessnut's EasyLinkSDK and the ChessLink protocol's description by Dave Woodfield (python-mchess's `magic-board.md`) | GPL-3.0; MIT; MIT |

