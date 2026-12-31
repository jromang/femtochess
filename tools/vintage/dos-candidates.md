# DOS driver investigations

These are development checks for [#377](https://github.com/jromang/femtochess/issues/377).
Only the [catalogue](dos.md) lists playable opponents. The probes used
local copies of the games with the PC interpreter on the host. The
independent reference ran FreeDOS 1.4 in QEMU with TCG, a 486 CPU,
16 MiB of RAM and no network or shared drives. The 486 selection here
checks behaviour. Use [86Box](pcbench/README.md) for speed comparisons.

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

Launch `QUEST3.EXE` with `QBOEK.BK`, `BEF1.COM` and `BEF2.COM`.
Send coordinate moves followed by Enter. In the 80-column text buffer
at B8000h, sample column `2 + 5 * file` and row `2 + 2 * (7 - rank)`
with both indices starting at zero. The character bytes for PNBRQK
are C0, C3, C7, C9, D0 and DD in hex. FF denotes an empty square.
The low attribute nibble is F for White or 8 for Black.

After e4 and Nf3 the host played c5 and Nc6. QEMU played c5 and d6
in one run and e5 and Nf6 in another. After Na3 the host played e5
and QEMU played d5. The score sheet can list a predicted move before
the board changes. Wait for a complete legal successor on the board.

## Other launchers

Both Kaissa versions displayed boards. London needs a key before the
time prompt and Escape clears the help panel in 1.0. GNU Chess 4.0
reached the display. Input and replies still need checking for all
three. The last interrupts observed before stopping were 0Ah for
Gandalf 2.1, 0Ch for Diep 1.2 and 0Dh for Diep 1.40. Bobby Fischer
Teaches Chess repeatedly searched for an executable with DOS function
4Eh. Check the launcher and mounted filenames before changing the CPU.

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
all stopped at INT 21h function 27h. Check FCB reads before working
on their board display.
