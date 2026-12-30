# Sharing unchanged DOS memory across moves

The [386 timing method](i386.md#timing-method) includes the cost of
saving the guest RAM after entering a move and after finding a reply.
HIARCS 7.1 has 1 MiB of guest RAM. Comparing every byte with a saved
copy in PSRAM can take a sizeable part of a short search.

## Tracking writes

The [write tracker](../../../crates/retro-cpu/src/i86/pc/marks.rs) uses
the existing code validation byte per 512 bytes of RAM. A restored
bucket starts clean. A guest store clears its tag and any adjacent tag
needed for a crossing store or overlapping code. Validating a translation
can also consume a clean tag. DOS and BIOS transfers clear tags across
their entire destination. An untouched 1 KiB snapshot page needs two
clean tags. Missing or inconclusive tags fall back to comparing bytes.

On takeback the most recent saved game may be another variation. Clean
pages come from the snapshot that supplied the live RAM. Pages that need
a comparison can still share storage with that other variation if their
bytes match. With `jit-check` every clean page is also compared with
the live bytes before reuse.

The 386 table costs 2 KiB per MiB plus two guard bytes, as for code
validation alone. The table is allocated on resume even if the program
has yet to publish an image. The V20 uses a separate bus for instruction
execution and compares pages on save. It needs no validation table.

## HIARCS 7.1 on the host

The host trace used the RV32 simulator and `jit-check` for the first
move of each game. Each save covers 1,024 pages. The counts below
exclude the extra comparisons made by the test assertions. A write
can restore the original value, so the number needing comparison can
exceed the number with different bytes.

| Opening | Save | Reused without a scan | Compared | Changed pages |
|---|---|---:|---:|---:|
| 1.e4 | Input | 968 | 56 | 21 |
| 1.e4 | Reply | 802 | 222 | 37 |
| 1.Na3 | Input | 960 | 64 | 25 |
| 1.Na3 | Reply | 801 | 223 | 41 |

## Choosing where to track writes

The first build tracked stores on both processors. The 386 median
reached 55.14 virtual MHz across the 26 searches. On the V20 the
compiler inlined the tag updates throughout the instruction handlers.
The release image grew by 17,472 bytes and each resumed V20 allocated
1,282 bytes for tags. Compared with the original V20 measurements on
the same board, median search time increased by 1.7% across 16 trials.
The second build keeps the same tracking for the 386 alone.

## CoreP4X results

The [fourteenth run](i386-snapshot.csv) records the first trial for each
opening in the second build. Search speedups compare each time with the
[ModR/M build](i386-modrm.csv) at `6efaebf1`. Every reply and all three
guest times matched the [interpreter](i386.csv).

| Program | 1.e4 speedup | Virtual MHz | 1.Na3 speedup | Virtual MHz |
|---|---:|---:|---:|---:|
| `socrates95` | 1.19× | 27.54 | 1.01× | 34.38 |
| `genius1` | 1.04× | 108.64 | 1.04× | 118.73 |
| `fritz2` | 1.10× | 33.43 | 1.04× | 40.96 |
| `hiarcs71` | 1.14× | 27.83 | 1.18× | 29.59 |
| `wchess105` | 1.25× | 59.18 | 1.01× | 96.98 |
| `nimzo35` | 1.02× | 52.44 | 1.03× | 58.11 |
| `comet` | 1.20× | 65.78 | 1.10× | 53.55 |
| `isichess25` | 1.05× | 32.97 | 1.05× | 31.19 |
| `kallisto2` | 1.03× | 57.35 | 1.02× | 56.69 |
| `mchess171` | 1.20× | 51.13 | 1.04× | 21.50 |
| `tiger10` | 1.11× | 44.28 | 1.03× | 81.94 |
| `zeus31` | 1.04× | 58.71 | 1.05× | 58.31 |
| `rebel12` | 1.09× | 75.17 | 1.08× | 82.99 |

Median throughput rose from 50.03 to 55.12 virtual MHz. Twenty searches
reached 33, up from 19. All 26 searches and all 26 sums of startup,
input and search took less time. Median paired speedups were 1.047×
and 1.032× respectively, or 5.88× and 5.66× against the interpreter.
Tiger saved about 0.82 s at startup. Fritz 2 started in 0.83 s,
down from 1.44 s. Only HIARCS had repeat measurements. Small differences
in the other timings may reflect run-to-run variation.

The 13 host replays took 12,385,030 native entries, down from 12,670,122.
A retained validation tag can let a linked transfer continue without
returning to Rust. Both builds published 3,237 images totalling
21,043,196 bytes across the 26 trials on the board.
The JIT arena remains 2 MiB.

The release image grew by 7,456 bytes to 14,650,176 bytes. The partition
has 1,995,968 bytes left. Minimum free PSRAM and DMA-capable internal
memory in the board diagnostic were unchanged at 3,051 KiB and 151 KiB.
The engine task had 53,688 unused stack bytes. In esp-emu with the UI,
HIARCS, Fritz, Socrates and Rebel each passed 44 checks. Rebel recorded
minima of 2,977 KiB free PSRAM and 50 KiB free DMA-capable memory.

## HIARCS 7.1 over three fresh games per opening

The two extra games per opening reproduced the replies and the guest
durations. Search times are in microseconds. The virtual MHz column
uses the median of the three searches.

| Opening | Reply | Previous median | Three searches | Median | Virtual MHz |
|---|---|---:|---|---:|---:|
| 1.e4 | c5 | 109,688 | 95,949 / 95,958 / 96,064 | 95,958 | 27.83 |
| 1.Na3 | e5 | 88,886 | 75,289 / 75,356 / 75,306 | 75,306 | 29.58 |

Median move entry took 22.03 ms after 1.e4 and 23.27 ms after 1.Na3,
down from 35.83 ms and 36.72 ms. The median sum of startup, move entry
and search fell by 33.35 ms and 33.09 ms respectively. Search alone
saved 13.73 ms and 13.58 ms. Reaching 33 virtual MHz requires saving
another 15.04 ms and 7.80 ms. These timings include the cost of saving
the position and use the guest clock model described in the
[timing method](i386.md#timing-method).

## V20 controls on the CoreP4X

The eight V20 programs played one game per opening in each build.
All 16 replies and all three guest durations per game matched the
original V20 board tests. The table gives search times in microseconds.
The first build tracked V20 stores and the second kept V20 instruction
writes outside the tracker.

| Program | 1.e4 original | First | Second | 1.Na3 original | First | Second |
|---|---:|---:|---:|---:|---:|---:|
| `centaur3` | 954,225 | 969,567 | 940,941 | 2,879,929 | 2,922,925 | 2,861,642 |
| `colossus` | 2,030,943 | 2,076,590 | 2,022,009 | 2,076,174 | 2,122,494 | 2,066,592 |
| `diogenes501` | 766,797 | 826,087 | 780,381 | 4,260,222 | 4,502,708 | 4,293,295 |
| `hiarcs1` | 370,038 | 375,376 | 378,215 | 690,387 | 699,889 | 701,780 |
| `nero53` | 852,364 | 902,970 | 862,621 | 4,252,298 | 4,354,871 | 4,224,941 |
| `psion213` | 535,588 | 542,534 | 526,735 | 1,460,005 | 1,473,942 | 1,450,431 |
| `rex230` | 1,523,445 | 1,549,725 | 1,510,348 | 1,537,092 | 1,561,995 | 1,522,722 |
| `zarkov304` | 2,053,718 | 2,052,173 | 2,012,857 | 7,474,222 | 7,646,444 | 7,399,943 |

Median paired search time fell by 2.63% from the first build and
by 0.64% from the original measurements. Five trials took longer
than the original, up to 2.21% for HIARCS 1 after 1.e4. The original
V20 timings predate the 386 work. These single measurements cannot
isolate small effects of the change.
