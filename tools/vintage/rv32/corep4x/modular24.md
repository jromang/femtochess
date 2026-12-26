# Mephisto 32 Bit modules on CoreP4X, 2026-12-21

## Programs and clocks

CB-Emu's `Programs.txt` lists six 24 MHz versions of Richard Lang's
Mephisto 68020 modules. It rounds the original clock to 12 MHz. As
with the [Berlin profiles](berlin24.md), we interpret 24 MHz as
twice the original crystal frequency, or 24.576 MHz. The catalogue
Elo ratings are estimates.

| Program | Year | 24 MHz archive | CRC32 | Elo |
|---|---:|---|---|---:|
| [Portorose v1.04](../port32_oc-openings.csv) | 1989 | `port32_oc.zip` | `e9f55491` | 2240 |
| [Portorose v1.03](../port32a_oc-openings.csv) | 1989 | `port32a_oc.zip` | `8d930d6e` | 2240 |
| [Portorose v1.01](../port32b_oc-openings.csv) | 1989 | `port32b_oc.zip` | `50a017b9` | 2240 |
| [Lyon](../lyon32_oc-openings.csv) | 1990 | `lyon32_oc.zip` | `4b0661cc` | 2270 |
| [Vancouver](../van32_oc-openings.csv) | 1991 | `van32_oc.zip` | `d0482951` | 2260 |
| [London](../lond32_oc-openings.csv) | 1996 | `lond32_oc.zip` | `1a1f2f3e` | 2280 |

Each archive contains one modified program with the same chip name
as the original. Eight bytes change in each version except Lyon,
where twelve change. Even London needs a separate ROM on this board.
The faster profiles double the level 3 interrupt rate to 1500 Hz.
The [LCD test](../../../../crates/retro/tests/it/modular.rs) checks
the player's clock after 1.e4 and the reply. In eight emulated seconds
Portorose counts down from 4:59 to 4:51 and the other modules count
up from one second to nine. The three Portorose revisions offer nine
levels each. The three later programs offer ten each.

## Compiling the search routines

The modules run the search from a copy of the program in their 1 MiB
RAM bank. The Berlin Professional already uses the same layout at a
different address. The RV32 compiler now recognises the modules' RAM
at `0x40000000` and translates 32 KiB starting at `0x400e4000`.
Writes into that range trigger a check for changed code before reuse.
Polling and book routines in the first 8 KiB frequently call code
outside this range. The trace dispatcher handles these loops.
Once the region exists, execution can resume on the second page
whenever no polling trace is active. Branches from the search can
still use the full compiled region. The [RV32 checks](../../../../crates/retro-cpu/src/jit68k/region.rs)
exercise the bank boundaries, both sides of the protected region and
a low address that would alias RAM with only 24 address bits.

## Measurements

Each game started from reset at the default level on a 400 MHz CoreP4X.
The ratios divide emulated time by wall time from the end of move entry
to the reply. The [baseline](p4-229-modular24-before.csv) used the
existing 68020 acceleration. The new build also compiled
the relocated search routines. The table compares one baseline run
with the median of [run 1](p4-229-modular24.csv),
[run 2](p4-229-modular24-2.csv) and [run 3](p4-229-modular24-3.csv).
Each run started after a hardware reset. All captures report startup
and move entry separately.

| Program | MHz | 1.Na3 before | 1.Na3 after | 1.g4 before | 1.g4 after |
|---|---:|---:|---:|---:|---:|
| Portorose v1.04 | 12.288 | 1.1264× | 2.3425× | 3.7004× | 4.1699× |
| Portorose v1.04 | 24.576 | 0.5525× | 1.3771× | 2.8045× | 3.0165× |
| Portorose v1.03 | 12.288 | 1.1402× | 2.1966× | 3.6978× | 3.7014× |
| Portorose v1.03 | 24.576 | 0.5592× | 1.3361× | 2.7814× | 2.7880× |
| Portorose v1.01 | 12.288 | 1.1376× | 2.2559× | 3.7112× | 3.7144× |
| Portorose v1.01 | 24.576 | 0.5587× | 1.3351× | 2.7486× | 2.7664× |
| Lyon | 12.288 | 1.1380× | 2.1954× | 3.3414× | 3.7050× |
| Lyon | 24.576 | 0.5540× | 1.2770× | 2.6651× | 2.8283× |
| Vancouver | 12.288 | 1.6268× | 2.4923× | 2.9108× | 3.3955× |
| Vancouver | 24.576 | 0.6527× | 1.3553× | 2.1291× | 2.3866× |
| London | 12.288 | 2.9785× | 3.4722× | 2.9600× | 3.4117× |
| London | 24.576 | 0.6333× | 1.2016× | 2.2988× | 2.5733× |

London at 24.576 MHz has the least margin. After 1.Na3 the three
runs ranged from 1.20114× to 1.20240×. Other openings and longer games
may exercise different routines. Compiling at startup added about
0.4 seconds to a cold start on the faster profiles. On 1.g4 this can
increase the total time from power-on to the first reply even when
the search itself is faster.

Each of the four runs matched all 24 [QEMU replies](../modular24.csv).
All 72 emulated phase durations per run agreed within one microsecond.
Under QEMU we also compared the two builds on all 20 legal first
moves for each faster module. All 120 replies and emulated search
durations matched to the precision recorded in the opening tables.
A further test used the normal game engine to play 1.Na3 and 2.d4,
take back the second move pair and play 2.Nf3. The two builds gave
identical replies and emulated phase durations on all six programs.

## Reproduction

From the repository root with the twelve archives in `rom/`, follow
the [RV32 instructions](../README.md).

```sh
export FEMTOCHESS_ROMS="$PWD/rom"
export MODELS=port32_oc,port32a_oc,port32b_oc,lyon32_oc,van32_oc,lond32_oc
export FEMTOCHESS_BENCH_SETS="port32 port32a port32b lyon32 van32 lond32 port32_oc port32a_oc port32b_oc lyon32_oc van32_oc lond32_oc"
export FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"
cargo test -p femtochess-retro --features m68k-jit --test modular
cargo test -p femtochess-app --lib modular24_menu_levels
BENCH_FEATURES=arm bash tools/vintage/rv32/build.sh target/modular24-rv32
python3 tools/vintage/rv32/run.py target/modular24-rv32 rom \
  $FEMTOCHESS_BENCH_SETS --references > target/modular24.csv
```

For the baseline, restrict the 1 MiB 68020 case of `Region::window`
to `bus.ram_base == 0x0040_0000`. Rebuild both benchmarks with the
same settings. This keeps the original trace acceleration enabled.
