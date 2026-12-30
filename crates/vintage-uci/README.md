# FemtoChess Vintage

Run a vintage chess computer in a UCI chess GUI without a CoreP4X, USB driver or
network connection. Each process owns its machine. Two entries in the GUI can
point to the same executable and play against one another.

## Installation

1. Extract `FemtoChess-Vintage-Windows-x64.zip` or
   `FemtoChess-Vintage-macOS-universal.zip` into a permanent folder. The Mac
   executable contains both Apple silicon and Intel code. The packages have no
   publisher signature or Apple notarisation. Check the source of the download
   before opening it.
2. In your GUI, add a local UCI engine. Select `femtochess-vintage.exe` on
   Windows or `femtochess-vintage` on macOS. The program waits for commands on
   standard input. It has no window of its own.
3. Try the default MicroChess against Turochamp. Add the executable a second
   time, change **Machine** to `turochamp`, give each entry a distinct name
   and leave **Level** at 0. Start with **Speed** set to `fast` and two minutes
   per player plus a second per move. Save the game as PGN in the GUI.
4. For a ROM machine, set **ROMFolder** to the absolute path of the folder
   containing your own ZIP archives. Enter the path without quotes, including
   any spaces. Leave the archives zipped. A blank setting uses the
   `FEMTOCHESS_ROMS` environment variable or the `rom` folder in the working
   directory. The host checks the contents against the FemtoChess catalogue
   on first search. No ROMs are included.

## Choosing a machine

**Level** is an index in the FemtoChess level list. Zero selects the default
in the table. The GUI shows the maximum across all machines. After switching
machines reset the level to zero or choose a supported index.

| Machine | Required file | Levels | Default | Starting position | Promotions |
|---|---|---|---|---|---|
| microchess | Built in | 1–3 | 3, Normal | Standard | Limited by available piece slots |
| turochamp | Built in | 0 only | 0 | Standard or legal chess FEN | All pieces |
| mm4 | mm4.zip | 1–10 | 1 | Standard | Piece selection on the keypad |
| mm5 | mm5.zip | 1–10 | 1 | Standard | Piece selection on the keypad |
| rebel5 | rebel5.zip | 1–8 | 1 | Standard | Piece selection on the keypad |
| avcc | avcc.zip | 1–9 | 1 | Standard | Queen only |

Use the full move history from the starting position for opening suites.
The host accepts `position startpos moves …` or a six-field `position fen …`
followed by optional moves, up to 1,024 plies. A ROM may refuse a history
that it cannot reproduce, including moves made for its own side. Only
Turochamp accepts an arbitrary initial FEN. Chess960 is unsupported.

## Clocks and interruptions

- **fast** lets the emulator run as quickly as the CPU allows. **real** paces
  thinking at the original rate. **live** also advances the ROM machine
  between turns where supported. MicroChess treats live as real. Turochamp
  runs its own fixed search at host speed in all three modes.
- The selected level controls thinking. The host accepts `wtime`, `btime`,
  `winc`, `binc`, `movestogo` and `movetime` in UCI units. The earlier of
  the moving side's remaining time and the per-move limit ends the search.
  Leave room for ROM loading, replay and the GUI. A vintage computer can
  lose on time. For comparable results record the machine, level, speed,
  host and number of concurrent games.
- A bare `go` waits for the machine. With `go infinite` the host holds the
  result until `stop`. Stop before changing options or positions. Use
  `ucinewgame` for a fresh machine with the same options. Pondering,
  depth or node limits, restricted move lists and analysis lines are unsupported.
- A legal answer is `bestmove` followed by a move. Otherwise read the
  preceding `info string` before interpreting `bestmove 0000`. The identifiers
  are `error` for a rejected search, load failure or timeout, `stopped` for an
  interruption before a reply, `game over` for a finished position, and
  `resign` when the vintage adapter gives up, including a historical program
  choosing an illegal move. Some GUIs present all null moves as losses.
  Host diagnostics go to standard error. A rejected machine, speed or level
  must be corrected before play.

## Example with Cute Chess

From the folder containing the engine, with the two archives in your
configured ROM folder, run this as one command on macOS. On Windows replace
both occurrences of `./femtochess-vintage` with `femtochess-vintage.exe`.

```sh
cutechess-cli -engine name=MM4 cmd=./femtochess-vintage option.Machine=mm4 -engine name=Rebel cmd=./femtochess-vintage option.Machine=rebel5 -each proto=uci tc=120+1 -games 2 -repeat 2 -maxmoves 100 -pgnout vintage.pgn
```

For a source build run `cargo build --locked --release -p femtochess-vintage`.
With the four archives available, `cargo test --locked --release -p femtochess-vintage -- --include-ignored`
also checks both colours against the recorded vintage games.
