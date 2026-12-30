# Five vintage machines on the CoreP4X, 30 December 2026

The five machines ran faster than real time on all 120 searches in the
baseline. The narrowest margin was on Fidelity V11. On the fifth reply
of its game, 5.Bc4 dxc4, it ran 7.550 s of guest time in 6.912 s on the
slowest run. Six replies cannot establish the speed of a whole game.

## Method

The [diagnostic](https://github.com/jromang/femtochess/commit/5b558d3adf67b2c0ad5b3d0f5a29def02316f916)
ran on a physical ESP32-P4 at 400 MHz, 256 KiB L2 with 64-byte lines,
32 MiB PSRAM, ESP-IDF 6.1.1 and a 128 GB exFAT card. The normal display,
radio and USB drivers started before the benchmark. Each image ran on
three separate boots, using Fast mode, default levels and unchanged guest
clocks. The ordinary game was restored between builds. The diagnostic
runs before the game loop, so these results do not measure touch latency
or the cost of a concurrent tutor.

The five-set image with continuations occupied 14,295,376 bytes, up
208 bytes from a build of 050bbaf4 with the same set filter. The V5 wait
profile occupied 14,381,840 bytes and the separate replay image 14,294,064.
See the [build and decoding steps](../../../../tools/vintage/rv32/corep4x/README.md).

## Fresh replies and continuations

Each boot started a new game for 1.Na3 and another for 1.g4 on each
machine. All 30 replies matched the independent opening references.
A third game per machine kept its state for six consecutive replies.
Only White's moves were supplied. All 90 replies matched the recorded
[host games](../../../../crates/retro/tests/it/golden.tsv).

The first two columns give median guest seconds per wall second and the
range for the search phase alone. The last column gives the slowest
individual search on the six-turn line over all three boots.

| Machine | 1.Na3 | 1.g4 | Minimum on the line |
|---|---:|---:|---:|
| Fidelity V5 | 2.0841 (2.0231–2.0898) | 4.9649 (4.8755–4.9691) | 1.8074 |
| Fidelity V10 | 2.8689 (2.8545–2.8699) | 11.3945 (11.2333–11.4180) | 2.8207 |
| Fidelity V11 | 1.1206 (1.1204–1.1208) | 9.3597 (9.3165–9.3890) | 1.0923 |
| Kasparov SPARC | 1.3457 (1.3448–1.3473) | 2.2755 (2.2745–2.2784) | 1.3249 |
| Brute Force | 1.7386 (1.7383–1.7390) | 2.0859 (2.0853–2.0860) | 1.6395 |

The [phase summary](p4-229-lines-phases.csv) separates boot, input and
search. The [turn summary](p4-229-lines-turns.csv) includes each pair of
moves. The [opening timings](p4-229-lines-vintage.csv),
[consecutive turns](p4-229-lines-line.csv) and
[counters](p4-229-lines-counters.csv) retain individual trials. An empty
turn in the counters denotes a fresh opening. The cycle counter spans
more than 32 bits. Cache counts include other tasks on each core.

The [20 December measurements](p4-229.md) used different builds. The
V5 and V11 medians for 1.Na3 were 0.8885 and 0.7957 then. This comparison
does not isolate the effect of any single patch.

## V5 handoffs

The separate wait profile changed median search wall time by +41.0% on
1.Na3 and +38.3% on 1.g4 relative to the baseline. Its search ratios
were 1.4783 (1.4754–1.4838) and 3.5894 (3.5892–3.6060). Use this build
for attribution only. All six replies agreed with the references.

The table gives median millions of cycles per category from the
[per-role measurements](p4-229-lines-waits.csv). Native work excludes
polling inside the generated handoff. The categories omit the scheduler,
scan shortcuts and work before JIT installation.

| Opening | CPU role | Native work | Native wait | Rust wait | Fallback |
|---|---|---:|---:|---:|---:|
| 1.Na3 | Primary | 572.8 | 480.8 | 160.9 | 216.0 |
| 1.Na3 | Secondary | 507.0 | 688.6 | 421.3 | 109.6 |
| 1.g4 | Primary | 116.6 | 25.0 | 10.5 | 19.9 |
| 1.g4 | Secondary | 10.7 | 0.5 | 255.1 | 3.6 |

The secondary spent more cycles waiting on both openings. On 1.g4
most of that wait occurred in Rust. On 1.Na3 the generated handoff
accounted for more of it. Keep the 64-clock exchange interval when
comparing changes to primary fallback or polling.

## Separate replay and entry counts

The replay build started from a fresh search on each opening. It then
reused the same guest snapshot with translations frozen, once with only
the first tier and once with the warm translations. Replay order was
reversed for 1.g4. All 36 searches agreed on moves and guest search
times within each position. The [replay data](p4-229-lines-replay.csv)
give the phase counters. The table uses medians from the `replay` build.
The last two columns concern the cold search. Neither replay made any
further promotion.

| Machine | Opening | Cold | First tier | Warm | SRAM promotions | Compilation (µs) |
|---|---|---:|---:|---:|---:|---:|
| V11 | 1.Na3 | 1.1207 | 1.1326 | 1.1308 | 2 | 45,400 |
| V11 | 1.g4 | 9.2771 | 10.8057 | 10.7907 | 1 | 23,154 |
| SPARC | 1.Na3 | 1.3601 | 1.3680 | 1.3646 | 1 | 18,951 |
| SPARC | 1.g4 | 2.3649 | 2.4029 | 2.3930 | 1 | 18,913 |

A fourth build (`linked`, 14,381,920 bytes) repeated that experiment
with `bench-waits` and `FEMTOCHESS_BENCH_REPLAY=1`. Its 36 searches
matched the replay build in both move and guest time. The
[entry counters](p4-229-lines-linked.csv) give the following search
medians. The same counts occurred in both replay modes. The last column
compares cold median wall time with the replay build.

| Machine | Opening | Native entries | Early exits | Interpreter steps | Overhead |
|---|---|---:|---:|---:|---:|
| V11 | 1.Na3 | 60,552 | 60,290 | 134,462 | +2.86% |
| V11 | 1.g4 | 8,144 | 8,136 | 15,956 | +9.19% |
| SPARC | 1.Na3 | 217,857 | 32,683 | 54,139 | +4.87% |
| SPARC | 1.g4 | 127,122 | 20,550 | 35,530 | +11.13% |

On V11, 1.Na3 gains less than 1% in search speed from cold to warm.
Measure where the V11 native runs exit before expanding the compilation
budget. The short 1.g4 search is much more sensitive to compilation.

All twelve boots reached `BOARDTEST FINISHED`. No touch or panel error
was logged. After the last run the 14,286,608-byte game image confirmed
boot and obtained a Wi-Fi address.
