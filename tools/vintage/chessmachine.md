# Tasc ChessMachine DR and The King 2.2

The CPU on the card runs the search. FemtoChess performs the PC's two jobs
of loading the ARM programs and exchanging moves. This covers the 1 MiB DR
with the version 3.1 disk. The [Tasc technical description](https://www.schaakcomputers.nl/computerschaak/Tasc/Tasc.pdf#page=4)
gives the nominal 15 MHz clock used here. DRAM wait states, the ISA link,
the DOS interface and the PC's book are outside this model.

## Import

The [browser reader](../installer/chessmachine.js) recognises one FAT12
disk image by size and SHA-256, independent of the file name. Only after
that check can it use the two fixed extents. It expands one MDS1 group at
a time, checking the output length and the distance of each back-reference.

| Group | Offset on disk | Packed | Expanded | Bytes copied into the set |
|---|---:|---:|---:|---|
| CHESS.GRP | 45056 | 58069 | 90702 | 2896 bytes at CARDIO.DRV + 0xf63 as DR.BIN |
| RISC.GRP | 152064 | 29330 | 61394 | IMAGE.BIN, after the 38-byte group header |

Both images go through the ordinary [ROM catalogue](../../catalogue/roms.toml)
checks. A user with the two files can import them directly. No disk or
program bytes belong in the repository.

## Running a game

The [ARM module](../../crates/retro-cpu/src/arm/module.rs) starts at the
handover from the monitor to the downloaded program. The monitor occupies
address zero including the exception vectors. The application starts at
`0x1000` in user mode with the RAM size in R0. Both run unchanged. Supervisor
calls can write a reply number before its data, so the host waits for a
return to user mode before it reads the buffers.

The [host](../../crates/retro/src/machines/tasc/chessmachine.rs) advances
the clock at `0xb94` every 10 ms of guest time. Commands use `0xb9c` and
`0xba4`, replies use `0xba0` and `0xca4`. After the identification frame
(`0x1e`), the host starts a game (`0x0c`), sends the player's move (`0x0a`,
reply 8) and requests a fixed-depth search (`0x0d`). Reply 6 reports a
candidate. Only reply 7 supplies the move. Both sides use the synchronous
ChessCard square codes. The host checks the result against the legal moves.

## Compiling the first search

The application occupies RAM. A gradual discovery of its code during the
first search leads to repeated translation of earlier pages. The original
The King 2.2 measurements below used 186 pages visited on 1.Na3, 1.g4,
1.d4, 1.e4 and 1.Nf3.

The [translation profiles](../../crates/retro/src/machines/tasc/chessmachine/pages.rs)
cover all 21 ARM images. To collect a profile, run the interpreter at
depth 3 from a fresh start for each of the 20 legal first moves. Also run
six consecutive replies to the player used in the reference games.
Record the application PC before each instruction up to the final reply.
Divide each address by 256 and merge adjacent page numbers. Revisions
with the same layout share the union of their pages.

The host suggests those ranges to the first translation. The compiler
reads the actual instructions in RAM and retains its write guards. It
discovers supervisor code and any additional pages during execution.
Recheck the profile for a different version of the application.

The [RV32 measurements](rv32/chessmachine.csv) count instructions in the
boot, move entry and search phases. Counts below are in millions, each
with a fresh machine at depth 3. Guest times and replies were identical
before and after seeding the translation.

| Opening | Initial pages | Boot | Entry | Search | Sum of phases |
|---|---|---:|---:|---:|---:|
| 1.Na3 d5 | Learned during play | 20.43 | 0.52 | 130.32 | 151.27 |
| 1.Na3 d5 | Profile | 48.84 | 0.13 | 17.90 | 66.87 |
| 1.g4 d5 | Learned during play | 20.43 | 0.54 | 132.73 | 153.69 |
| 1.g4 d5 | Profile | 48.84 | 0.14 | 19.91 | 68.89 |

## Reproducing the checks

Set `FEMTOCHESS_CHESSM31` to the floppy image or its ZIP for the browser
reader test. For the Rust tests set `FEMTOCHESS_ROMS` to the directory
containing the resulting `chessm31.zip`.

```sh
node --test tools/installer/chessmachine.test.mjs
cargo test -p femtochess-retro --test it arm::chessmachine -- --ignored
cargo test -p femtochess-retro --release --lib --features jit-check -- --ignored --exact tests::jit::games::chessmachine
cargo test -p femtochess-retro --release --lib --features jit-check -- --ignored --exact tests::jit::games::chessmachine_profiles
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh "$PWD/target/rv32"
python3 tools/vintage/rv32/run.py target/rv32 "$FEMTOCHESS_ROMS" chessm31 --references
```

Run `tests::jit::games::chessmachine_profiles` in its own process for the
comparison with the interpreter. It obtains all the reference replies
before installing the RV32 test platform. Each image plays 1.Na3 and
2.d4, then takes back the second move and answers 2.Nf3.

## CoreP4X results

See the [comparison of the other twenty ARM images](rv32/corep4x/additions369.md)
for the effect of preparing the translation at startup.

On 27 December 2026 a CoreP4X v3.2 at 400 MHz with 256 KiB of L2 ran
three trials of the release benchmark in Fast mode. Each trial started
after a reset. The host supplied the archive over USB before timing.
Each opening started a new machine at depth 3. All six replies and guest
times matched QEMU to within one microsecond.

| Opening | Search ×, run 1 | Run 2 | Run 3 | First call including startup |
|---|---:|---:|---:|---:|
| 1.Na3 d5 | 4.249 | 4.232 | 4.240 | 455 ms |
| 1.g4 d5 | 4.340 | 4.353 | 4.348 | 476–477 ms |

The ratio divides emulated search time by elapsed search time. Preparing
the first translation occupies most of the 256–263 ms startup. The
[catalogue measurements](rv32/corep4x/p4-364-repeat.csv) use the last
run, with startup, input and search reported separately.

Each trial also ran a [five-move game](rv32/corep4x/p4-364-games.csv)
from a fresh position. All three produced 1.Nf3 d6 2.g3 Nf6 3.Bg2 e5
4.O-O e4 5.d3 exf3. The slowest of these 15 searches ran at 4.424×.
