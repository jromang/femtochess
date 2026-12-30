# Address calculation during 386 warm-up

The [warm-up decoder](i386-warm-decode.md) handles unprefixed 16-bit
instructions. The general effective address function also handles
32-bit code, scaled indices, segment overrides and LEA. On RV32 it
saved the return address and eleven registers in a 48-byte stack
frame in the [baseline build](i386-warm-decode.csv).

The HIARCS 7.1 host trace at Instant recorded the opcode and the next
byte of each interpreted instruction. For moves, arithmetic, logic
and shifts handled directly by the warm-up loop, the second byte
holds the ModR/M fields. The table counts candidates across the
whole first reply, including interpreted steps outside the loop.

| ModR/M form | 1.e4 | 1.Na3 |
|---|---:|---:|
| Register | 11,132 | 5,480 |
| Base or index without displacement | 1,559 | 672 |
| Signed 8-bit displacement | 7,342 | 3,750 |
| 16-bit displacement with registers | 2,687 | 1,000 |
| Direct offset | 1,814 | 861 |
| All memory forms | 13,402 | 6,283 |

The interpreter and translator use the same symbolic address
decoder. The warm-up loop supplies the known operand and address
sizes. It can evaluate the offset in place and use the real-mode
segment base directly. Register forms skip the address calculation.
Prefixes, 32-bit code and LEA still use the general path.

A test uses BP and SI with a negative displacement. The sum wraps
at 16 bits before the CPU adds the stack segment base. A direct
access through DS updates the same word. A final read at FFFFh:0010h
must fault at the end of the 1 MiB RAM window without advancing the
guest clock.

## Checking the generated code

A first experiment passed address calculation as a closure to the
ModR/M decoder. The RV32 compiler emitted a separate 816-byte
function for that closure. The release image grew by 848 bytes.
On the CoreP4X, 23 of 26 searches slowed down and all 26 times
from startup through reply increased. Across three games per
opening, HIARCS took a median 83,735 µs after 1.e4 and 66,026 µs
after 1.Na3. Both exceeded the baseline. This variant was discarded.

The second experiment selects the addressing path at compile time.
The release and diagnostic ELFs both show a single path for the
common ModR/M instructions inside the dispatcher. It has no call to
the general effective address function or to a separate closure.
The dispatcher still reserves 224 bytes of stack. Its machine code
grew from 5,608 to 5,830 bytes in the release build.

The CoreP4X release image grew by 272 bytes to 14,652,176 bytes.
With the interface running in esp-emu, HIARCS, Fritz, Socrates and
Rebel each passed 44 checks. Rebel recorded the same minima of
2,975 KiB free PSRAM and 50 KiB free DMA-capable internal memory.

The host RV32 simulator replayed three replies per program with a
takeback. Each of the 13 move sequences and native entry counts
matched the baseline, totalling 12,400,698 entries. The reference
RV32 instruction images also matched.

## Physical CoreP4X

The [timings](i386-warm-address.csv) use the [board method](i386.md#timing-method)
without the interface. The table compares the first trial per opening
with the [warm-up decoder](i386-warm-decode.csv). Speedup is the
baseline search time divided by the new search time.

| Program | 1.e4 speedup | Virtual MHz | 1.Na3 speedup | Virtual MHz |
|---|---:|---:|---:|---:|
| `socrates95` | 1.004× | 29.19 | 1.000× | 34.87 |
| `genius1` | 1.011× | 111.98 | 1.011× | 125.67 |
| `fritz2` | 1.023× | 35.14 | 1.025× | 43.97 |
| `hiarcs71` | 1.046× | 33.73 | 1.022× | 34.88 |
| `wchess105` | 1.001× | 58.96 | 0.999× | 96.18 |
| `nimzo35` | 1.003× | 51.91 | 1.002× | 57.95 |
| `comet` | 1.006× | 66.63 | 1.005× | 53.87 |
| `isichess25` | 0.993× | 31.89 | 0.996× | 30.24 |
| `kallisto2` | 1.005× | 59.07 | 1.007× | 58.47 |
| `mchess171` | 1.015× | 53.18 | 1.029× | 23.48 |
| `tiger10` | 1.008× | 44.68 | 1.016× | 85.18 |
| `zeus31` | 1.007× | 59.74 | 1.007× | 59.42 |
| `rebel12` | 1.002× | 74.21 | 1.001× | 82.61 |

Median throughput rose from 55.72 to 55.91 virtual MHz. HIARCS
after 1.e4 brought the count reaching 33 from 21 to 22. Searches
finished sooner in 22 games. Including startup and move entry,
25 games finished sooner. Fritz after 1.e4 took 0.20% longer overall.
Median paired speedups were 1.006× for search and 1.004× overall.
Only HIARCS and IsiChess had repeats. Small differences in single
games may reflect timing variation.

The first 26 games published 3,460 images totalling 21,950,040 bytes.
Minimum free PSRAM stayed at 3,048 KiB and minimum free DMA-capable
internal memory at 151 KiB.

All 34 replies and 102 guest phase durations matched the
[interpreter](i386.csv). Each game published the same sequence of
image sizes as the corresponding baseline game.

## HIARCS 7.1 at Instant

Each build played three fresh games per opening. The table gives
search times in microseconds, including the first game in the CSV.
The virtual rate and time saving use the median search time.

| Opening | Reply | Baseline median | Three searches | Median | Virtual MHz | Time saved |
|---|---|---:|---|---:|---:|---:|
| 1.e4 | c5 | 82,816 | 79,155 / 79,106 / 79,106 | 79,106 | 33.75 | 4.48% |
| 1.Na3 | e5 | 65,251 | 63,868 / 63,938 / 63,953 | 63,938 | 34.84 | 2.01% |

All six searches exceeded 33 virtual MHz. The model charges eight
ticks per guest step. Comparing execution speed with a physical
386DX-33 still requires a run on that machine. Median elapsed time
from startup through reply fell from 1,066,995 to 1,059,470 µs after
1.e4 and from 1,050,413 to 1,045,311 µs after 1.Na3.

## IsiChess 2.5

The same three-game comparison shows a small increase in search
time on both openings. Times are in microseconds. The two repeats
per opening ran in a separate USB session on each build.

| Opening | Baseline median | Three searches | Median | Extra search time |
|---|---:|---|---:|---:|
| 1.e4 | 2,120,424 | 2,150,379 / 2,135,512 / 2,134,137 | 2,135,512 | 0.71% |
| 1.Na3 | 1,784,996 | 1,807,720 / 1,791,277 / 1,791,548 | 1,791,548 | 0.37% |

Including startup and move entry, the median time to reply fell by
0.25% after 1.e4 and 0.53% after 1.Na3.
