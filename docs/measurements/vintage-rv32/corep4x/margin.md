# ARB V2 and Fidelity 2265 on CoreP4X

The [December 19 survey](../../../../tools/vintage/rv32/corep4x/vintage.csv) put the three Fidelity V4 sets
within 1.5% of real time after 1.Na3. With the intervening firmware
changes, all three already exceeded 4.5× on that opening before this
experiment. Sargon 4.0 on the ARB V2 still had only 6% headroom.

## Physical trials on December 21, 2026

The baseline is 08cace4. Both release builds use `board-bench` on
the same ESP32-P4 revision 3.2 at 400 MHz with 128 KiB L2. Each
boot starts fresh games at the default level in Fast mode. Use
`FEMTOCHESS_BENCH_SETS="feagv4 feagv4a feagv4b arbv2 fex68ka"`
and `FEMTOCHESS_BENCH_OPENINGS="b1a3 g2g4"`.

All 60 replies from three independent boots per build matched QEMU.
All 180 [phase measurements](p4-229-margin.csv) matched the emulated
durations to within one microsecond and were identical across boots
in guest microseconds. The columns below show median guest/wall speed
during search, the range for the new build and the change in median
wall time. Negative changes indicate faster replies.

| Set | First move | Base | Compare | Compare range | Wall time change |
|---|---|---:|---:|---:|---:|
| arbv2 | 1.Na3 | 1.064 | 2.314 | 2.306–2.315 | -54.0% |
| arbv2 | 1.g4 | 1.063 | 2.305 | 2.304–2.318 | -53.9% |
| feagv4 | 1.Na3 | 4.608 | 6.722 | 6.698–6.724 | -31.4% |
| feagv4 | 1.g4 | 1.898 | 2.253 | 2.251–2.255 | -15.8% |
| feagv4a | 1.Na3 | 4.529 | 6.750 | 6.738–6.782 | -32.9% |
| feagv4a | 1.g4 | 1.899 | 2.250 | 2.247–2.251 | -15.6% |
| feagv4b | 1.Na3 | 4.524 | 6.756 | 6.746–6.759 | -33.0% |
| feagv4b | 1.g4 | 1.907 | 2.263 | 2.261–2.265 | -15.7% |
| fex68ka | 1.Na3 | 5.759 | 5.782 | 5.766–5.786 | -0.4% |
| fex68ka | 1.g4 | 5.803 | 5.817 | 5.815–5.836 | -0.2% |

The slowest individual search reached 2.247× in the new build.
Boot and input reached at least 1.907× and 1.740× respectively.
These measurements cover two first replies per set. Longer searches
outside the opening book can spend different amounts of time in
these loops. The small differences on the Excel are within 0.5%.

| Application | Bytes | SHA-256 |
|---|---:|---|
| base | 10,931,040 | `4347754ca49207db8a7f5a9fbfa427facdecc94c3ab03c5d95e6608d5933e5f3` |
| compare | 10,932,016 | `b30b8b8fadc7ac6f6814f6c2c447890cbec91b6ed261fed16165217ef11ab55f` |

## What changed

The ARB V2 spends much of the first reply comparing two ranges of RAM
in descending order. The W65C02S path groups matching bytes while the
interrupt lines are stable. Each match costs 15 guest clocks, or 14
when the final branch falls through. A mismatch, a page crossing or
an impending timer event returns control to the interpreter. Tests
compare CPU state and instruction counts against the paged bus at
120 deadlines for each of three memory patterns, plus an IRQ at entry.

The 68000 handles consecutive AND operations in secondary RAM within
the same slice. It still executes the final partial iteration up to
the instruction boundary. The V4 also uses the existing display shift
loop, with each port write timed separately. For `feagv4` after 1.Na3
the number of calls into linked code fell from 416,600 to 95,969.
The Excel 68000 uses a different display map and serves as a control.

## RV32 cross-checks

All [42 QEMU pairs](margin-rv32.csv) matched on reply and emulated
boot, input and search duration. The baseline uses the saved Tasc RV32
benchmark from before the ROM menu cache change. Both runs use the
`arm` feature and the phase counter plugin. The counts measure executed
RV32 instructions, including interpreter overhead.

* Sargon 4.0 used 52.78–52.83% fewer search instructions across all 20
  legal first moves. Each reply lasted about 2.2 emulated seconds.
* The V4 programs used 15.4–62.4% fewer search instructions across 1.Na3,
  1.g4, 1.h3 and 1.c3. The V5 used about 0.5% fewer on 1.Na3 and 1.g4.
* The MM IV TurboKit counts were identical. The Mephisto RISC search
  counts changed by less than 0.001%. Both used 1.Na3 and 1.g4.
