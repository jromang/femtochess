# Games, clocks and preferences

Every game is saved as PGN in `games/` of the folder that stands for the SD card
(`~/.local/share/femtochess/sd`, or `--sd DIR`): when it ends, when a new game replaces it, and
when the simulator closes. Its file name and its `Date` are the local date and time in the time
zone of the settings (Settings › Date and time, Europe/Paris by default), with the standard
`UTCDate` and `UTCTime` tags; the board's clock keeps UTC. The zones are a table of common cities,
each with its POSIX rule, read in Rust (`femtochess_core::zones`), never from the host's zone.

The device starts on Home, its root whenever no game is in progress: after a game, and when the
clock at rest wakes. Its Play card opens New game (the opponent and the clock it would start are
written on it), its tiles Gaia's analysis (for once: back on Home, the mode is as it was; the
board's white queen on c5 and Settings › Mode choose it for good), the recorded games, Lichess, the puzzles, the openings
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

Games lists the card's `games/` (`crates/ui-model/src/games.rs`): the games the board saved, then
the other PGN files, one of several games opening its own list. A file is read a game at a time
(`femtochess_core::record`), twelve rows at once, so that neither hundreds of files nor a large
one is read whole. Variations are left out, and a game stops before a move that is not legal
(Chess960 is not read). Replayed on the board, a game runs in the same session as the others, both
sides' moves shown as the engine's are, without a clock: another move is wrong, an earlier
position takes moves back. Taken over, it becomes a new game in which the player has the side
facing them, on new clocks. A replay is never saved, nor kept across a power cut; a game taken
over or analysed is once it has a move of its own.

"Move now" raises a flag the engine's search looks at: Gaia, Maia and a computer's engine stop
and give the move they have. A vintage machine has its own key pressed, the one that makes it play
the side to move, or another one on a few (CL then ENT on the 68000 Mephisto modules). The change
of sides is that same key, on the player's turn. Whether a machine takes it was found by playing
all of them on their ROMs, and is kept with the programs (`femtochess_core::vintage::keys`); the
others show neither button, nor do the machines with a cartridge, which were not tried:

    cargo run --release -p femtochess-retro --features key-survey --example keys -- ROMS

Once the sides have changed, the screen's board still shows the side at the bottom of the real
one, and the saved game says where the change was.

Puzzles reads `puzzles/lichess.puzzles` (`crates/puzzles`), which the installer puts on the card
([jromanghf/femtochess-puzzles](https://huggingface.co/datasets/jromanghf/femtochess-puzzles)), a
selection of the
[Lichess puzzle database](https://database.lichess.org/#puzzles) (CC0) that `femtochess-puzzles`
makes: the 1,000 best puzzles of each of 35 themes in every 100 points of rating, 399,729 in
17 MB.

    zstdcat lichess_db_puzzle.csv.zst |
        cargo run --release -p femtochess-tools --bin femtochess-puzzles -- lichess.puzzles

Setting up a position taken at random takes some 20 pieces. The next puzzle is the closest to the
board among up to 2,000 within 50 points of the level asked, or as many as 400 KB of the card
hold (some 0.3 s): 4 to 13 pieces with most themes (`cargo run -p femtochess-puzzles --example picks --
FILE`). While a puzzle is on the board the game session is suspended, and
`femtochess_core::puzzle` follows the pieces: another move counts once it has stood a second, a
hint or the solution counts as a failure, and any mate is right. The rating is Glicko-2's
(`femtochess_core::rating`), kept with the last 1,000 puzzles in `config/puzzles.toml`.

Openings trains a repertoire (`femtochess_core::repertoire`): a PGN file of the card's
`repertoires/`, all its games and variations merged into one tree (2 MB of text and 20,000 moves
at most; games from another position are left out), or a book of `books/engine/`. A line is a
branch up to the player's last move in it. Any move the file has for the player in a position is
right, transpositions included; another one than the line's leads to a line that has it. Lines
are asked for in this order: missed, never seen, then the oldest. No date is used, the time not
being always known. A line is known when all its moves were found, without help nor mistake, the
last time; `config/repertoires.toml` keeps that by line, so that the file can change. A book's
lines are drawn as they are played, by the moves' weights, ten moves of the player's at most;
nothing is kept of them. Puzzles and openings share `femtochess_core::exercise`, which follows
the pieces.

The New game button opens the choices (opponent, Elo, colour, time control); they are kept in
`config/settings.toml` on the card, which can also be edited by hand (a wrong value falls back to
its default).

A time control of the player's own (`crates/ui-model/src/custom.rs`) is kept for each kind, in
`custom_times`; `time` takes the same forms: `"25+10"`, `"40/75/15+30"`, `"45s"`, `"~45s"`,
`"depth 12"`, `"nodes 5000"`. A time a move on average (`~`) gives the engine a clock of ten moves'
time, and what it saved or overdrew until then: its own time management does the rest, Maia's
human-like one too. Neither side can lose on time.

For time odds, open the custom clock in game or tournament mode. Set the minutes for
both sides first, then select Black and adjust that side alone. Once the times differ,
the first minutes field controls White. Set the two times equal to link them again.
The profile stores White's minutes before Black's. For example, `20:1+3` gives White
20 minutes, Black one minute and both three seconds per move. With `40/20:1/30+3`,
each side also gets another 30 minutes on completing its own 40th move.

Exchanging sides exchanges the clocks with them. A saved game records the two controls
in `WhiteTimeControl` and `BlackTimeControl` in seconds. Equal times keep the usual
`TimeControl`. Time odds do not apply to depth, nodes or time per move. A vintage machine
with levels uses its selected level even when placing the pieces starts the first game
after power-up. A program without levels keeps the chosen clock. Lichess supplies the
clocks for online play.

Maia and vintage machines play their own openings. The strong opponent and
the provisional engine can play from a Polyglot book in
`books/engine/` of the card, where the installer puts PicoChess's 40 books and their list,
`books.ini`. The default is `h-varied.bin`, as in PicoChess. The book is chosen in the settings
(Opening book, in the list's order), or on the board as in PicoChess: the starting position with
an extra black queen on a3 … h3 picks one of the first eight books, on a4 … h4 one of the next
eight. `--book FILE.bin` forces one until another is chosen.
`cargo run -p femtochess-engines --example book -- FILE.bin e2e4` lists a book's moves.

In FemtoChess Web, Settings and New game offer three choices for each book.
The default draws by weight, with no minimum share or move limit. Highest
weight takes the first entry in file order if several share the top weight.
Entries for the same legal move count together for ranking and minimum
share. The denominator is the total legal weight before filtering.
For weights of 60, 30 and 10 a minimum of 20% leaves the first
two, drawn in a ratio of two to one. If all weights are zero, the default
draw is uniform, highest takes the first and a positive minimum excludes all.
The opening explorer still sees all the original legal entries.

The book label beside a reply shows its rounded share of the original
legal weight. It measures neither wins nor how often people play the move.
When all weights are zero, only the label appears. Confirming the suggested
move on the board adds the same note to the saved PGN. A different move
gets no note. A takeback removes the notes for the moves taken back.

In local practice, choose **Another reply** before placing the suggested
move or open the game menu immediately after placing it. Follow the board
corrections to undo a move already played, including any capture. The
counter shows how many distinct eligible replies you have seen. After the
initial draw, alternatives come in decreasing weight order, with ties in
file order. Each appears once. Changing the reply counts as assistance.
The clock keeps the time already spent and awards no extra increment.
Only the line you keep goes into the PGN.

The last book move is inclusive for both colours. With a limit of six,
Black can use the book on move six and White must search on move seven.
A position reached by another route
is eligible at its current move number. A takeback can put the game back
in range. If no entry qualifies, the engine searches. A profile stores
its own choices and applies them when the game starts. Older profiles
use the defaults. Online games receive no book suggestions.

## The player's files

| Where | What | Format |
|---|---|---|
| `config/settings.toml` | The settings | TOML, a comment for each value |
| `config/rating.toml` | The rating by the games played | TOML |
| `config/puzzles.toml` | The puzzles' rating, the last ones done | TOML |
| `config/repertoires.toml` | The lines known of the openings | TOML |
| `config/profiles.json` | The playing profiles | JSON |
| `games/*.pgn`, `repertoires/*.pgn` | Games and openings | PGN |
| The board's flash, `game` | The game in progress | TOML |
| The board's flash, `wifi` | The Wi-Fi networks | JSON |

The records are serde types (`femtochess_core::personal`), and are read leniently: a value that is
not valid, or a line that is not TOML, costs itself alone. The format of 0.2.0 to 0.2.9 is version 1,
which a file does not say; a later one writes its `version`, and a file of a version not known is not
read. `crates/core/tests/released/` holds what each release wrote: a change of format adds to it and
still reads it all.

`femtochess_storage::Storage` writes them. FAT cannot rename over a file, so the new one is written
to `NAME.part`, the old one becomes `NAME.replaced`, the new one takes its name, and the old one is
removed; the next reading finishes a replacement that a power cut stopped. A file that lost something
when it was read is copied to `NAME.bad` (one copy, the last), the log says what was wrong, and Home
names the copy. The game in progress goes to `config/game.toml.bad`; the Wi-Fi networks, which hold
passwords, stay in the flash as `wifi.bad`.
