# DOS reference PCs

[Results by game, opening and CPU](results.csv) for [#377](https://github.com/jromang/femtochess/issues/377).
Each game starts from the initial position as Black after 1.e4 or 1.Na3.
The [21 DOS programs supported at baseline](../dos.md) are controls. The 14 other
versions cover the ten priorities in the issue. A successful PC run
says nothing about whether a FemtoChess driver exists for that program.

The run produced **198 observed replies in 210 cases**. All six cases
completed for 20 of the 21 controls and 13 of the 14 candidate versions.
Rebel 12 stops with interrupt 06h under FreeDOS on these PCs. MChess Pro 8
requests its CD-ROM. Both remain in the table with no timings. Rebel 12
plays normally through the FemtoChess driver.

## Fixed-depth controls

Median emulated milliseconds from the first visible search indicator to
the first visible reply. Each cell covers three clean boots with the same
reply and displayed depth. The programs ran without their book files.

| Program | White | Black | Bronze · 386DX-33 | Silver · 486DX-33 | Gold · 486DX2-66 |
|---|---|---|---:|---:|---:|
| RexChess 2.30, 4 plies | e4 | e5 | 1,220 | 545 | 260 |
| RexChess 2.30, 4 plies | Na3 | d5 | 1,205 | 530 | 275 |
| Comet B62, 2 plies | e4 | Nf6 | 375 | 190 | 105 |
| Comet B62, 2 plies | Na3 | Nf6 | 250 | 115 | 60 |

The times include some screen updates. VGA refresh, animation and the
program's choice of when to show its status affect the endpoints.
The 5 ms sample interval is the resolution of the probe. It does not imply
5 ms accuracy for the engine's internal search.

Use these observations to calibrate a target. To claim a target, measure
the physical CoreP4X running the same build, position, depth, book, hash
and pondering settings. Check the reply and completed work, then compare
median times between equivalent endpoints. An internal search timer needs
matching instrumentation on both sides. For instance, the [earlier board
data](../rv32/i386-warm-decode.csv) record a different reply to 1.e4
for Comet. Dividing those timings by these PC results would be misleading.
Keep physical PC runs separate from 86Box and simulator runs.

## Checking the FemtoChess drivers

The [driver replies](../rv32/dos-openings.csv) come from independent
host interpreter games with the default FemtoChess level. They include
1.g4 for the RV32 board suite in addition to the two PC openings.
Two existing host builds in the DOS 386 and Renaissance worktrees agreed
on all 63 replies. The 42 replies to 1.e4 and 1.Na3 also match the
[firmware harness](../../esp-emu/harness/vintage.py).
These are correctness checks only. The physical board was not timed.

To reproduce a single reply, place the control archives under
`~/.local/share/femtochess/sd/engines/retro/` and run the existing
[script_game](../../../crates/retro/examples/script_game.rs) example.
Use a fresh process for each game and opening.

```sh
cargo run --release -p femtochess-retro --example script_game -- comet b1a3
```

## Reading the CSV

- `group` distinguishes the catalogue controls from proposed drivers.
  `cpu` uses `386`, `486` and `dx2` in the same order as the table.
  Moves and replies use coordinate notation.
- `response_ms` runs from the last key press to the displayed reply,
  excluding boot and earlier keystrokes. It includes input handling,
  possible opening book access, time management and display. Ordinary
  profiles get one trial per case and a 20 ms sample interval. These
  observations test compatibility. A timed level can take just as long
  on a faster processor and still search more nodes.
- `indicator_to_reply_ms` is available only for the fixed-depth controls.
  The probe checks the THINKING or searching indicator and samples the
  displayed depth digit. Comet also has pondering switched off.
- The [detector](detect.py) compares the interiors of the 64 squares
  against the pre-input board. A square changes when at least 13 of 144
  samples change. It requires the two expected white squares and exactly
  one of the 20 legal first replies, with a cursor exception for Colossus.
  A candidate must persist for 400 ms. Confirmation time is excluded.
  This checks square changes, without recognising individual piece sprites.
- `observed` means the detector found a stable reply. `unresolved` means
  it could not confirm one within 36 emulated seconds. `unverified`
  flags missing depth or indicator evidence. Missing inputs, errors,
  partial series and varying replies retain a row with blank timings.
  The report rejects mixed archives for one game.

## Reproducing a run

Use Linux x86-64, Python 3.11 or later, mtools, unzip, CMake, Ninja,
a C/C++ toolchain and the 86Box Qt 6 build dependencies. ImageMagick 7
is optional for local screenshots. From the repository root, create
`target/dos-lab/` and place the following inputs there.

| Input | Local name |
|---|---|
| [86Box v6.0 source](https://codeload.github.com/86Box/86Box/tar.gz/refs/tags/v6.0) | `86box.tar.gz` |
| [FreeDOS 1.4 LiteUSB](https://www.ibiblio.org/pub/micro/pc-stuff/freedos/files/distributions/1.4/FD14-LiteUSB.zip) | `fd.zip` |
| AMI 495 firmware and ET4000 video BIOS matching [build.sh](build.sh) | under `build/src/roms/` as listed in the script |
| DOS serial Microsoft mouse driver for Fritz 2/3, CSTal, TascBase and Zeus | `MOUSE.COM` |

Use your own licensed inputs. Use a fresh lab for a new build.
The build script verifies the archives and firmware before extraction.
The probe runs after each 1 ms CPU slice and pauses the guest during
host I/O. The Qt loop skips host pacing. The interpreter, guest cycle
budget and peripheral timers stay in use. The common machine is AMI 495
with 16 MiB RAM, ET4000AX VGA, ISA IDE and a 32 MiB disk. The 386 uses
a 387, the 486s their internal FPU. The harness checks the CPU family,
speed, memory and elapsed guest ticks at each stop.

```sh
lab=target/dos-lab
tools/vintage/pcbench/build.sh "$lab"
python3 -m tools.vintage.pcbench.bench --init
python3 -m tools.vintage.pcbench.bench --jobs 6 > "$lab/trials.csv"
python3 -m tools.vintage.pcbench.report "$lab/trials.csv" > "$lab/results.csv"
```

The BIOS setup runs once to detect the disk. Each trial copies its CMOS
and creates a temporary guest disk with [the FreeDOS helper](../dos_reference.py).
The script looks for `<game>.zip` in `rom/`, then `target/dos-lab/roms/`.
Repeat `--roms DIR` to replace that search path. Keep the executable and
data at the ZIP root and supply a `.jsdos/dosbox.conf` with an
`[autoexec]` section beginning with `mount c .` and `c:` on separate
lines, then the DOS startup command. The disk builder limits each ZIP
to 512 entries and 16 MiB expanded. Omit optional databases as needed.
See [profiles.py](profiles.py) for command overrides, book exclusions
on the temporary disk, level keys and screen coordinates.

| Candidate | Game ID | DOS command |
|---|---|---|
| MChess Pro 8 and 5 | `mcp8`, `mcp5` | `mcp8`, `mcp5` |
| Chess Genius 3 and 5 | `genius3`, `genius5` | `cg3`, `cg5` |
| Fritz 3 | `fritz3` | `fritz3 /X` |
| Chess System Tal | `cstal` | `chess` |
| Rebel 8, 9 and 10 | `rebel8`, `rebel9`, `rebel10` | `rebel8`, `rebel`, `rebel` |
| TascBase with The King 2.55 | `tascbase` | `tascbase` with King386 |
| Gideon | `gideon` | `gideon` |
| Sargon V | `sargon5` | `sargon5` |
| HIARCS 3 and 6 | `hiarcs3`, `hiarcs6` | `hiarcs -s` |

For a spot check, pass `--game rex230 comet --cpu 386 --move b1a3`.
Use `--repeat 3` for three trials of every selected profile.
Inspect before and after frames with `--shots target/dos-lab/proof`.
Keep the raw CSV with archive SHA-256 values, screenshots, machine
firmware, CMOS, guest disks and game files local. Only the aggregate
report belongs alongside the protocol.
