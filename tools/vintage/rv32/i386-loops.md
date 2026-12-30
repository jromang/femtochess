# Compiling tight 386 loops during the first time slice

The [386 compiler](i386.md) usually waits for 4,096 visits to a page.
This keeps infrequently used code out of the 2 MiB arena. An uninterrupted
run of 768 instructions on a 512-byte page must revisit an instruction
address. It also leaves up to a quarter of the 1,024-step time slice to
use a translation.

The interpreter counts consecutive steps on the same page and segment.
After 768 steps it returns to dispatch with enough credit to compile on
the next visit. The ordinary threshold can still be reached first. A
stop, exhausted budget or return to an entry considered in the last
build breaks the run. The same rule applies to untranslated paths on
an existing page. The build limit, byte checks and clock guards stay
in force. The engine compiles synchronously on its own core.

## Host replays

The RV32 simulator played 1.Na3, 2.d4 and the alternative 2.Nf3 after
takeback with each of the 13 programs. All replies matched the interpreter.
The instrumented builds counted 2,534 and 2,638 published images.
Their cumulative size grew from 16,854,984 to 17,232,616 bytes (2.24%).
These totals count every publication including replacements across
games. They do not measure peak memory use.

For HIARCS 7.1, the first game published 57 images during startup
instead of 54, adding 16,760 bytes. The reply to 1.Na3 used the same
three image sizes in both builds. The table shows when each was
published, in guest ticks from startup. A step takes eight ticks.

| Page base | Bytes | Baseline ticks | Early compilation ticks | Steps earlier |
|---|---:|---:|---:|---:|
| `38bf0` | 14,596 | 58,458,896 | 58,458,896 | 0 |
| `2fc50` | 7,488 | 59,207,584 | 59,189,096 | 2,311 |
| `3fff0` | 5,372 | 60,434,088 | 60,392,408 | 5,210 |

## Physical CoreP4X

The [board results](i386-loops.csv) use the first game per opening
and the [same timing method](i386.md#timing-method) as the
[snapshot baseline](i386-snapshot.csv). Speedup divides the baseline
search time by the new search time. The diagnostic has no user interface.

| Program | 1.e4 speedup | Virtual MHz | 1.Na3 speedup | Virtual MHz |
|---|---:|---:|---:|---:|
| `socrates95` | 1.056× | 29.07 | 1.019× | 35.02 |
| `genius1` | 1.016× | 110.38 | 1.048× | 124.45 |
| `fritz2` | 0.989× | 33.07 | 1.006× | 41.19 |
| `hiarcs71` | 1.076× | 29.94 | 1.100× | 32.55 |
| `wchess105` | 0.998× | 59.05 | 0.996× | 96.55 |
| `nimzo35` | 0.990× | 51.91 | 0.997× | 57.93 |
| `comet` | 1.009× | 66.38 | 1.004× | 53.74 |
| `isichess25` | 0.994× | 32.76 | 0.984× | 30.70 |
| `kallisto2` | 1.005× | 57.61 | 1.005× | 56.98 |
| `mchess171` | 0.986× | 50.43 | 0.999× | 21.46 |
| `tiger10` | 0.980× | 43.39 | 1.004× | 82.28 |
| `zeus31` | 1.009× | 59.24 | 1.015× | 59.19 |
| `rebel12` | 0.995× | 74.77 | 1.001× | 83.06 |

Search took less time in 15 of 26 trials. The largest increase was
2.06% for Tiger after 1.e4. Median throughput rose from 55.12 to
55.36 virtual MHz, with the same 20 trials reaching 33. Median
paired speedups were 1.004× for search and 1.007× from startup to
reply. The latter time fell in 23 trials. Only HIARCS had repeats,
so small differences elsewhere may reflect timing variation.

The 26 trials published 3,460 images totalling 21,950,040 bytes,
up from 3,237 and 21,043,196 bytes. The arena remains 2 MiB.
Minimum free PSRAM fell from 3,051 to 3,048 KiB and minimum free
DMA-capable memory remained 151 KiB. The release image grew by
32 bytes to 14,650,208 bytes. With the interface running in esp-emu,
Fritz, HIARCS, Socrates and Rebel passed 44 checks each. Rebel recorded
minima of 2,975 KiB free PSRAM and 50 KiB free DMA-capable memory.

## HIARCS 7.1 at Instant

The board played two extra fresh games per opening. All 30 replies
and all three guest durations per game matched the [interpreter](i386.csv).
Times below are elapsed microseconds for search. Each throughput
uses the median of the three games.

| Opening | Reply | Baseline median | Three searches | Median | Virtual MHz | Time saved |
|---|---|---:|---|---:|---:|---:|
| 1.e4 | c5 | 95,958 | 89,182 / 89,253 / 89,234 | 89,234 | 29.92 | 7.01% |
| 1.Na3 | e5 | 75,306 | 68,448 / 68,420 / 68,382 | 68,420 | 32.56 | 9.14% |

Median time from startup through reply fell from 1,118,849 to
1,088,296 µs after 1.e4 and from 1,099,123 to 1,068,678 µs after
1.Na3. Each game published 60 images totalling 411,096 bytes.
At eight ticks per guest step the searches still need to save
8.32 ms and 0.91 ms respectively to reach 33 virtual MHz. The
virtual clock measures emulator throughput. Comparing it with a
physical 386DX-33 would require timings on that machine.
