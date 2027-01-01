# DOS driver investigations

These are development checks for [#377](https://github.com/jromang/femtochess/issues/377).
Only the [catalogue](dos.md) lists playable opponents. The probes used
local copies of the games with the PC interpreter on the host. The
independent reference ran FreeDOS 1.4 in QEMU with TCG, a 486 CPU,
16 MiB of RAM and no network or shared drives. The 486 selection here
checks behaviour. Use [86Box](pcbench/README.md) for speed comparisons.

## Keyboard input and search

The [DOS catalogue](dos.md) gives the settings for each edition. The
archives for K-Chess and Siberian Chess contain one executable each.
Use original files and observe the shareware terms. The installer
identifies each edition by content even where the filenames match.

* K-Chess needs scan codes for Tab and Enter. In Game > Options select
  one second per turn and clear Think ahead. Use F10, M, C to let the
  computer start. The search also calls the BIOS keyboard routine.
  At the ordinary move prompt the stack pointer is 3FB2h. A mate
  dialogue can appear on another stack. Under FreeDOS on a fast host,
  QEMU can give Turbo Pascal runtime error 200 during start-up.
  The QEMU option `-icount shift=6,align=off,sleep=on` allowed all four
  executables to start. Timed searches can choose different moves.
* In Siberian Chess use Alt-Y and Alt-Z, then the first Level preset.
  To switch sides, select Game > Computer and return to Play. The
  working board has separate arrays for pieces and colours. The
  starting position elsewhere in memory stays unchanged after moves.
* Wappler takes a line of text, including the W command to switch sides.
  The DOS interrupt used during search is also the command prompt.
  Read the board when the stack has returned to 7F64h.
* Chess88 reads single characters for colour and level using DOS
  function 01h. The cursor starts on the player's king each turn.
  Delete picks up the piece and Insert places it. Acknowledge the
  displayed computer move before sending another sequence.
* MyChess uses the same DOS function to read lines. Answer N to
  position setup, printing and time controls. Enter a name, select
  skill 1 and choose whether to play White. Enter moves as `E2-E4`
  and castles as `O-O` or `O-O-O`. The computer plays from the bottom
  of the internal board. Reverse ranks and colours when it plays
  Black. A blank line ends background analysis outside the book.

* PowerChess requires CHESS.EXE, PATTERN.MSK and the opening files
  OPENING.W, OPENING.B and OPENING.E. Acknowledge the first screen
  with Enter. In 5.3 select ten seconds with F3 and answer N to the
  mate search. F4 starts a search. In 6.0 use Play > Beginners and
  Play > Force move. The cursor follows the human move in 5.3 and
  the computer reply in 6.0. Use the live file-major board after
  the search returns to the keyboard loop.
* YChess uses nested ENTER frames. Under FreeDOS, use Alt-L to turn
  off Randomizer and Book Move, select Fixed Depth > 3 Ply and enable
  Easy mode. Enter coordinates without Return or press P to start
  the computer. These postcardware editions ask users to keep the
  original archive together when distributing it.

## ChessFiz, NOW and Nova Chess

* ChessFiz 0.14 and 0.16 use CHESSFIZ.EXE, EGAVGA.BGI, FIGUREN.VGA
  and TRIP.CHR. Dismiss the introduction with Enter. Type ST, Enter,
  2 and Enter. Leave a gap between characters, including the digits
  of a move, as the program discards buffered input. Enter confirms
  a move. SP asks the program to play. Use king coordinates for
  castling. The signed board has ten files including the border.
* NOW 0.100 needs NOW.EXE and EGAVGA.BGI. Keep the shareware manual
  NOW.HLP with the program. Leave out NOW.BOK. Type SD, Enter, 2 and
  Enter to set two plies. S and Enter switches sides. Moves need only
  four characters. With FreeDOS in QEMU, 1.e4 d5 2.Nf3 dxe4 matches
  the host interpreter. Distinguish the command prompt from the
  keyboard checks during the search at the same address.
* Nova Chess uses NOVA.EXE and NOVA.FIG. Press Enter at the title
  screen. Move the pointer to the top edge to show the menus. Select
  Options > Sound to disable the speaker, then Levels > Depth > 2.
  Game > Change sides keeps White at the bottom. Click the centre of
  the source square and the destination separately. Each version
  answers 1.e4 with e5. After 2.Nf3 the 1.00 reply is Nf6 and the
  other two play Nc6.

## World Class Chess

The Softcorp edition from 1987 needs CHESS.EXE, CHESS.PIC and
OPENING.BK. Without the book it exits during start-up. Press Enter
to dismiss the title and Escape to begin play. For the computer to
open, choose New, then Black, then Escape. Arrow keys move the
cursor and Enter selects a square. Read the cursor again after each
reply. The internal board follows the screen orientation, with the
human side at the bottom in both colours. The same DOS status poll
serves the title screen, menu and move prompt at different stack depths.

In FreeDOS use `LOADFIX CHESS.EXE` to avoid a packed file error.
The opening book produced 1...d5 after 1.e4 under QEMU and 1...Nf6
with the FemtoChess clock. Compare the board and legal moves across
the two systems. The regression games use the host interpreter.

## GNU Chess 3.1

Run `GNUCHESS.EXE` without `GNUCHESS.BOO` to remove variation from book
selection. Enter `depth` at the initial time prompt, then `2`. Check with
`help` that depth is two, random play is off, and Easy mode and the
transposition table are on. Type `switch` for the computer to start.
The host probe supplies CR and LF separately for each input line.
Feeding only CR loses the first character of the next command.

For this executable the host can pause at CS:AFFA before input and at
CS:B072 after CR to supply LF. Read two 64-word little-endian arrays
from linear addresses 3F744h (pieces) and 38654h (colours) with the
FemtoChess loader. The addresses depend on the load segment. Find the
initial position again under FreeDOS. Squares start at a1, files first.
Pieces run from 1 to 6 in PNBRQK order with 0 for an empty square.
Colours are 0 for White, 1 for Black and 2 for empty. Match the entire
board against legal successors. On mate the process can exit instead
of reading another line.

The host reached checkmate in all three games, checking every reply
against the legal moves. With the book available the lengths were 23,
34 and 32 plies. Without it they were 33, 34 and 32. Only the first
bookless game matched QEMU through mate. Replay the following line
with GNU Chess as White, checking each position after its move.

```text
g1f3 b7b5 b1c3 b8a6 c3b5 g7g5 f3g5 f8h6 d2d3 f7f6 g5e4 d7d6
c1h6 g8h6 e2e3 d8d7 d1h5 e8f8 h5h6 f8g8 c2c4 d7b5 c4b5 c8b7
b5a6 a8c8 a6b7 e7e5 b7c8q g8f7 c8c7 f7e8 e4d6
```

With GNU Chess as Black, compare the first divergent reply before
replaying any later moves. Both alternatives are legal. Toggling
`easy` also produced discrepancies.

| Common moves | Host | QEMU |
|---|---|---|
| e2e4 g8f6 g1f3 f6e4 b1a3 | e7e6 | b8c6 |
| b1a3 b8c6 a3b5 a7a6 b2b3 a6b5 f2f4 g8f6 g1f3 e7e6 f3d4 c6d4 d2d3 f8b4 e1f2 b4c3 f4f5 c3a1 f2g3 d4f5 g3f4 | a8a2 | f6d5 |

## Quest 3.1

The [driver](../../crates/retro/src/machines/dos/wide/quest.rs)
uses only `QUEST3.EXE`. Omit `QBOEK.BK` to avoid random book choices.
Under FreeDOS press Alt+S, L, Backspace, 1, Enter to set the average
time per move to one second. Press Alt+S, P to disable Permanent brain.
Use Alt+M, S for Quest to play White. The driver uses the equivalent
mouse controls and waits for the keyboard loop at image offset 102DFh.

Send coordinate moves followed by Enter. In the 80-column text buffer
at B8000h, sample column `2 + 5 * file` and row `2 + 2 * (7 - rank)`
with both indices starting at zero. The character bytes for PNBRQK
are C0, C3, C7, C9, D0 and DD in hex. FF denotes an empty square.
The low attribute nibble is F for White or 8 for Black.

After 1.e4 d5, the score sheet predicts 2.exd5 while the player can
still play 2.Nf3. Match all 64 squares against legal successors.
In QEMU, sample twice after the reply and check that the board is stable.

The [host games](../../crates/retro/tests/it/dos.rs) in
`quest31_reads_the_board_through_underpromotion_and_mate` reach mate
in 31 plies as White and 34 and 14 as Black after e4 and Na3. The
timed search can produce different moves on the reference PC. The
QEMU games with `BEF1.COM` and `BEF2.COM` present lasted 33, 24 and
12 plies. Another run with just the executable reached mate in 19,
32 and 12 plies. Quest promoted to a rook on f8 on the host and a
bishop on f1 in the first QEMU run.

## Warlord 1.0 beta

Under FreeDOS, press Space to leave the instructions, then D, Enter,
2, Enter to change the search depth from six to two plies. Type e2e4
and Enter. The display confirms depth two and the reply c7c5.

On the host, Space reaches the guest IRQ 1 handler and the program
switches to VGA mode 12h. After the first BIOS character write and
cursor update the runtime reports error number 7 internally and walks
a frame chain that never reaches the expected frame. With the EXE
loaded at 10100h, stop at image offset 9860h to see the error before
the loop at physical addresses 195DBh to 195E3h. Feeding the BIOS
keyboard buffer directly reproduces the same loop. Compare the graphics
and runtime state before attempting move entry.

## EdChess 2.02, 2.30 and 3.XX

Press Enter at the title, then C, D, 5 and Enter for five seconds
per move on average. T turns Think Ahead off. Leave the library on.
Q returns to the main menu. P opens Play. Press P again for the
computer to open. Select M once before the first human move, then
enter coordinates and Return for each move. Castle with O-O or O-O-O.

In FreeDOS all three editions answered 1.e4 with c5. After 2.Nf3
the replies were a6, Nc6 and d6 respectively. Book choices depend on
the guest clock. Compare the live board against every legal reply.
The three editions use the same twelve-file layout at different
addresses. In 2.30 stop at the DOS keyboard read before consuming
each character. In 3.XX the menus and Move use separate keyboard
interrupt sites but share the same polling loop.

## Philidor B1360, B1420 and B1502

Run CHESS.COM with B1DAT.ROM, all the .OLY overlays and the .BN book
files in the same directory. The supplied B1.DOC prohibits redistribution.
In FreeDOS, press Ctrl-A to show the information screen. In menu 2,
F3 switches thinking on the opponent’s time off and F4 silences the
speaker. In menu 1, F7 selects blitz. Choose menu 5, F3, 1, Enter to
set one second per move. Use menu 1, F4 for the computer to play White.

The three editions poll the BIOS keyboard at image offset 3303h with
SP at 05FCh when ready for the next command. Wait for this stack depth
and an empty input queue after each menu selection. This also separates
the player’s turn from keyboard checks during analysis.

Type a move such as e2e4 and press Enter. With the book in use, the three
editions replied to 1.e4 with 1...e6 in one run and 1...c6 in another.
In the second run, 2.Nf3 d5 also matched on screen and in guest RAM.
Sample the position at PSP:1108h plus 16 times the file plus the rank,
both starting at zero. Bit 7 means empty. The low bit denotes Black.
The low nibble with bit 0 cleared uses 0, 2, 4, 6, 8 and 10 for pawn,
knight, king, queen, rook and bishop. A moved piece can lose bit 4.

## DOS launchers, mouse input and background search

* Cyrus and SPOC run their mounted child programs through DOS EXEC.
  SPOC reverses the files when the human plays Black. Its keyboard
  cursor also highlights the previous move until Enter clears it.
* The play option in Bobby Fischer Teaches Chess starts BFTCE.EXE.
  It enumerates the mounted files and runs BFTCF.EXE. The trainer
  accepts the same coordinates and side change as Chess Genius.
* Diep 1.40 uses the BIOS tick byte as temporary storage with interrupts
  disabled. Writing the clock from the host at that point corrupts the
  guest's interrupt setup. After launch, turn off Permanent Brain in
  Options so that a click cannot fall between two mouse polls.
* Gandalf 2.1 accepts two clicks on the 640×480 board. Wait for DOS
  function 0Bh with SP at FCE0h. The same call occurs while loading
  the opening database. Alt-M starts a game with Gandalf as White.
* Mirage 17.40 reads the BIOS keyboard status from the timer callback.
  Choose the human colour before level 0 and enter moves as `e2-e4`
  followed by Return. Read the committed position at 1B46Ah. The
  array at 1B562h contains speculative moves during background search.
* Mephisto Advantage also searches on the human's time. Its display
  copy starts at 1624B8h. In check, a dialogue can consume coordinates.
  Check whether the piece is still on its original square before retrying.

Chessmaster 3000 probes `C:\*.*` before looking up SETTINGS.DAT and
BOOK.DAT. A successful directory search changes its opening choice.
With the same files and keyboard timings it plays c4 when that search
reports no files and e4 when it returns the first mounted file.

## Virtua Chess 1.04

The collection resumes a DOSBox-X save. VCHESS.COM reports an incompatible
adapter under FreeDOS with both standard VGA and Cirrus in QEMU. The X-32VM
image inside VCHESS.XXX is compressed. The [importer](virtua.py) follows
the saved page tables instead, keeping the program, allocator tail and
active stack. DOSBox-X had reserved over 60 MiB for transpositions.

IRQ 1 observes Alt and the timer reads the BIOS scan code for W to change
sides. The main keyboard loop takes four coordinates without Return.
The search board is reliable at the adjudication routine, before a mate
dialogue and before pondering can change it.

## Chess Genius 4, HIARCS 2.1 and 4.0

CG4.EXE reports 4.003 and opens MAINBOOK.CG4. Read the rank-flipped
position on return to the command loop, after all four characters have
been consumed. HIARCS uses the `-s` option in both launchers. Version 2.1
has the EGA menus. Changing sides starts play immediately. Version 4.0
uses the VGA menus and needs Game > Play after changing sides.

## MChess Pro 6 and 7

The title screen polls the keyboard before it accepts Return. Wait for
the game input frame before entering coordinates. The host checks used
MCP6.EXE and MCP71.EXE. The latter runs with the guest date set to
14 February 2004 by its launcher. In both editions the display copy
holds the played move when the search board already shows a prediction.
Test 1.g4 as well as 1.e4 to exercise this distinction.

## Rebel Decade 3.0 and Century 1.2

Both identify themselves as February 2000 builds. The host checks used
the W6 option and no MVS book. Century reads USERINFO.CFG at start-up.
Use F2, Down, Right and Return for two seconds per move. The command
loop accepts Alt-M to play White. On 1.Na3 both games can begin
analysing a predicted continuation before polling for the next move.
Read the reply before they play that prediction on the search board.

## Other launchers

Both Kaissa versions displayed boards. London needs a key before the
time prompt and Escape clears the help panel in 1.0. GNU Chess 4.0
reached the display. These open-source engines are outside the current
selection. Diep 1.2 remains a separate edition.

The remaining candidates yielded 82 launch configurations including
version and display variants. Two PE images, one NE image and the
GO32 and CD wrappers were set aside. The probe loaded the other
executables directly with files from the same directory. It allowed
six guest seconds, queued `e2e4` and CR, then allowed six more seconds.
An early stop includes normal DOS exits and requests for unavailable
input. Reaching the limit can mean that the game is still at a menu.

| Loader | Attempts | Refused | Stopped before input | Stopped after input | Reached limit |
|---|---:|---:|---:|---:|---:|
| MZ with EMS | 61 | 5 | 15 | 3 | 38 |
| LE | 7 | 2 | 3 | 0 | 2 |
| COM | 9 | 0 | 5 | 1 | 3 |

Sixteen of the 43 that reached the limit still had input queued.
Try the original launcher options and verify the position on screen
before adding profiles. In particular, Philidor's three COM files
need INT 21h function 27h with 16-byte overlay records. A short final
record counts as one and is padded with zeros. Psion uses one-byte
records.
