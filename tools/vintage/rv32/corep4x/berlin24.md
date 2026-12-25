# Mephisto Berlin 68000 on CoreP4X, 2026-12-21

## Programs and clocks

CB-Emu lists three 24 MHz versions of Richard Lang's Berlin 68000.
The catalogue rounds the original clock to 12 MHz. We interpret
the 24 MHz label as double the original 12.288 MHz crystal rate,
or 24.576 MHz. This is a modelling assumption. All six profiles
use the pressure board and a level 2 interrupt.

| Program | Year | Archive for the faster profile | CRC32, even / odd | Catalogue Elo |
|---|---:|---|---|---:|
| [v0.03](../berl16_oc-openings.csv) | 1992 | `berl16_oc.zip` | `d2c9acca` / `8dca1cc4` | 2230 |
| [v0.02](../berl16a_oc-openings.csv) | 1992 | `berl16a_oc.zip` | `d2c9acca` / `10e4e12f` | 2230 |
| [London](../berl16l_oc-openings.csv) | 1996 | `berl16l.zip` | `0ccddbc6` / `5edac658` | 2220 |

Each modified 1992 image differs from its original in eight bytes.
These changes double timer divisors. With the original 750 Hz interrupt,
the LCD counts only seven seconds over fourteen emulated seconds and
the level menu misses the second Enter. These two variants use a
1500 Hz interrupt. London uses exactly the same ROM at both speeds
and keeps the 750 Hz interrupt, as do the original programs. All
profiles use the same 600 ms key cycle.
The Elo values are catalogue estimates.

## MC68000 translation

The RV32 compiler maps 128 KiB of ROM at zero and the whole 512 KiB
RAM bank at `0x800000`. The Berlin timebase counts instructions as
well as cycles, so the generated code keeps x9 for the instruction
counter. Other classic machines can still cache the V5 latch there.

Translating the first 44 KiB of the Berlin programs would exceed the
compiler's limit of 255 × 1024 words for direct jumps. The first
43 KiB fit in a single region for each program. The jump table is
86 KiB long. The generated prologue uses AUIPC followed by ADDI to
recover its address, because AUIPC alone only reaches multiples of
4 KiB. The interpreter handles code outside the region, I/O and
unsupported instructions.

An earlier [42 KiB run](p4-229-berlin24-42k.csv) reached 1.1538× on
the faster London profile after 1.Na3. In a host trace, about 12% of
the instructions for this opening were in the next KiB of ROM,
from `0xa800` to `0xabff`. Including that code reduces the number of
transitions between the interpreter and compiled routines.

## Measurements

Each game started from reset at the default level on a 400 MHz CoreP4X.
The ratios below divide emulated time by wall time from the end of
move entry to the reply. The [interpreter](p4-229-berlin24-before.csv)
and [RV32 compiler](p4-229-berlin24.csv) captures also report boot and
move entry separately.

| Program | Clock (MHz) | 1.Na3 before | 1.Na3 after | 1.g4 before | 1.g4 after |
|---|---:|---:|---:|---:|---:|
| v0.03 | 12.288 | 1.3105× | 4.9385× | 2.2232× | 12.5318× |
| v0.03 | 24.576 | 0.6070× | 2.1841× | 1.1986× | 7.6081× |
| v0.02 | 12.288 | 1.3140× | 4.9388× | 2.2239× | 12.5467× |
| v0.02 | 24.576 | 0.6051× | 2.1997× | 1.1965× | 7.6085× |
| London | 12.288 | 1.2716× | 4.9531× | 2.1864× | 12.4332× |
| London | 24.576 | 0.5787× | 2.2802× | 1.1857× | 8.2063× |

With 43 KiB the faster London profile reached 2.2802× after 1.Na3.
The two faster 1992 programs went from about 2.43× at 42 KiB to
2.18–2.20× at 43 KiB on that opening. The wider window gave the
highest minimum across the six programs. Each table entry is a
single measurement, so small differences may vary between runs.

All 12 replies matched the [QEMU references](../berlin24.csv) on both
passes. All 36 emulated phase durations per pass agreed within one
microsecond. QEMU ran all 20 legal first moves on each new profile
with and without compilation. All 60 replies and emulated search
durations matched to the precision recorded in the opening tables.
After 1.Na3 e5 2.d4,
all three played 2...exd4. Taking back the second move pair and playing
2.Nf3 produced 2...e4. The interpreter and compiler agreed on every
move and phase duration in this sequence.

The [LCD regression test](../../../../crates/retro/tests/it/modular.rs)
checks the clock on each faster machine after acknowledging 1...e5.
At 14 emulated seconds all three showed 14 seconds on the player's clock.
The [compiler test](../../../../crates/retro/tests/berlin_jit.rs)
checks that all six programs reach the RV32 publisher.

## Reproduction

From the repository root, put the five archives in `rom/` and use the
[RV32 tools](../README.md).

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export MODELS=berl16_oc,berl16a_oc,berl16l_oc
export FEMTOCHESS_BENCH_SETS="berl16 berl16a berl16l berl16_oc berl16a_oc berl16l_oc"
export FEMTOCHESS_BENCH_COMPARE_REGIONS=1
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test -p femtochess-retro --test modular
cargo test -p femtochess-retro --features m68k-jit --test berlin_jit
cargo test -p femtochess-app --lib berlin24_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/berlin-rv32
python3 tools/vintage/rv32/run.py target/berlin-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/berlin24.csv
```

Set `INTERPRET=1` for the interpreter comparison in QEMU.
With the comparison flag above, a single `board-bench` firmware runs
the selected games twice. The first run starts at `P4REGIONS OFF`
before the RV32 region publisher is registered. The second starts at
`P4REGIONS ON` after registration. Capture through the second
`BOARDTEST FINISHED 6`. Split the log at the two markers and pass
each section separately to `board.py`.
