# Mephisto Genius 68030 on CoreP4X, 2026-12-21

## Choosing a program

CB-Emu's `Programs.txt` lists three 66 MHz Genius profiles alongside
the 33 MHz originals. We interpret these rounded frequencies as
33.333 and 66.666 MHz. The original 68EC030 model retains its two
RAM banks, 20 wait cycles per ROM read and 375 Hz level 3 interrupt.
These are clock variants of Richard Lang's programs. The Elo figures
are catalogue estimates.

| Program | Original archive | CRC32 | 66 MHz profile | Elo |
|---|---|---|---|---:|
| [v4.01 (1993)](../gen32_oc-openings.csv) | `gen32.zip` | `ea9938c0` | `gen32_oc` | 2400 |
| [v4.00 (1993)](../gen32a_oc-openings.csv) | `gen32a.zip` | `6cc4da88` | `gen32a_oc` | 2400 |
| [London v5.00 (1996)](../gen32l_oc-openings.csv) | `gen32l.zip` | `853baa4e` | `gen32l_oc` | 2395 |

The installer can split the two versions inside CB-Emu's combined
`gen32.zip`. Its London 66 MHz archive contains the same program
image as London at 33 MHz. Each installed archive enables both
frequencies. Only the archive lookup is shared. The menu, emulator
and benchmark keep the selected machine ID.

The [LCD test](../../../../crates/retro/tests/it/modular.rs) plays
1.e4, acknowledges the reply and checks the clock again eight
emulated seconds later. Each faster program advances from 00:01 to
00:09. The three profiles each offer ten levels.

## Dynamic translation

Genius copies its program into the upper half of the 256 KiB bank
at `0x80000000`. The RV32 compiler translates 32 KiB starting at
`0x80025000`. Moving this window forward by 4 KiB brings London's
evaluation routine into range. Repeated short calls out of this window return to the loop
translator, which handles the v4.00 polling loop more efficiently.
The load and store checks keep the smaller bank limit
even though the code is relocated like that of a 1 MiB module.
Stores to translated code return to the bus for revalidation.
The secondary 512 KiB bank at `0x40000000` holds the hash table.
The translated code checks its mapping on entry.

The opening book reader loads a byte and then a word from the
same address. The compiler checks the live address for each load,
including the word alignment, and adds 20 wait cycles per access.
If the address is outside the ROM, execution returns to the bus.
The two loads can still be interrupted between instructions.

The translator groups up to seven instructions under one clock
check. It keeps an entry point for each grouped instruction so that
an interrupt or bus access can resume inside the block. The program
also places data words in front of routines reached through indirect
jumps. After a return or unconditional branch the compiler permits
entry past the extra word. These selective entry points keep each
image within the existing code buffer.

For long reads through `(A5)+`, the compiler uses a single RV32
load after checking the bank and four-byte alignment. It folds
displacements from A3 into the generated code when the live
register matches the expected frame. Ordinary stack and data
stores check that they stay in the lower half of RAM. A failed
check restores the exact program counter for the interpreter.

Genius keeps one compiled image. The first samples mostly cover
the book reader. Building a second image from those samples cost
33 ms during London's first search after 1.Na3. Leaving the original
image in place avoids this pause and frees the SRAM for loop traces.

The [RV32 tests](../../../../crates/retro-cpu/src/jit68k/region.rs)
check the primary and secondary bank boundaries, reads that fail
partway through a group, deadlines shorter than the group and jumps
past embedded data. Writes spanning the start of the translated
code use the bus even if the first word falls below that boundary.

## Measurements

The CoreP4X ran at 400 MHz. Each opening started a fresh game at
the default level. The ratio divides emulated search time by wall
time after move entry. The CSV files also record startup and input.
The [baseline](p4-229-genius66-before.csv) used the existing loop
translator. The [new build](p4-229-genius66.csv) also compiled the
relocated search code. The table gives the median of
[run 1](p4-229-genius66.csv), [run 2](p4-229-genius66-2.csv)
and [run 3](p4-229-genius66-3.csv) after separate hardware resets.

| Program | MHz | 1.Na3 before | 1.Na3 after | 1.g4 before | 1.g4 after |
|---|---:|---:|---:|---:|---:|
| v4.01 | 33.333 | 2.7749× | 3.6723× | 2.7772× | 3.6967× |
| v4.01 | 66.666 | 1.8910× | 2.2803× | 1.8960× | 2.2454× |
| v4.00 | 33.333 | 2.2126× | 2.2693× | 2.2079× | 2.2290× |
| v4.00 | 66.666 | 1.5568× | 1.5309× | 1.5562× | 1.5097× |
| London | 33.333 | 2.6454× | 3.6175× | 2.6827× | 3.6384× |
| London | 66.666 | 0.2084× | 1.2120× | 1.7902× | 2.1157× |

London at 66.666 MHz after 1.Na3 had the least headroom.
Its three measurements ranged from 1.21028× to 1.21354×.
The v4.00 program ran slightly slower than the baseline
only at 66.666 MHz. The first compilation added 0.66 to 0.85 seconds to
a cold start across the six profiles. Other openings and longer
games may exercise different routines.

Each pass matched all twelve [QEMU replies](../genius66.csv) and
all 36 emulated phase durations within one microsecond.

Under QEMU we also compared the two builds on all 20 legal first
moves for each 66 MHz program. All 60 replies and emulated search
durations matched to the precision recorded in the opening tables.
After 1.Na3 and 2.d4 the engine took back the second move pair
and played through 2.Nf3. The two builds gave identical replies
and emulated phase durations on all three programs.

## Reproduction

Follow the [RV32 setup](../README.md) with the three original ZIP
files in `rom/`. From the repository root run

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export MODELS=gen32_oc,gen32a_oc,gen32l_oc
export FEMTOCHESS_BENCH_SETS="gen32 gen32a gen32l gen32_oc gen32a_oc gen32l_oc"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test -p femtochess-retro --features m68k-jit --test modular
cargo test -p femtochess-app --lib genius66_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/genius66-rv32
python3 tools/vintage/rv32/run.py target/genius66-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/genius66.csv
```

Follow the [board procedure](README.md) with the same sets and openings.
To reproduce the baseline, omit the `GENIUS_RAM` case in
`Region::window` and rebuild both benchmarks.
