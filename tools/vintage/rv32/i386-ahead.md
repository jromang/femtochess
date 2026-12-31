# Preparing x86 pages on the second CoreP4X core

[Measurements](i386-ahead.csv) from 114 physical games with the diagnostic
firmware. Each row summarises three fresh boots. Times are medians in
microseconds. The total is the median of the sums for individual games.
The emulator's step counts and replies agreed across modes for each position.
RexChess and Comet used the [fixed-depth controls](../pcbench/README.md).
HIARCS 7.1 used Instant. The Comet run also traced the appearance and
removal of the search message, so use the uninstrumented runs for timing
comparisons with the PC.

The experiment kept the emulated CPU and publication of native code on
core 1. A worker on core 0 received snapshots of the code window and
entry points through a bounded queue. Core 1 continued interpreting and
discarded any result whose ticket, bank, segment, code bytes or entry
points disagreed with the current machine. This avoided sharing guest
memory between the threads.

* `baseline` compiles on core 1 after the usual 4,096 hits.
* `speculate` sends a request after 2,048 hits without prior knowledge.
* `guided` uses entry points from the same two positions. This measures
  an optimistic case. It compiles after 1,024 hits.
* `offline` uses 59 pages seen in at least four of six other RexChess
  games beginning with d4, c4, Nf3, Nc3, a3 and g4. Only offsets were
  prepared offline. The board compiled the player's own files.
* `dual` moves compilation to the worker. The suffix `128` shortens
  the observation window from 1,024 hits to 128.
* `offline_batch` sends the profiled pages to the worker as soon as the
  level menu opens, overlapping translation with pre-game work.

## RexChess at four plies

| Strategy | Search after e4 | Search after Na3 | Total after e4 | Total after Na3 |
| --- | ---: | ---: | ---: | ---: |
| Baseline | 1,409 ms | 1,413 ms | 3,321 ms | 3,324 ms |
| Speculative worker | 1,440 ms | 1,432 ms | 3,338 ms | 3,326 ms |
| Offline, 128 hits | 1,045 ms | 1,053 ms | 2,998 ms | 3,006 ms |
| Offline, 128 hits, worker | 1,074 ms | 1,090 ms | 3,038 ms | 3,049 ms |
| Offline batch, worker | 1,015 ms | 1,018 ms | 2,976 ms | 2,975 ms |

Speculation increased search latency on all six positions. Preparing a
batch before the search saved another 22 and 31 ms overall compared with
the single-core offline profile. This small gain was measured without
the display, network or tutor competing for the other core. Keep the
worker experimental and test offline entry points independently in the
regular JIT. No native instructions are stored in the profiles.
