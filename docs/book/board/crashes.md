# After a crash

A crash restarts the board. The next start says what happened on Home, keeps a report on the card,
and does something else when the same crash comes back (#278).

## The report

`logs/crash.txt` on the card holds the last crashes (32 KB at most), the latest at the end. It is
what a player sends with an issue:

```text
Crash found on 2026-12-25 at 09:30:00 UTC
kind: an error
firmware: FemtoChess 0.3.0
doing: reading the ROMs
message: index out of bounds: the len is 3 but the index is 7
place: crates/romset/src/lib.rs:112:9
thread: app
time since the start: 12.345 s
failed starts in a row: 1
```

- **A panic** gives its message and its line of source.
- **A fault of the processor, a C assertion, the stack guard** give an address in `place`:
  `riscv32-esp-elf-addr2line -pfiaC -e femtochess 0x4002c3da` names the function, on the ELF file of
  that very build. A release has it: `femtochess-corep4x-X.Y.Z.elf.gz`.
- **A watchdog's reset** gives the task that ran then and its address: the interface's own if it was
  caught in a loop, the idle task's (`IDLE0`) if it was waiting for something that never came.

The crash is written in 1 KB of the low-power memory, which every reset but a power-on keeps, by a
panic hook and by a wrapper around ESP-IDF's panic handler (`components/femtochess_crash`,
`src/crash.rs`), without heap nor lock. A checksum tells it from what a power-on leaves there
(`femtochess_board_logic::crash`). The next start reads it first, and writes it to the card as soon
as that is mounted, before anything else reads the card. A board whose power is cut before that
loses it.

There is **no core dump**. The application's partition reaches the end of the flash; 48 KB are free
before it, less than the tasks' stacks need, and a board updated from the card keeps its partition
table. A dump could also hold secrets, such as a Wi-Fi password, that a player must not send.

### Seeing it on a board

The `faults` feature (`cargo build --release --features faults`, `src/fault.rs`) crashes on purpose, by
itself, a start after the other: a panic, an illegal instruction, a frozen interface, then a card whose
content crashes the application. Some eight minutes; the console tells each crash at the start after
it, and `logs/crash.txt` holds the five of them. The NVS keeps that the tour was done
(`fault-tour`); the plain firmware flashed again takes no notice of it.

## What the starts do

A start that follows a crash counts as a failed one, until one runs for 30 s
([The rescue](updates.md#updates-the-install-mode-the-flasher-and-the-rescue-58)):

| Failed starts in a row | This start |
|---|---|
| 0, 1 | reads the card, as usual |
| 2 | leaves the card's content out: it runs as without a card, and Home says so |
| 3 and more | puts the previous firmware back, if the card has another one; else leaves the content out again |

A crash that the card's content causes therefore ends at the third start, on a firmware that is not
to blame. The card stays mounted, for the report and the previous firmware: a crash of the mount
itself is not covered. **Restart** reads the content again: take the file that `doing` and `message`
point at off the card first.

## The watchdog

The application's thread draws the screen, answers the touches and runs the game. ESP-IDF's task
watchdog watches it (`src/ffi/watchdog.rs`): silent for 45 s, the board restarts, and the next start says
that it had stopped answering. The thread says that it is at work at each tick of its loop, and between the
steps of what takes long: the ROMs' scan, an install's copies. The voice recorder and the diagnostic
builds' checks are not watched. The longest known wait is 21 s, for an engine closed while it reads
Maia's f32 file ([Memory and threads](memory.md#the-engines-memory-stacks-and-load-times)).
