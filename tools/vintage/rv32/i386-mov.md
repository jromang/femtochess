# Word moves during 386 page warm-up

A host trace of HIARCS 7.1 at Instant recorded the first opcode byte
of each interpreted instruction in the first reply. It excluded BIOS
services, translated instructions and the interpreter's reference run.
The [baseline](i386-loops.md) already compiles long loops early.

| Opening | Interpreted instructions | Unprefixed MOV (88h–8Bh) | Word MOV (89h or 8Bh) | Word MOV between registers |
|---|---:|---:|---:|---:|
| 1.e4 | 43,317 | 13,412 | 11,121 | 3,960 |
| 1.Na3 | 24,665 | 6,284 | 5,313 | 1,882 |

These are candidates across all interpreted instructions. The shortcut
only runs while the interpreter collects instruction boundaries. In
16-bit code it reads the opcode and ModR/M byte together when both
are available within the segment. Unprefixed word moves use the
existing register and memory operations with a constant operand width.
This keeps the same displacement decoding, bounds checks, invalidation
of translated pages and snapshot write tracking.

The usual decoder handles an opcode at FFFFh, a truncated pair,
prefixes and 32-bit code. A test executes a move at both FFFEh and
FFFFh, placing the remaining bytes at offset zero. It reads a value
written through a negative BP displacement and checks the full EAX
value in guest memory.

Across 13 RV32 simulator replays, the move sequences and native entry
counts matched the baseline for each program, with 12,400,698 entries
in total. Both sets of recorded RV32 instruction checks passed without
changing the reference images.

The CoreP4X release image grew by 224 bytes to 14,650,432 bytes.
With the interface running in esp-emu, HIARCS, Fritz, Socrates and
Rebel each passed 44 checks. Rebel recorded the same minima of
2,975 KiB free PSRAM and 50 KiB free DMA-capable memory.

## Physical CoreP4X

The [timings](i386-mov.csv) follow the [board method](i386.md#timing-method)
without the interface. The table compares the first trial per opening
with the [early loop compilation build](i386-loops.csv). Speedup is
the baseline search time divided by the new search time.

| Program | 1.e4 speedup | Virtual MHz | 1.Na3 speedup | Virtual MHz |
|---|---:|---:|---:|---:|
| `socrates95` | 0.996× | 28.95 | 0.996× | 34.87 |
| `genius1` | 0.999× | 110.23 | 0.996× | 123.90 |
| `fritz2` | 1.013× | 33.51 | 1.018× | 41.93 |
| `hiarcs71` | 1.051× | 31.46 | 1.030× | 33.53 |
| `wchess105` | 0.996× | 58.83 | 0.998× | 96.39 |
| `nimzo35` | 0.995× | 51.65 | 0.998× | 57.79 |
| `comet` | 0.997× | 66.16 | 0.998× | 53.63 |
| `isichess25` | 0.999× | 32.74 | 1.004× | 30.82 |
| `kallisto2` | 0.999× | 57.53 | 0.997× | 56.81 |
| `mchess171` | 1.006× | 50.76 | 1.009× | 21.66 |
| `tiger10` | 1.008× | 43.74 | 1.008× | 82.92 |
| `zeus31` | 1.005× | 59.55 | 1.003× | 59.39 |
| `rebel12` | 0.996× | 74.47 | 0.996× | 82.77 |

HIARCS after 1.Na3 brought the number of trials reaching 33 virtual
MHz from 20 to 21. Across the 26 searches, median throughput fell
from 55.36 to 55.22 virtual MHz. Eleven searches were faster. The
other 15 took up to 0.51% longer. The sum of startup, move entry
and search fell in 18 trials. Small differences in single games may
reflect timing variation. Only HIARCS had repeats.

Each game published the same sequence of image sizes as its baseline.
The first 26 games totalled 3,460 images and 21,950,040 bytes. The
diagnostic recorded the same minima of 3,048 KiB free PSRAM and
151 KiB free DMA-capable internal memory.

## HIARCS 7.1 at Instant

The board played three fresh games per opening, including the first
trial above. All 30 replies and all 90 guest phase durations matched
the [interpreter](i386.csv). The following search times are in
microseconds. The virtual clock uses the median time per opening.

| Opening | Reply | Baseline median | Three searches | Median | Virtual MHz | Time saved |
|---|---|---:|---|---:|---:|---:|
| 1.e4 | c5 | 89,234 | 84,885 / 85,007 / 84,973 | 84,973 | 31.42 | 4.78% |
| 1.Na3 | e5 | 68,420 | 66,449 / 66,500 / 66,519 | 66,500 | 33.50 | 2.81% |

Median startup took about 1.3 ms longer on both openings. Median
elapsed time from startup through reply fell from 1,088,296 to
1,084,912 µs after 1.e4 and from 1,068,678 to 1,067,730 µs after
1.Na3. All three searches after 1.Na3 exceeded 33 virtual MHz.
After 1.e4 the median search still needs to save 4.06 ms to reach
that rate. The rate measures guest steps in the emulator's clock
model. A comparison with a physical 386DX-33 needs a reference run.
