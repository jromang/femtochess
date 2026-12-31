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

## Preparing Comet before the first move

[A further 90 physical games](i386-preparation.csv) used the restarted
Comet game at depth two with the book and hash table off. Each row gives
medians from three trials. Compare modes **within a batch**. Each batch
used a separate diagnostic build. All trials replied Nf6 and took
3,841,583 guest steps after e4 or 2,400,330 after Na3 between the two
search markers. The marker instrumentation itself costs time.

At load time the engine sent the worker snapshots for all 151 profiled
pages. The worker compiled from the mounted game. The queue held no
references into mutable guest RAM. The engine continued executing, checking
the result against the request, CS, IP, linear address, exact RAM bound,
stop checks, source bytes and observed entry offsets at first use. On a
miss it compiled locally. A page prepared for the wrong RAM size cannot
be used because generated bounds checks depend on the size.

* **C** used the initial 2,248,704 bytes. No drafts survived 128 hits.
* **D** predicted the final allocation of 6,266,880 bytes. This also
  missed every page at 128 hits. DOS expands RAM in stages during boot.
* **E** predicted one of five RAM sizes per page from a host boot trace.
  At 128 hits the engine accepted 146 pages. Boot after e4 still took
  7,707 ms against 7,576 ms locally. Compiling at the first hit reduced
  reuse to 125 pages and made both local and parallel builds slower.
* **F** kept 128 hits and the same predictions. The last variant also
  let core 0 allocate, link and synchronise each mapping in PSRAM. The
  worker handed over ownership of the mapping. Only core 1 could activate
  it after validation. The other parallel variants handed over unlinked
  instructions.

| Batch F | Boot e4 | Boot Na3 | Matched e4 | Matched Na3 |
| --- | ---: | ---: | ---: | ---: |
| Local, per-page logging | 7,562 ms | 7,534 ms | 394 ms | 237 ms |
| Local, quiet | 7,170 ms | 7,168 ms | 392 ms | 238 ms |
| Worker translates, quiet | 7,133 ms | 7,197 ms | 393 ms | 238 ms |
| Worker publishes, quiet | 7,125 ms | 6,915 ms | 382 ms | 235 ms |

The two boots perform the same work before input. Worker publication
varied from 85 to 123 reused pages, with boot times from 6,804 to
7,138 ms across the six trials. The repeatable saving came from removing
per-page logging. Parallel publication remains experimental. It competes
for PSRAM and the second core, and the measurements excluded the normal
UI and tutor. In the matched interval over 98.9% of steps ran natively
and local compilation took under 5 ms. Even eliminating that entire cost
would leave both moves short of the [486 reference](../pcbench/README.md).

CSV times are in microseconds. The worker and engine compilation times
at boot can overlap. They include publication on whichever core performed
it. Input and search cover the driver phases. The matched time, its
compilation time, native steps, native calls and guest steps cover just
the interval between the search markers. Total is the median of individual
end-to-end times.
