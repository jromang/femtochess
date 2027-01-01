# DOS reference PCs

[Results by game, opening and CPU](results.csv) for [#377](https://github.com/jromang/femtochess/issues/377).
Each game starts from the initial position as Black after 1.e4 or 1.Na3.
The [21 DOS programs supported at baseline](../dos.md) are controls. Another
14 versions cover the ten priorities in the issue. The second group adds
Chess Genius 2, MChess Pro 4, Rebel 7, Chessmaster 2000, 2100 and 3000,
Sargon III, Sargon 4, Complete Chess System, Chess Player 2150,
Grandmaster Chess, Chess Champion 2175 and Battle Chess. The issue tracks driver
support separately.

The runs produced **282 observed replies in 288 cases**. All six cases
completed for 20 of the 21 controls and all 27 candidate versions.
Rebel 12 stops with interrupt 06h under FreeDOS on these PCs.
It plays normally through the FemtoChess driver.

## Physical CoreP4X

The [board results](corep4x.csv) pair each opening with its three
86Box references, including missing cases. Board measurements use
microseconds. The PC columns use emulated milliseconds. Read the
`pc_interval` column before comparing them.

* For RexChess and Comet the reference starts at the visible search
  indicator. Both run without books, at four and two plies respectively.
  The board starts timing when the driver has queued the move. It stops
  when the program is ready and the driver has identified the legal reply.
  The two intervals include different amounts of display work.
* For other games the PC time includes the response to the last input.
  The board reports start-up, move entry and search separately. Book moves,
  timed levels, different settings and different replies all limit what
  can be inferred from these timings. Rebel 10 uses the driver's book-off
  setting. HIARCS 3, 6 and 7.1 use Instant.

`guest_search_us` measures virtual time. The 386 core charges one
microsecond per instruction or string iteration. The V20 uses a different
cycle model. Neither counter gives the physical speed of an Intel CPU.

To reproduce the table, build the CoreP4X benchmark with the `board-bench`
feature and `FEMTOCHESS_BENCH_OPENINGS='e2e4 b1a3'`. Repeat three times
from fresh games. Use one firmware revision per program. For the two
depth controls, also set `FEMTOCHESS_BENCH_FIXED=1` at build time. This
selects level 4 for RexChess and omits the books for RexChess and Comet
after archive verification. Keep those runs in a separate log. Only
the two controls are taken from that log. The report leaves times empty
for trials with inconsistent replies or guest search times.

```sh
PYTHONPATH=tools python3 -m vintage.pcbench.corep4x --fixed fixed.log board.log
```

### Interpreting the 288 physical trials

The first 47 versions used a diagnostic firmware with no user interface.
MChess Pro 8 ran with the display and radio initialised. In both cases the
start-up timer excludes USB transfer and archive verification. Each of the
48 versions has two positions and three trials.
All three replies and guest search times agreed for each position.

For MChess Pro 8 the physical board replied e6 to 1.e4 and d5 to 1.Na3.
Median search times were 479,504 and 392,502 µs respectively at the
installed level. Both are book moves. Keep these timings separate from
the fixed-depth trials below.

At four plies RexChess took 5,539 and 5,681 ms on the V20 interpreter
after 1.e4 and 1.Na3. Using the 386 JIT reduced these to 1,412 and
1,407 ms. A separate trace counted visits to the board update at
`CS:IP = 0563:8e56` between move entry and return to the command loop.
The CGA and EGA runs and all three reference CPUs gave 3,065 and 3,182
visits respectively. The board uses CGA. The main PC runs use EGA.
With the [offline entry points](../rv32/i386.md#offline-entry-points)
the board took 1,048 and 1,054 ms. Start-up rose by 20 ms to 1,892 ms.

Comet also gave the same moves at fixed depth. Its search differed.
Between displaying and clearing the search message, the 386DX reference
visited the instruction at offset `1585fh` 762 and 499 times. The driver
trace recorded 882 and 759 visits at the corresponding write. The
board and reference times cannot establish a CPU rating for this run.

## RexChess with the same graphics adapter

The CGA control runs the same executable with the same graphics files
as the CoreP4X. The BIOS equipment change affects only the temporary
machine. Keep these trials separate from the primary VGA results.

```sh
python3 -m tools.vintage.pcbench.bench --game rex230 --rex-cga --jobs 6 --repeat 3 > "$lab/rex-cga.csv"
```

| White | Black | CoreP4X | 386DX-33 | 486DX-33 | 486DX2-66 | Board updates |
|---|---|---:|---:|---:|---:|---:|
| e4 | e5 | 1,048 ms | 1,150 ms | 500 ms | 250 ms | 3,065 |
| Na3 | d5 | 1,054 ms | 1,180 ms | 500 ms | 245 ms | 3,182 |

All 18 PC trials showed four plies. A separate trace at the instruction
above counted updates after the final key and before the next command
prompt, excluding 20 during start-up. The driver interval runs from
submitting the move to recognising the reply, including work outside
the visible search. It beats the Bronze time in both positions, with
matching replies and work. These are two RexChess results. The clocks
and display events do not establish a general CPU equivalence.

With the dispatch changes below, three further trials per move gave
961,955 and 970,394 µs on the board. The guest step counts still match
the profiled runs in the CSV (8,151,526 and 8,348,134 respectively).

## Comet with a fresh game after start-up

Comet B62 changes its piece list during its initial search. Even with
identical pieces on each square this affects move ordering. Send Alt-P
to stop pondering, `an` to start a new game and `hash` to disable the
memory-dependent transposition table. Then set depth two. Keep the
book files out as in the main comparison.

Rebuild 86Box with [build.sh](build.sh) for the instruction markers.
Build the physical diagnostic with both `FEMTOCHESS_BENCH_FIXED=1` and
`FEMTOCHESS_COMET_CONTROL=1`. Its first move must be one of the two
controls. Report these logs separately from the original table.

```sh
python3 -m tools.vintage.pcbench.bench --game comet --comet-restart --jobs 6 --repeat 3 > "$lab/comet.csv"
python3 -m tools.vintage.pcbench.corep4x --comet-restart --fixed "$lab/comet.log"
```

Median microseconds between the guest starting to draw and erase the
search label, over three clean games on each platform. The two visits
are distinguished by the stack and string pointer. The PC uses the
emulated cycle counter and the board uses elapsed wall time. The
counts at PC offsets `1585fh` and `1687ch` also matched an independent
interpreter trace at the relocated addresses `11385fh` and `11487ch`.

| White | Black | CoreP4X | 386DX-33 | 486DX-33 | 486DX2-66 | Visits |
|---|---|---:|---:|---:|---:|---:|
| e4 | Nf6 | 382,936 | 587,721 | 296,394 | 150,962 | 1,802 / 312 |
| Na3 | Nf6 | 233,446 | 374,320 | 194,503 | 100,048 | 838 / 184 |

Both searches meet Bronze. The full driver intervals, including input
processing and board updates, were 610,854 and 466,325 µs.

### Cost of guest addresses and dispatch

After the [two-core trials](../rv32/i386-ahead.md), a single diagnostic
image selected one of four configurations before creating each guest.
Only the first translation logged at info level. Each cell below is the
median of three fresh starts on the physical board, in microseconds.
All 24 games replied Nf6 and took exactly 3,841,583 guest instructions
after e4 or 2,400,330 after Na3 between the same two markers.

| Configuration | Boot e4 | Boot Na3 | Matched e4 | Matched Na3 | Full e4 | Full Na3 |
|---|---:|---:|---:|---:|---:|---:|
| Control | 6,992,030 | 6,991,921 | 378,376 | 234,007 | 602,633 | 462,528 |
| Batch interpretation | 6,819,602 | 6,819,300 | 375,388 | 230,870 | 588,345 | 447,821 |
| Flat addresses | 6,676,558 | 6,676,787 | 353,748 | 221,064 | 573,086 | 444,869 |
| Both | 6,470,200 | 6,469,077 | 350,021 | 217,411 | 555,927 | 427,249 |

Batching avoids repeated cache lookups after a page has used its build
budget. The flat path checks the data and stack bases at dispatch, saving
three native instructions per ordinary LE memory operand. Together they
reduce the matched intervals by 7.5% and 7.1%. Reaching Silver still
requires savings of 53,627 and 22,908 µs. Compare rows within this run,
as firmware layout and diagnostics affect the timing.

Repeating the six measurements without the configuration switch gave
347,373 and 217,967 µs between the markers. The full driver intervals
were 553,597 and 428,232 µs. The replies and instruction counts matched
the four-way comparison in every trial.

### Indirect jumps and unaligned operands

Another 24 trials used the same markers, counts and replies. The larger
jump cache used an extra 28 KiB. Checking alignment sent unaligned
operands to the interpreter. All cells are medians of three trials in µs.

| Configuration | Boot e4 | Boot Na3 | Matched e4 | Matched Na3 |
|---|---:|---:|---:|---:|
| Control | 6,429,667 | 6,427,334 | 345,844 | 216,058 |
| 2,048 jump slots instead of 256 | 6,469,340 | 6,468,436 | 347,802 | 217,214 |
| Alignment check | 10,544,423 | 10,545,022 | 383,834 | 264,501 |
| Both | 10,555,757 | 10,556,459 | 381,356 | 262,672 |

Neither change improved either position. The release keeps the smaller
cache and handles unaligned operands inside the translated code.

### Budget checks in groups

A diagnostic build checked the instruction budget on entry, at local
jumps and after a group of translated instructions. It returned control
to the interpreter for short remainders. The 24 physical trials all
returned Nf6 with the same instruction counts as the control.

| Instructions per group | Boot e4 | Boot Na3 | Matched e4 | Matched Na3 |
|---|---:|---:|---:|---:|
| 1 (control) | 6,538,496 | 6,538,815 | 349,462 | 219,725 |
| 4 | 6,888,966 | 6,888,553 | 373,449 | 234,372 |
| 12 | 8,117,946 | 8,118,445 | 430,934 | 272,367 |
| 24 | 10,266,979 | 10,269,236 | 541,937 | 343,686 |

Each cell is the median of three trials in µs. Every grouping increased
both start-up time and search time. Keep the per-instruction check.

### Registers, scheduling and writes to translated pages

Two further experiments each compared four settings on 24 fresh games.
In each set the control and both changes shared one diagnostic image.
Compare times within a set. Nf6 and the two instruction counts were
unchanged throughout. The figures are medians of three trials in µs.

| Set | Configuration | Boot e4 | Boot Na3 | Matched e4 | Matched Na3 |
|---|---|---:|---:|---:|---:|
| J | Control | 6,522,267 | 6,522,020 | 347,422 | 218,392 |
| J | P4 load scheduling | 6,528,437 | 6,526,673 | 346,145 | 217,534 |
| J | Direct register operands | 6,470,030 | 6,470,246 | 344,089 | 216,270 |
| J | Both | 6,474,942 | 6,474,228 | 342,828 | 215,396 |
| K | Control | 6,543,190 | 6,542,415 | 350,109 | 219,669 |
| K | Skip redundant validation | 6,410,968 | 6,411,670 | 337,175 | 206,851 |
| K | Two aligned reads for an unaligned dword | 6,531,911 | 6,532,777 | 350,081 | 219,555 |
| K | Both | 6,400,562 | 6,400,763 | 337,345 | 206,711 |

Direct operands saved about 1% in search and 52 ms at start-up. The
scheduler used by the 68000 translator saved another 1.3 and 0.9 ms in
search, less than its cost at start-up. Keep direct operands alone.

When a store changes translated code, even a known entry can fail
validation. Once a page has used all its builds, the interpreter can
finish the current batch without retrying that image at each instruction.
The next dispatch validates it again. This cut matched times by 3.7% and
5.8%. Keep the byte loads for unaligned data. Two aligned reads saved
under 0.2 ms in either search and slightly slowed one combination.

### Retest without experimental switches

With direct register operands and one check per batch for invalid
translations, three fresh trials per position on the physical CoreP4X
gave the following medians in µs. Boot starts after transfer over USB.
The 18 replies and guest step counts matched the earlier board runs.

| Game | White | Black | Boot | Input | Driver search | Matched search |
|---|---|---|---:|---:|---:|---:|
| Comet | e4 | Nf6 | 6,335,027 | 1,898 | 529,360 | 331,495 |
| Comet | Na3 | Nf6 | 6,335,192 | 1,894 | 404,748 | 203,140 |
| RexChess | e4 | e5 | 1,777,000 | 7,613 | 966,776 | — |
| RexChess | Na3 | d5 | 1,776,890 | 7,632 | 975,196 | — |
| HIARCS 7.1 | e4 | c5 | 679,525 | 20,950 | 60,201 | — |
| HIARCS 7.1 | Na3 | e5 | 679,558 | 22,111 | 44,996 | — |

Comet saved 4.6% and 6.8% between the markers compared with the
previous retest without switches. Silver requires another 35,101
and 8,637 µs. RexChess took about 5 ms longer per reply and still
beat the CGA Bronze reference. HIARCS used Instant, so its response
times cannot establish a CPU rating.

### Conditional instructions, stack alignment and DOS allocations

The host trace counted native entries between Comet’s two search
markers and over RexChess’s full driver search. The guest instruction
counts stayed fixed. These entries include returns to the dispatcher
even when it immediately re-enters translated code.

| Game | White | Guest instructions | Native entries before | Native entries after | Interpreted before | Interpreted after |
|---|---|---:|---:|---:|---:|---:|
| Comet | e4 | 3,841,583 | 17,850 | 6,842 | 30,628 | 27,436 |
| Comet | Na3 | 2,400,330 | 11,752 | 4,154 | 24,638 | 22,887 |
| RexChess | e4 | 8,151,118 | 71,821 | 37,032 | 175,526 | 94,306 |
| RexChess | Na3 | 8,347,714 | 72,659 | 37,163 | 174,754 | 92,306 |

The physical CoreP4X ran 72 fresh games with four configurations in
one diagnostic image. Rotate the first configuration for each of the
three passes. Each cell gives the median of three trials in µs. Use
Comet’s markers for the matched search and the driver interval for
RexChess and HIARCS.

* The first change translates SETcc, LOOPE and LOOPNE and allows odd
  real-mode stack pointers. RexChess repeatedly pushed and popped
  words at odd addresses.
* For Comet and HIARCS the second change links pages across DOS memory
  allocations. The destination code must fit in the original window
  and pass validation. Every data access retains the caller’s limit.
* For RexChess the second change keeps only the low 16 bits of each
  general-purpose register in native code. An instruction with an
  operand or address size override returns to the interpreter.

| Game | White | Control | First only | Second only | Both |
|---|---|---:|---:|---:|---:|
| Comet | e4 | 332,644 | 321,908 | 326,043 | 315,776 |
| Comet | Na3 | 206,023 | 198,240 | 200,580 | 193,842 |
| RexChess | e4 | 978,029 | 845,974 | 939,125 | 782,706 |
| RexChess | Na3 | 992,978 | 843,625 | 944,624 | 786,179 |
| HIARCS 7.1 | e4 | 61,666 | 61,724 | 61,625 | 61,682 |
| HIARCS 7.1 | Na3 | 52,639 | 52,614 | 52,713 | 52,586 |

All four configurations agreed on replies and guest work for each
position. With both changes Comet saved 5.1% and 5.9% and RexChess
saved 20.0% and 20.8%. HIARCS search changed by less than 0.2% and
boot took about 5 ms longer. Its Instant setting produced different
guest counts from the previous retest, so compare only within this run.

### Retest on the 0.3.3 code base

The board ran another 18 fresh games without configuration switches.
All six combinations of moves and guest counters matched the 72 trials.
Times are medians in µs. Total covers the engine call after archive
transfer and includes the driver search. Comet’s matched interval is
part of that search. The other engines have no equivalent pair of markers.

| Game | White | Black | Boot | Input | Driver search | Matched search | Total |
|---|---|---|---:|---:|---:|---:|---:|
| Comet | e4 | Nf6 | 5,918,376 | 1,867 | 509,748 | 315,547 | 6,433,576 |
| Comet | Na3 | Nf6 | 5,919,161 | 1,867 | 390,926 | 192,384 | 6,315,568 |
| RexChess | e4 | e5 | 1,464,927 | 7,506 | 794,936 | — | 2,290,658 |
| RexChess | Na3 | d5 | 1,465,439 | 7,506 | 795,974 | — | 2,292,765 |
| HIARCS 7.1 | e4 | c5 | 699,452 | 22,039 | 61,892 | — | 787,701 |
| HIARCS 7.1 | Na3 | e5 | 699,459 | 23,286 | 52,985 | — | 780,182 |

Comet finished 2,119 µs ahead of the 486DX-33 reference after Na3
and 19,153 µs behind after e4. Its three Na3 intervals ranged from
192,303 to 192,428 µs. RexChess beat the CGA 386DX-33 on both moves,
with gaps of 294,936 and 295,974 µs to the 486DX-33. The driver
interval includes display work, so it only approximates the PC interval.

The minimum free heaps during the isolated benchmark were 151 KiB of
DMA-capable internal memory and 12,888 KiB of PSRAM. The regular
firmware grew from 14,807,264 to 14,808,912 bytes on the same base
(`5f9d136e`). These runs did not include the tutor.

### Shorter paths in the DOS translator

The CoreP4X ran eight editions, three openings and three fresh games per
opening on each of four builds. All 288 trials agreed across builds on
the reply and the guest counters for boot, input and search, including
Comet’s label interval. The table gives medians in µs. Comet uses the
label interval. The other programs use the driver search interval.

Each column adds one change to the preceding build. The baseline is
`f7cce6ec`. Layout moves unaligned dword accesses off the main path and
simplifies word operations and signed branches. Limit keeps the address
bound in a register. Arithmetic reuses results for flags and writeback.

| Program | White | Reply | Baseline | Layout | Limit | Arithmetic | Time saved |
|---|---|---|---:|---:|---:|---:|---:|
| Comet B62 | e4 | g8f6 | 316,637 | 299,402 | 295,116 | 295,524 | 6.7% |
| Comet B62 | Na3 | g8f6 | 193,157 | 183,665 | 181,807 | 181,271 | 6.2% |
| Comet B62 | g4 | g8f6 | 274,592 | 259,295 | 255,558 | 254,966 | 7.1% |
| RexChess 2.30 | e4 | e7e5 | 783,553 | 788,078 | 760,699 | 753,031 | 3.9% |
| RexChess 2.30 | Na3 | d7d5 | 794,039 | 784,860 | 764,958 | 755,316 | 4.9% |
| RexChess 2.30 | g4 | d7d5 | 623,745 | 615,568 | 601,495 | 595,249 | 4.6% |
| HIARCS 7.1 | e4 | c7c5 | 61,735 | 61,125 | 60,910 | 60,650 | 1.8% |
| HIARCS 7.1 | Na3 | e7e5 | 52,664 | 52,188 | 52,180 | 51,960 | 1.3% |
| HIARCS 7.1 | g4 | d7d5 | 50,573 | 50,149 | 49,982 | 49,812 | 1.5% |

All three final Comet trials fit within the 486DX-33 medians of
296,394 and 194,503 µs. The ranges were 295,463–296,175 µs after e4
and 181,204–181,286 µs after Na3. The margin on e4 is small. The full
driver search after e4 took 484,939 µs and the cold call including
boot took 6,048,299 µs, down from 6,474,565 µs.

RexChess beats the 386DX-33 CGA reference on both openings. It still
takes about 253 and 255 ms longer than the 486DX-33. The PC uses visible
screen updates while the driver includes display work. HIARCS uses
Instant. Its search after e4 saved 1,085 µs but the cold call took
2,557 µs longer. The g4 runs have no reference PC timing.

The other five editions were PowerChess 5.3 and 6.0 and YChess 1.08,
1.09 and 1.10. Their median searches saved 0.7–3.6%. The regular
firmware sizes were 14,832,736, 14,833,456, 14,833,744 and 14,833,760
bytes respectively across the four builds. The final diagnostic had
at least 151 KiB of free DMA-capable internal memory and 12,876 KiB
of free PSRAM during these isolated games with the tutor off.

### Direct addresses in real mode

The CoreP4X ran the same 73-edition catalogue on both builds, starting
from `b9b4ee2b`. When a real-mode address has no base or index register,
the displacement gives the alignment. The translator can use a native
load or store for an aligned operand while still checking the current
segment, memory limit and any overlap with translated code. For packed
words it loads both bytes before shifting the high byte.

All 180 trials agreed on guest counts and replies across builds. Each
median in µs covers three fresh games. Use the label interval for Comet
and the driver search interval for the other programs.

| Program | White | Reply | Baseline | Direct | Time saved |
|---|---|---|---:|---:|---:|
| Comet B62 | e4 | g8f6 | 292,557 | 288,275 | 1.5% |
| Comet B62 | Na3 | g8f6 | 179,215 | 177,571 | 0.9% |
| Comet B62 | g4 | g8f6 | 252,331 | 250,127 | 0.9% |
| RexChess 2.30 | e4 | e7e5 | 755,200 | 740,616 | 1.9% |
| RexChess 2.30 | Na3 | d7d5 | 755,087 | 745,244 | 1.3% |
| RexChess 2.30 | g4 | d7d5 | 595,449 | 589,819 | 0.9% |
| HIARCS 7.1 | e4 | c7c5 | 60,946 | 60,234 | 1.2% |
| HIARCS 7.1 | Na3 | e7e5 | 52,131 | 51,678 | 0.9% |
| HIARCS 7.1 | g4 | d7d5 | 49,896 | 49,564 | 0.7% |

After e4 and Na3 the Comet medians beat the 486DX-33 by 8,119 and
16,932 µs. The measured ranges were 288,101–289,424 and 177,518–177,622 µs.
RexChess beat the CGA 386DX-33 but still took 240,616 and 245,244 µs
longer than the CGA 486DX-33. The search intervals include display work
for RexChess. HIARCS used Instant. There is no PC reference for g4.

The other seven editions were ChessFiz 0.14 and 0.16, NOW 0.100, Nova
Chess 1.00, 1.11 and 1.12 and World Class Chess. In all, 26 of the 30
median searches were faster. The other four took between 155 and
3,935 µs longer, with a maximum relative increase of 0.70%.

Including start-up, Comet after e4 fell from 5,971,728 to 5,924,885 µs
and RexChess from 2,189,683 to 2,150,620 µs. Nova 1.00 and World Class
Chess took 7–23 ms longer across the three openings. The regular image
grew by 1,440 bytes to 14,845,728 bytes. Both diagnostic builds had
at least 151 KiB of DMA-capable internal memory and 12,872 KiB of PSRAM
free during the games with the tutor off.

### Philidor start-up and the 76-edition catalogue

The three COM editions load overlays between menu selections. Waiting
for their keyboard poll at the player’s stack depth lets the driver
submit the next key as soon as the menu is ready. The baseline used
fixed waits totalling 5.5 seconds of guest time before the final poll.

The CoreP4X ran three fresh games for each of e4, Na3 and g4 on both
builds. All 54 openings elicited Nf6. These medians after e4 are in µs.

| Edition | Start, fixed waits | Start, poll | First call, fixed waits | First call, poll |
|---|---:|---:|---:|---:|
| B1360 | 978,170 | 279,812 | 1,230,657 | 563,986 |
| B1420 | 958,082 | 279,338 | 1,211,157 | 574,630 |
| B1502 | 952,763 | 267,237 | 1,256,186 | 584,380 |

Across all nine positions, the first call saved 52.6–54.2%. The search
itself took 12–47 ms longer. Philidor plays timed blitz and sees a
different clock at the start of the search. Its search counts differed,
as did some later moves in the games as White. Use these results for
start-up latency only.

The regular image is 14,857,424 bytes, up 11,696 bytes from the
73-edition build. The diagnostic ran the same fixed-depth controls
as that build. Comet’s matched interval after e4 ranged from 293,866
to 294,008 µs. Its median beats the 486DX-33 median by 2,435 µs.
RexChess still takes 250,136 and 255,877 µs longer than the 486DX-33
on the two CGA controls. The following medians in µs describe the
whole build, including any effects of code and data placement.

| Program | e4 | Na3 | g4 |
|---|---:|---:|---:|
| Comet B62, matched labels | 293,959 | 178,735 | 251,962 |
| RexChess 2.30, driver search | 750,136 | 755,877 | 597,935 |
| HIARCS 7.1, Instant | 60,472 | 52,055 | 49,870 |

### First replies in the 79-edition catalogue

The physical CoreP4X ran the [28 additions](../dos.md) since the
51-edition catalogue in a single diagnostic with the tutor off. Each
median in ms covers three fresh games. All 252 replies matched the
[host openings](../rv32/dos-openings.csv). The first two columns
measure boot and driver search separately for e4. The last three
measure the whole first call, including input and other overhead.
Book hits and different time controls preclude a CPU rating here.

| Set | Boot | Search e4 | Total e4 | Total Na3 | Total g4 |
|---|---:|---:|---:|---:|---:|
| `chess88` | 22.0 | 132.0 | 182.5 | 184.0 | 176.9 |
| `chessfiz14` | 682.6 | 424.2 | 1,147.8 | 1,133.8 | 1,190.4 |
| `chessfiz16` | 673.8 | 433.9 | 1,148.7 | 1,138.9 | 1,204.3 |
| `edchess202` | 395.9 | 90.0 | 489.3 | 481.0 | 481.3 |
| `edchess230` | 366.9 | 92.1 | 462.3 | 458.1 | 459.1 |
| `edchess3` | 3,846.2 | 874.9 | 4,724.5 | 4,706.9 | 4,708.1 |
| `kchess12` | 741.3 | 563.8 | 1,323.0 | 1,312.6 | 1,304.7 |
| `kchess15` | 733.8 | 577.5 | 1,329.2 | 1,324.5 | 1,314.1 |
| `kchess20` | 765.3 | 599.8 | 1,383.0 | 1,382.3 | 1,375.2 |
| `kchess22` | 887.9 | 563.2 | 1,468.6 | 1,467.8 | 1,462.5 |
| `mychess` | 35.8 | 19.8 | 96.5 | 538.3 | 527.5 |
| `nova100` | 6,008.7 | 354.5 | 6,878.3 | 7,323.5 | 7,380.3 |
| `nova111` | 4,762.7 | 144.8 | 5,523.8 | 6,764.7 | 6,883.7 |
| `nova112` | 5,092.8 | 143.3 | 5,841.7 | 7,091.8 | 7,209.7 |
| `now100` | 1,501.5 | 880.6 | 2,385.8 | 2,242.3 | 2,242.8 |
| `phil1360` | 286.3 | 288.2 | 577.8 | 578.4 | 593.0 |
| `phil1420` | 287.1 | 298.2 | 588.5 | 580.5 | 580.2 |
| `phil1502` | 274.2 | 319.6 | 597.1 | 583.8 | 591.3 |
| `power53` | 1,579.8 | 673.3 | 2,257.1 | 3,004.9 | 3,082.7 |
| `power60` | 3,299.0 | 424.4 | 3,727.6 | 4,500.8 | 4,484.8 |
| `siberian106` | 934.8 | 250.1 | 1,188.5 | 1,169.9 | 1,169.6 |
| `siberian201` | 1,926.4 | 3,539.0 | 5,469.0 | 5,448.0 | 5,441.6 |
| `siberian215` | 859.1 | 275.6 | 1,138.2 | 1,086.3 | 1,087.2 |
| `wappler` | 271.1 | 350.7 | 625.0 | 616.5 | 639.6 |
| `wcc87` | 1,014.8 | 272.3 | 1,344.2 | 1,533.5 | 1,540.0 |
| `ychess108` | 2,008.8 | 486.1 | 2,498.4 | 2,444.9 | 2,457.3 |
| `ychess109` | 1,939.2 | 455.5 | 2,398.2 | 2,349.7 | 2,358.3 |
| `ychess110` | 2,007.3 | 467.3 | 2,478.0 | 2,429.6 | 2,427.3 |

This run used the original Nova menu timings. The diagnostic also
predates a guard against stepping past EdChess 2.30's blocking DOS
read at a search time slice boundary. The 27 additional control games
matched the guest counts and replies of the 76-edition diagnostic.
The minimum free memory was 151 KiB of DMA-capable internal RAM and
12,868 KiB of PSRAM. With the guard the regular image measures
14,859,680 bytes, up 2,256 bytes for the three EdChess editions.

### Nova Chess menu timings

The title accepts Return a quarter of a guest second after launch.
Sending it at the very first keyboard check can lose the key. Each
menu click holds the button for a quarter second and releases it for
another quarter. Keep half a second per phase on the board. With the
shorter board interval 1.00 missed Na3 and some subsequent moves.
All 18 host sequences with the faster menus retained the original
positions and two-ply depth setting.

The physical CoreP4X repeated three fresh games per opening and
edition. Median first calls in ms include start-up. Nova saved
46.7–60.3% across the nine comparisons. Most of the gain is in
start-up. After e4 the 1.00 search itself took 7 ms longer.

| Set | e4 before | e4 after | Na3 before | Na3 after | g4 before | g4 after |
|---|---:|---:|---:|---:|---:|---:|
| `nova100` | 6878.3 | 3183.3 | 7323.5 | 3673.0 | 7380.3 | 3730.3 |
| `nova111` | 5523.8 | 2268.4 | 6764.7 | 3518.5 | 6883.7 | 3667.3 |
| `nova112` | 5841.7 | 2319.2 | 7091.8 | 3546.8 | 7209.7 | 3697.0 |

All 81 replies matched the first 79-edition diagnostic. Guest
counters also matched in all 54 non-Nova trials. The repeat includes
the EdChess keyboard guard. First calls took 1.8–2.3% longer in its
text editions and 4.4% longer in the preview. The latter took
4,930.9 ms after e4. The comparison includes code placement effects.
The regular image remains 14,859,680 bytes. Diagnostic memory minima
were unchanged with the tutor off.

| Control, median µs | e4 | Na3 | g4 |
|---|---:|---:|---:|
| Comet B62, matched labels | 289,354 | 177,868 | 250,925 |
| RexChess 2.30, driver search | 749,530 | 752,967 | 595,606 |
| HIARCS 7.1, Instant | 60,684 | 52,041 | 49,837 |

Comet’s matched interval after e4 ranged from 289,326 to 289,426 µs.
The medians beat the 486DX-33 by 7,040 µs on e4 and 16,635 µs on Na3.
RexChess beats the 386DX-33 on both CGA controls but takes another
249,530 and 252,967 µs compared with the 486DX-33. The g4 opening has
no PC reference. The timed HIARCS level does not establish a CPU speed.

### First replies in the 90-edition catalogue

The physical CoreP4X ran three fresh games for each opening in the
diagnostic firmware. The medians below include start-up, entering the
move and retrieving the reply after the archive has loaded. The game
settings differ and some replies come from opening books. These elapsed
times measure the wait for a player, not the strength of the engines.

| DOS programme | e4 (s) | Na3 (s) | g4 (s) |
|---|---:|---:|---:|
| Bluebush Chess | 0.410 | 0.414 | 0.412 |
| Bobby Fischer Teaches Chess | 0.547 | 0.644 | 0.541 |
| Cyrus | 1.554 | 1.529 | 1.502 |
| Diep 1.40 | 2.477 | 11.335 | 11.209 |
| Gandalf 2.1 | 5.079 | 5.071 | 5.072 |
| KnightStalker | 0.699 | 1.103 | 0.696 |
| Mephisto Advantage | 13.125 | 14.008 | 13.139 |
| Mirage | 1.181 | 2.759 | 2.723 |
| Patzer | 3.136 | 3.463 | 3.128 |
| SPOC | 0.926 | 1.124 | 0.970 |
| Virtua Chess | 5.052 | 4.054 | 4.044 |

Mephisto took 29.954, 30.857 and 29.965 seconds before dismissing the
first title with Space. All nine replies and the reference game matched.
Keep the original cursor delays on SPOC. Shortening them changed its
response to e4 from c6 to e6. Shorter waits on Cyrus and KnightStalker
also changed their reference games.

Virtua Chess took 9.866, 7.755 and 7.810 seconds with interpreted stack
accesses. Translating accesses within the 128 KiB high stack window
saved 48–49% of the total time without changing any of the nine replies
or guest instruction counts. The low interrupt stack still uses the
interpreter. The diagnostic image grew by 368 bytes. Minimum free memory
across the Virtua and control runs stayed at 151 KiB of DMA-capable RAM
and 12,862 KiB of PSRAM.

The final diagnostic run gave the following medians in microseconds on
the control intervals. Comet used the interval between on-screen labels.

| Control | e4 | Na3 | g4 |
|---|---:|---:|---:|
| Comet B62, two plies | 296,966 | 182,265 | 256,698 |
| RexChess 2.30, four plies | 747,739 | 750,653 | 593,508 |
| HIARCS 7.1, Instant | 61,024 | 52,433 | 50,251 |

The standard 0.3.4 application image measured 14,889,584 bytes with
the eleven additions, up from 14,851,776 at 76726f10. Both images
used the same elf2image options. The first screen reported 33 KiB of
free DMA-capable RAM and 16,534 KiB of free PSRAM. The diagnostic
measurements above exclude the normal interface and tutor workload.

### First replies in the 97-edition catalogue

The CoreP4X diagnostic ran three fresh games for each opening. All 63
replies matched the host interpreter. The medians cover DOS start-up,
input and the first reply after loading the archive. They include book
moves and the time needed to return control to the player. These trials
measure elapsed time and give no processor speed or playing strength rating.

| DOS programme | e4 (s) | Na3 (s) | g4 (s) |
|---|---:|---:|---:|
| Chess Genius 4 | 0.643 | 0.697 | 0.703 |
| HIARCS 2.1 | 1.132 | 1.288 | 1.131 |
| HIARCS 4.0 | 1.612 | 1.602 | 1.606 |
| MChess Pro 6 | 2.750 | 3.375 | 3.750 |
| MChess Pro 7 | 3.451 | 4.187 | 4.404 |
| Rebel Decade 3.0 | 9.280 | 9.956 | 10.042 |
| Rebel Century 1.2 | 12.526 | 12.618 | 12.677 |

Minimum free memory across the diagnostic runs was 151 KiB of
DMA-capable RAM and 7,191 KiB of PSRAM. The diagnostic omits the
normal interface and tutor. With the seven additions the standard
0.3.4 application image measured 14,908,160 bytes, an increase of
18,576 bytes over 7ab303cb with the same elf2image options.

### RexChess word operations on the CoreP4X

The host RV32 simulator counted 16,442,008 translated steps, 151,957
warm-up steps and 39,115 interpreter fallbacks across the two RexChess
controls at e7689654. Counting started just before the search. Nearly
99% of steps already ran in translated code. Sampling that code showed
frequent segment loads, checks for writes to executable memory and
copies of the result for sign and parity.

The CoreP4X ran three fresh games per opening and build. The table gives
median microseconds for the driver search with the book off at four plies.
Each column adds one change. The first experiment guarded stores above
all translated code. The second kept the packed word limit in a register
and started segment loads earlier. The final build derives sign, zero and
parity from one result where possible and uses the spare register for DS.

| White | Black | e7689654 | Stores | Addresses | Final | Time saved |
|---|---|---:|---:|---:|---:|---:|
| e4 | e5 | 751,361 | 741,009 | 715,900 | 699,453 | 6.9% |
| Na3 | d5 | 760,275 | 746,131 | 717,651 | 701,998 | 7.7% |
| g4 | d5 | 599,500 | 591,984 | 572,669 | 563,383 | 6.0% |

RexChess still took 199 and 202 ms longer than the 486DX-33 CGA
controls. The driver interval includes display work. There is no PC
control for g4. Stores below the end of translated text return to the
interpreter. Above it, the snapshot must compare RAM even when a page
has a clean tag. This increased input time from 7.5 to 16.8 ms. The
complete first reply after archive transfer still saved 87–108 ms.

| White | Boot before | Boot after | Total before | Total after |
|---|---:|---:|---:|---:|
| e4 | 1,382,296 | 1,314,048 | 2,163,059 | 2,060,861 |
| Na3 | 1,381,458 | 1,313,857 | 2,171,032 | 2,063,423 |
| g4 | 1,382,416 | 1,313,584 | 2,011,330 | 1,924,537 |

The two other controls used the full register layout. Comet B62 used
the interval between labels at two plies with book and hash disabled.
HIARCS 7.1 used the driver search on Instant. All 54 baseline and final
games agreed on replies and guest step counts for boot, input, search
and the Comet label interval. Times below are medians in microseconds.

| Control | Build | e4 | Na3 | g4 |
|---|---|---:|---:|---:|
| Comet B62 | e7689654 | 299,017 | 181,083 | 257,382 |
| Comet B62 | Final | 298,332 | 182,521 | 257,756 |
| HIARCS 7.1 | e7689654 | 61,207 | 52,710 | 50,599 |
| HIARCS 7.1 | Final | 61,182 | 52,852 | 50,490 |

Minimum free memory in both diagnostic runs was 151 KiB of DMA-capable
internal RAM and 12,267 KiB of PSRAM with the interface and tutor off.
The standard 0.3.5 image grew from 15,007,664 to 15,009,392 bytes.
Six games in esp-emu with the normal driver settings passed 44 checks
each, including a takeback. Their settings differ from the timed runs.

### RexChess segment and display costs

The CoreP4X ran three fresh games for each opening at four plies in CGA
mode with the book off. Times are median microseconds. The baseline is
the final build of the preceding experiment. Each column adds one change.

| White | Black | 0d51114b | Segments | Display | Arithmetic | Time saved |
|---|---|---:|---:|---:|---:|---:|
| e4 | e5 | 699,453 | 668,328 | 639,841 | 642,593 | 8.1% |
| Na3 | d5 | 701,998 | 675,763 | 646,705 | 640,216 | 8.8% |
| g4 | d5 | 563,383 | 541,875 | 514,793 | 513,572 | 8.8% |

The translator checks that DS and SS can each address a complete word
at offset FFFFh before caching their bases. It repeats the check when
either segment changes. Leaving every segment change to the interpreter
cost about 98 ms at start-up in a separate nine-game trial. Snapshots
compare the 64 KiB banks visited by these segments. Other stores still
mark individual pages. Median input time fell from 16.8 to 13.4 ms.

In the host simulator two display routines accounted for 8,808 of
42,801 interpreter fallbacks across the e4 and Na3 searches. Both wrote
data in the code segment. The translator can perform a fixed-address
store there when even the longest instruction at any candidate entry
would miss the bytes written. It invalidates aliases in other pages.
The last build also keeps the carry bit until writeback. Its e4 search
took 2.8 ms longer than the display build, but all three complete replies
were faster. The gaps to the 486DX-33 CGA reference are 143 and 140 ms.

| White | Boot before | Boot after | Total before | Total after |
|---|---:|---:|---:|---:|
| e4 | 1,314,048 | 1,194,918 | 2,060,861 | 1,880,900 |
| Na3 | 1,313,857 | 1,194,924 | 2,063,423 | 1,879,208 |
| g4 | 1,313,584 | 1,194,245 | 1,924,537 | 1,752,069 |

The 54 baseline and final games agreed on replies and guest step counts
for boot, input, search and Comet’s label interval. The other controls
changed by at most 0.5% relative to 0d51114b.

| Final control | e4 | Na3 | g4 |
|---|---:|---:|---:|
| Comet B62, two plies | 299,792 | 182,672 | 257,817 |
| HIARCS 7.1, Instant | 61,184 | 52,732 | 50,352 |

The minima stayed at 151 KiB of free DMA-capable internal memory and
12,267 KiB of free PSRAM with the interface and tutor off. Six games
with normal driver settings in esp-emu passed 44 checks each. The
standard firmware grew from 15,009,392 to 15,010,608 bytes.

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
These host checks establish correctness. The separate physical timings
are in [the board results](corep4x.csv).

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
| MChess Pro 4 and 5 | `mcp4`, `mcp5` | `mcp4`, `mcp5` |
| MChess Pro 8 | `mcp8` | `C.BAT`, Enter at the title screen, five seconds per move, tournament book |
| Chess Genius 2, 3 and 5 | `genius2`, `genius3`, `genius5` | `cg2`, `cg3`, `cg5` |
| Fritz 3 | `fritz3` | `fritz3 /X` |
| Chess System Tal | `cstal` | `chess` |
| Complete Chess System | `ccs` | `chess` with the original DATAFILE and PIECESET folders |
| Chess Champion 2175 | `cc2175` | `chess106`, Alt-D for 2D, Tournament with thinking time 00:20 |
| Grandmaster Chess | `gmchess` | `gmchess`, Enter, 15 minutes per game, standard book |
| Chess Player 2150 | `cp2150` | `cp2150`, F1 for English, Alt-D then Up and Enter for 2D EGA, Alt-E and Alt-F to disable pondering and sliding pieces |
| Battle Chess | `battle` | `chess` with `ALLCANM1` and `ALLCANM2`, keyboard and 2D board, level 1 |
| The Fidelity Chessmaster 2100 | `cm2100` | `cm2100` |
| Rebel 7 | `rebel7` | `rebel7 W6` |
| Rebel 8, 9 and 10 | `rebel8`, `rebel9`, `rebel10` | `rebel8`, `rebel`, `rebel` |
| TascBase with The King 2.55 | `tascbase` | `tascbase` with King386 |
| Gideon | `gideon` | `gideon` |
| Sargon III | `sargon3` | `sargon3 -g` with minimal FreeDOS configuration, F10 for easy play |
| Sargon 4 | `sargon4` | `sargon4` with resources under `C:\CHESS\SARGON\V4` |
| Sargon V | `sargon5` | `sargon5` |
| HIARCS 3 and 6 | `hiarcs3`, `hiarcs6` | `hiarcs -s` |

Use the installed edition of MChess Pro 8 with its supplied launcher and
support files at the ZIP root. Launching `MCP8.EXE` directly brings up a
CD prompt. The launcher completed all six FreeDOS trials without a CD
mounted. The fourth coordinate key submits the move, so timing starts
on that key. The three PCs replied e5, c6 and e6 respectively to 1.e4
and all played d5 after 1.Na3. Separate MS-DOS 7.1 trials with the same
executable produced c6, e5 and c5 after 1.e4 and d5 after 1.Na3.
Only the FreeDOS trials contribute to the CSV files.

For an independent fixed-depth check of MChess Pro 8, start a fresh
FreeDOS guest for each case. At the initial position press F1, Right
twice, Down three times and Enter. Accept the suggested four plies
with Enter, or use Backspace, 2, Enter for two plies. Press K and U
once each to disable the engine and user books. Check the depth and
the book settings before typing the move.

All three reference CPUs showed the following results. The counts
come from the DOS positions display. Keep these trials separate from
the default book timings and the UCI rewrite's node counts.

| Plies | Move | Reply | Positions | Evaluation |
|---|---|---|---:|---:|
| 2 | e2e4 | d7d5 | 597 | −0.32 |
| 2 | b1a3 | e7e5 | 310 | +0.15 |
| 4 | e2e4 | d7d5 | 12,827 | −0.38 |
| 4 | b1a3 | e7e5 | 7,035 | +0.44 |

The FemtoChess interpreter and RV32 simulator reproduced all four replies
using the driver's two depth settings. Only the reference PCs supplied the
position counts and evaluations in this table. The two-ply selection uses
the Backspace scan code to clear the suggested four.

For the Complete Chess System reference disk omit the two unused
`PIECESET/B&W_VGA.*` files. The disk builder rejects ampersands.
The normal VGA pieces and book stay enabled. Use algebraic input with
an uppercase N for Na3. After 1.e4 the reference chooses e5 and the
FemtoChess emulator chooses c6, so those times measure different replies.

The Chessmaster 3000 (1.0.5) loads the VGA data and the overlays in
`CM.EXE` directly. Play → Response Controls defaults to five seconds
per move. The PCs played e5, c6 and d6 respectively after 1.e4 with
the book mounted. The driver reads the completed display copy.

The Chessmaster 2000 runs directly from `CM.EXE` with `CM.DAT`.
Level 1 allows 60 moves in five minutes. After e4 the reference PCs
played Nf6, d6 and e5 respectively. The board replied Nc6. The driver
can also observe the reply while the guest is already pondering, so
these response times include some work after the move.

Chess Champion 2175 displays the opening name over the board. The
driver lets its timer run until that window closes. The PCs played
d5 after Na3 in 2.56, 2.14 and 1.82 seconds respectively. All used
the default book. After e4 the 386 played Nf6 and both 486s played c6.

Grandmaster Chess uses its 640 × 480 VESA board. After Na3 the three
PCs chose e5 in 35.14, 20.50 and 18.08 seconds respectively. The
CoreP4X chose d5 in 4.19 seconds. The different replies and the game
clock preclude a speed rating. Replies to e4 varied even among the PCs.

Chess Player 2150 uses the Average level with its book. All machines
replied Nf6 to Na3. The board took 906 ms and the reference 386 took
1,160 ms. Without matching search counts this remains a response time
comparison. After e4 the board played c6 and none of the reference PCs
did.

For a spot check, pass `--game rex230 comet --cpu 386 --move b1a3`.
Use `--repeat 3` for three trials of every selected profile.
Inspect before and after frames with `--shots target/dos-lab/proof`.
Keep the raw CSV with archive SHA-256 values, screenshots, machine
firmware, CMOS, guest disks and game files local. Only the aggregate
report belongs alongside the protocol.
