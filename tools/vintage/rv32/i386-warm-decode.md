# Decoding common instructions during 386 warm-up

The [word move experiment](i386-mov.md) identified a cost of
collecting guest instruction boundaries before translation. The
interpreter called the general decoder for each instruction other
than an unprefixed 16-bit word move. HIARCS 7.1 also uses many short
branches and byte operations while setting up a search.

The same host trace counted instructions by their first byte in
the first reply at Instant. It excludes BIOS services and translated
steps. The columns count candidates for the shortcut. Only instructions
executed during page warm-up can use it.

| Instruction family | 1.e4 | 1.Na3 |
|---|---:|---:|
| Word moves | 11,121 | 5,313 |
| Byte moves | 2,291 | 971 |
| Short conditional and unconditional jumps | 4,067 | 2,626 |
| Register pushes and pops | 2,552 | 1,504 |
| Arithmetic and logic with ModR/M operands | 6,029 | 2,817 |
| Group 1 immediate operations | 3,610 | 2,042 |
| Immediate shifts and rotates | 1,483 | 620 |
| All candidates | 31,153 | 15,893 |
| All interpreted instructions | 43,317 | 24,665 |

The warm-up loop reads two bytes together only in 16-bit code when
both bytes are available in RAM and in the current segment. A register
push or pop consumes just the first byte. A short branch uses the
second byte as a signed displacement relative to the following IP.
The other families use it as the ModR/M byte. They share the usual
operand decoder and instruction handlers, including their memory
checks and flag calculations. The regular decoder handles prefixes,
segment wrap, truncated pairs and 32-bit code.

The trace also shows which instructions still need the regular
decoder. Each row uses the first byte, with a second byte check for
near conditional jumps. A prefixed instruction counts only once.

| Outside the candidate set | 1.e4 | 1.Na3 |
|---|---:|---:|
| Near CALL (E8h), near RET, ENTER and LEAVE | 1,550 | 938 |
| Operand-size override (66h) | 1,381 | 1,087 |
| ES override (26h) | 1,051 | 856 |
| Near conditional jumps (0Fh 80h–8Fh) | 1,007 | 591 |
| Moves to or from segment registers | 655 | 557 |
| Accumulator moves with a direct offset | 597 | 324 |
| Other instructions | 5,923 | 4,419 |
| Total | 12,164 | 8,772 |

Instruction counts alone cannot predict the savings. For example,
184 instructions after 1.e4 and 126 after 1.Na3 begin with 66h 26h.
Both overrides must apply to the same instruction.

A synthetic program checks PUSH SP, a high-byte register copy, a
borrow followed by ADC, both outcomes of a short branch, a signed
immediate and a shift. It stops at two specified instruction boundaries
and checks the elapsed guest ticks and stored values.

## Host replays

The RV32 simulator replayed three replies per program, including
an alternative move after takeback. Each of the 13 move sequences
and native entry counts matched the word move build. The simulator
recorded 12,400,698 entries across the 13 games. Both sets of recorded
RV32 instruction checks passed with the existing reference images.

The CoreP4X release image grew by 1,472 bytes to 14,651,904 bytes.
With the interface running in esp-emu, HIARCS, Fritz, Socrates and
Rebel each passed 44 checks. Rebel recorded the same minima of
2,975 KiB free PSRAM and 50 KiB free DMA-capable internal memory.

## Physical CoreP4X

The [timings](i386-warm-decode.csv) follow the [board method](i386.md#timing-method)
without the interface. The table compares the first trial per opening
with the [word move build](i386-mov.csv). Speedup is the baseline
search time divided by the new search time.

| Program | 1.e4 speedup | Virtual MHz | 1.Na3 speedup | Virtual MHz |
|---|---:|---:|---:|---:|
| `socrates95` | 1.004× | 29.06 | 1.000× | 34.88 |
| `genius1` | 1.005× | 110.79 | 1.003× | 124.33 |
| `fritz2` | 1.025× | 34.37 | 1.023× | 42.88 |
| `hiarcs71` | 1.025× | 32.25 | 1.018× | 34.14 |
| `wchess105` | 1.001× | 58.90 | 0.999× | 96.25 |
| `nimzo35` | 1.002× | 51.74 | 1.001× | 57.82 |
| `comet` | 1.001× | 66.24 | 1.000× | 53.61 |
| `isichess25` | 0.981× | 32.10 | 0.985× | 30.36 |
| `kallisto2` | 1.022× | 58.80 | 1.022× | 58.08 |
| `mchess171` | 1.032× | 52.37 | 1.053× | 22.82 |
| `tiger10` | 1.014× | 44.34 | 1.011× | 83.87 |
| `zeus31` | 0.996× | 59.32 | 0.994× | 59.01 |
| `rebel12` | 0.995× | 74.09 | 0.998× | 82.57 |

Median search throughput rose from 55.22 to 55.72 virtual MHz.
The same 21 of 26 searches reached 33. Eighteen searches finished
sooner, with a median speedup of 1.003× across all 26. Including
startup and move entry, 15 trials finished sooner. For M-Chess, a
longer startup outweighed the search gains on both openings.
Small differences in single games may reflect timing variation.
Only HIARCS and IsiChess had repeat measurements in this build.

The first 26 games published 3,460 images totalling 21,950,040 bytes.
The diagnostic recorded minima of 3,048 KiB free PSRAM and 151 KiB
free DMA-capable internal memory, both unchanged.

All 34 replies and 102 guest phase durations matched the
[interpreter](i386.csv). Each game published the same sequence of
image sizes as the corresponding word move game.

## HIARCS 7.1 at Instant

Each build played three fresh games per opening. The table gives
search times in microseconds, including the first game in the CSV.
The virtual rate and time saving use the median search time.

| Opening | Reply | Baseline median | Three searches | Median | Virtual MHz | Time saved |
|---|---|---:|---|---:|---:|---:|
| 1.e4 | c5 | 84,973 | 82,808 / 82,864 / 82,816 | 82,816 | 32.24 | 2.54% |
| 1.Na3 | e5 | 66,500 | 65,250 / 65,318 / 65,251 | 65,251 | 34.14 | 1.88% |

Median elapsed time from startup through reply fell from 1,084,912
to 1,066,995 µs after 1.e4 and from 1,067,730 to 1,050,413 µs after
1.Na3. All three 1.Na3 searches exceeded 33 virtual MHz. The median
1.e4 search still needs to save 1.90 ms to reach that rate. The
clock model charges eight ticks per guest step. A comparison with
a physical 386DX-33 needs a reference run.

## IsiChess 2.5

Both searches were slower in the first run. Two further games per
opening ran in a separate USB session on the same firmware. All six
searches took longer than the single baseline for their opening.
Times are in microseconds.

| Opening | Baseline | Three searches | Median | Extra search time |
|---|---:|---|---:|---:|
| 1.e4 | 2,094,220 | 2,135,851 / 2,120,424 / 2,120,154 | 2,120,424 | 1.25% |
| 1.Na3 | 1,773,261 | 1,800,181 / 1,784,996 / 1,784,930 | 1,784,996 | 0.66% |

Including startup and move entry, the median time to reply rose
by 0.08% after 1.e4 and fell by 0.29% after 1.Na3.
