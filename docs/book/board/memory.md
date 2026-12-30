# Memory and threads

## Threads

| Thread | Core | Priority | Stack |
|---|---|---|---|
| `main` | | | ESP-IDF's main task (`CONFIG_ESP_MAIN_TASK_STACK_SIZE`, 16 KB): starts `app` and waits |
| `app`: the screen, the session, the card, the small engines built (a vintage machine's ROM unpacked) | 0 | 5 | 80 KB, internal RAM |
| `engine`: Maia read from the card and playing (5 KB of stack measured for each, on the PC with the firmware's optimisation), the tutor's own Maia beside Gaia, a vintage machine, the provisional engine | 1 | 1 | 64 KB, PSRAM with 256 KiB L2 |
| `v5-sub`: secondary 68000 for the Fidelity V5 | 0 | 1 | 16 KB, PSRAM with 256 KiB L2 |
| `gaia`: Gaia built and searching, the opponent's or the analysing one's, and the endgame tables' probes before its searches | 1 | 1 | 1 MB, PSRAM (`femtochess_gaia::STACK`; below) |
| `gaia-helper`: the threads started from `gaia`, with its core, priority and memory: each search's helper (it stops the search, and reads an analysis's lines), gaiachess's reporter (idle) | 1 | 1 | theirs, in PSRAM: 32 KB (`femtochess_gaia::HELPER_STACK`, 2 KB measured), 64 KB (gaiachess's) |
| `voice`: the voice's clips read from the card and decoded, clip by clip, for the loudspeaker (`femtochess_audio::player`); started with the first voice | 1 | 6: above the engines, Gaia's search and the services' threads | 96 KB, PSRAM (`opus-pure` keeps its buffers on the stack: 62 KB deep) |
| `board-reader`: the e-board's link opened, probed, read with the board's protocol, and opened again (`src/usb.rs`); a Bluetooth board looked for and connected (`src/ble.rs`) | 0 | 6 | 16 KB, internal RAM |
| `touch`: the touch panel read every 20 ms when its interrupt says it has a report, and while a finger is down; its touches queued for `app` (`src/touch.rs`, `femtochess_ui::touch`) | 0 | 6 | 6 KB, internal RAM (1.6 KB used under esp-emu) |
| `sound`: the samples taken from the application's mixer and written to the codec, the amplifier switched (`src/audio.rs`); started when the application opens the loudspeaker | 0 | 7 | 8 KB, internal RAM |
| `usb_host` (ours, in C), `USB-CDC` and the HID driver's (Espressif's drivers): the USB host library's events, the class drivers' transfers and callbacks | 0 | 10, 11, 11 | 4 KB each |
| `radio`: the C6 module, Wi-Fi and Bluetooth LE brought up (`src/net.rs`, `src/ble.rs`); ends once done | 0 | 5 | 12 KB, internal RAM |
| `improv`: Improv Serial on the USB console (`src/improv.rs`) | 0 | 4 | 8 KB, internal RAM |
| `web`: FemtoChess Web HTTP and WebSocket worker, started from Settings. Reads and writes SD files. The application handles changes to settings and firmware. | 0 | 5 | 48 KiB, PSRAM |
| the network's services: `lichess`, a `lichess-stream` for each, `lichess-analys`, `wifi` (and the set-up page's clients), `computers`, `pairing` | any | 5 | 16 KB, PSRAM (a TLS handshake takes some 6 KB of stack, under the application's own frames) |
| `secrets`: the services' secrets read and written in the NVS for them (`femtochess_board_logic::secrets`) | 0 | 6: above those that wait for its answer | 6 KB, internal RAM |
| ESP-Hosted's (`sdio_rx_buf`, `sdio_read`, `sdio_process_rx`, `sdio_write`, its RPC tasks), started before `main` by its constructor; lwIP's `tiT`, ESP-IDF's `sys_evt`, mDNS's | any | ESP-Hosted's 23, lwIP's 18 | ESP-Hosted's 5 KB each (3 KB for `sdio_rx_buf`, `CONFIG_ESP_HOSTED_DFLT_TASK_STACK`), lwIP's 3 KB, the event loop's 6 KB (it runs our handlers of the Wi-Fi's events), mDNS's 4 KB |
| `nimble_host`: NimBLE's host (its events, the GATT service's accesses, our shim's callbacks), started at step 19 | 0 | 21 | 6 KB, internal RAM (`CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`; ESP-IDF's default is 4 KB) |

The Rust threads above are the classes of `crates/board-logic/src/threads.rs`, which has these
numbers and their reasons; `src/tasks.rs` starts each through ESP-IDF's pthread settings
(`ThreadSpawnConfiguration`) and logs their stacks' high-water marks, then every task's
(`uxTaskGetSystemState`, `CONFIG_FREERTOS_USE_TRACE_FACILITY`); the USB tasks are created by
`components/femtochess_usb/shim.c` and Espressif's drivers. The sizes are guesses until the board
reports its high-water marks, but Gaia's and Maia's, measured on the PC with the firmware's
optimisation (below). `gaia` sets the settings the threads it starts inherit (ESP-IDF's
`ThreadSpawnConfiguration`, `inherit`): Gaia's helpers are then named `gaia-helper` among the
tasks, on the second core at priority 1, their stacks in PSRAM (without it, gaiachess's reporter
would take 64 KB of internal RAM, and ESP-IDF's defaults: no core, priority 5).

**A thread whose stack is in PSRAM never uses the flash's driver**, to read or to write: ESP-IDF
turns the caches off meanwhile, and ends the firmware on such a stack. What reaches the flash
(`src/ffi/flash.rs`: the NVS, the application's partition, the flasher) asks for a value that only a
thread with its stack in internal RAM gets; on another, the call fails and the log names the thread.
The services keep a few secrets there (Wi-Fi's passwords, the Lichess token): they ask the thread
`secrets`, so that their own stacks need not be in internal RAM (#341).

**What holds the internal RAM** (#341). The chip has 768 KB: 256 are the L2 cache, some 130 the code
and the data that must be there, 32 the JITs' fast blocks. The heap gets the rest, some 350 KB, and
34 KB more of the low-power memory, which the DMA does not reach. What is left of it for the DMA, on
a CoreP4X on 27 December 2026, in KB:

| Step | Left | Taken since the line above |
|---|---|---|
| Boot | 270 | |
| Bring-up | 148 | the drivers of the screen, the touch panel, the card, the sound and the module's link; the stack of `app` (80) |
| Network | 88 | Wi-Fi, lwIP, mDNS |
| Bluetooth | 68 | NimBLE; Ethernet's DMA buffers (15) are taken beside it |
| Application started | 47 | the stacks of `board-reader` (16) and `secrets` (6) |
| Working, Wi-Fi and FemtoChess Web on | 44 to 46 | |
| The lowest since the boot | 39 | |

The services' stacks were in internal RAM until 0.3.0: 9 KB were left, 4 at the lowest. The log warns
under 16 KB.

**The task watchdog does not watch the second core's idle task**
(`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=n`): that core is the engines', and one at work at
priority 1 (Gaia's search, an analysis without end, a vintage machine emulated, Maia's inference)
keeps its idle task waiting, as it should. Watched, the idle task would only say that an engine
works, every 5 s, with both cores' backtraces on the console that carries Improv's packets; having
the engines yield a tick (10 ms at `CONFIG_FREERTOS_HZ` 100) now and then would need a hook in
every engine's loop, gaiachess's search among them, and would cost them that time. An engine still
stops within 50 ms: it watches its stop flag (Gaia's helper, at the same priority, runs within a
tick; the search checks Gaia's flag every 512 nodes). The first core's is not watched either: the
application's thread is, and restarts the board when it hangs ([After a crash](crashes.md)). The idle task also frees the memory of the tasks
that ended by themselves: the engines' threads are joined instead (`EngineWorker::close`), which
frees theirs at once.

## The engines: memory, stacks and load times

The standard firmware includes the [vintage translators](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/sram.md).
They share 32 KiB of internal SRAM for 68k traces and frequently executed
[JIT blocks](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/tier2.md), plus 2 MiB of PSRAM for linked 68k, H8, H8S, AVR8, SPARClite and ARM code.
ESP-IDF memory protection remains enabled. See the [physical board results](https://github.com/jromang/femtochess/blob/main/tools/vintage/rv32/corep4x/README.md)
for timings.

**Current release budget.** The [restored resources](#compressed-resources)
occupy 6.03 MiB of reserved PSRAM for the rasters and tables, plus 615 KiB
on the heap for the six Fluent sources. Gaia uses a 1 MiB transposition table in the packed firmware. The JIT
reserves another 2 MiB. The desktop simulator keeps 8 MiB. In the JIT tutor test, an 8 MiB table required
8.25 MiB contiguous while the largest available block was 6.75 MiB.
The smaller tables leave space for both engines and the same allocation
size is reused across games.

With the tutor active, the application can exchange the roles of the two
local workers. It cancels the outstanding requests and clears the strong
engine's search state on its thread. The analysis worker keeps an empty
opening book slot. When it plays, that slot follows the player's book
selection. A change of remote computer or a fixed book override requires
a fresh selection.

On the CoreP4X, rebuilding the pool after two opponent changes left
3,181,804 bytes free, with a largest block of 950,272 bytes. The 1 MiB table
alone needs a 1,081,344-byte block including alignment. The embedded pool
allocates it **after** the histories. Before construction, the board checks
that a single free block covers the estimated pool, including the network
on first load. It also checks total free PSRAM with a 512 KiB margin.
For a 1 MiB table the minimum block is 8,992 KiB on first load and
5,664 KiB with a resident network. The check cannot reserve memory against
concurrent allocations.

In esp-emu with Wi-Fi, Maia 1500 and Gaia analysing the same Ruy Lopez position
for the tutor, the minimum free PSRAM through the first memory report after
depth 10 was 4,302 KiB with 1 MiB and 3,247 KiB with 2 MiB. The smaller table
can cost more work at greater depths. The figures below are the total nodes
searched for 27 positions, in millions (the same count on the PC and the board).

| Table | Depth 12 | Depth 15 | Depth 18 |
|---|---|---|---|
| 1 MiB | 2.0 | 7.9 | 22.3 |
| 2 MiB | 2.1 | 6.9 | 19.1 |
| 4 MiB | 3.1 | 8.4 | 20.2 |
| 8 MiB | 2.7 | 8.0 | 24.4 |

A position at depth 18 is some 35 s on the board.

The two DEFLATE tutor runs in esp-emu with radio off on 2026-12-19
loaded Gaia beside Maia, then Maia beside Gaia and saved both games.
Each configuration had at least 1,771 KiB of PSRAM free throughout.
The largest free block fell to 440 KiB after the change of opponent,
despite over 2.5 MiB free in total. Check fragmentation
again before increasing either table or adding large allocations.

**Maia in int8 and Gaia together** (#155, #90; decided on 2026-12-17). Maia runs in int8 on the
PIE ([Maia's int8 kernels](kernels.md#maias-int8-kernels-155)), which leaves room for Gaia beside it: `capabilities()` says
`maia_and_gaia: true`, and the application keeps both in memory (`crates/app`, `EngineRoster`). The
analysing Gaia (the tutor's judge, a hint, the analysis modes, Home's Analyse) is built beside Maia
the opponent and stays; a Maia of the tutor's own is built beside a Gaia opponent or a vintage
machine, for the players' share. Nothing is put away or read again any more. One Gaia at a time
all the same (its network and its stop flag are the process's): Gaia the opponent replaces the
analysing one; and one Maia.

Measured on the PC (the heap's allocations counted, and the pages resident without transparent
huge pages, as the board's plain heap allocations are):

- **Maia-3 5M in int8**: 5.1 MiB of weights and 0.84 MiB of workspace; its reading peaks 5.9 MB
  above it (one tensor's bytes besides; 6.2 MB when its f32 file is quantized while it is read,
  without the int8 file on the card). In f32 it took 20.6 MiB (`crates/maia3/README.md`).
- **Gaia**, in the earlier tests with an 8 MiB table (2026-12-16): 12.5 MiB for its search (the table 8 MiB,
  its histories and its thread's data 4.5 MiB) and 3.1 MiB of network; with its thread's stack
  (768 KB then, 1 MB now: below), about 16.4 MiB. Its first construction reads the network in 4 KB parts straight
  into its weights. The network then stays: gaiachess keeps it for the process (a search on another
  thread could still be reading it), so Gaia's later constructions read nothing from the card.
  Under `embedded`, gaiachess's pool allocates its table once, after its thread's data
  (gaiachess #501, from `cd09e886`): one PSRAM block of 8 MiB. Before, it allocated the table,
  then its thread's data, then the table again (the old one freed first), so that it needed a
  second block of 8 MiB, which beside Maia there was not (under esp-emu: 15.8 MB free, but its
  largest block, the first table's hole, of 8 MiB, too small for an aligned block of 8 MiB);
  `Gaia::new` built the pool at 1 MB and then sized it, until #501. Gaia built again met the same
  kind of hole: Gaia the opponent after the analysing Gaia found 21.8 MB free, its largest block
  the old table's hole, and the firmware aborted (in both runs of the tutor's scenario on
  `cd09e886` that got there). ESP-IDF's heap (TLSF, good fit) looks for a block of a size in the
  classes from that size's up, rounded up to the next class's start, and for an aligned block,
  from its size and its alignment besides: an aligned block of 8 MiB (gaiachess's tables are
  aligned on 4 KB) needs a free block of 8.25 MiB (8 MiB's class is 256 KiB wide), and the hole
  it leaves, of its own size, does not take it again. (The heap's "largest block" is rounded down
  to its class's start: 8,388,608 is any block from 8 MiB to 8.25 MiB.) Rust's allocator
  (`src/ffi/heap.rs`) now makes a block of 1 MiB or more aligned beyond 4 bytes from a plain block of
  a class's start, with room for the alignment: freed, it leaves a hole that the same block fits
  again, wherever the hole begins. It costs some 3 % of those blocks: about 0.35 MiB for Gaia's
  tables.

**Before compression, under esp-emu** (#190, `tools/esp-emu/run.py`, [In Espressif's emulator](emulator.md)), whose heap is the board's (the same
firmware, the same allocations; only its time is not the board's), with the radio's Wi-Fi, TLS and
Bluetooth LE up, the PSRAM free (`tasks::report` every 20 s under esp-emu):

| When | PSRAM free | Its largest block |
|---|---|---|
| At the boot | 32,711 KB | 32,256 KB |
| Maia read, the application started | 24,304 KB | 23,552 KB |
| Gaia built beside Maia (the tutor's judge), a hint | 6,177 to 6,584 KB | 5,632 to 6,272 KB |
| Gaia the opponent, the tutor's Maia beside it | 6,437 to 6,630 KB | 3,968 to 4,096 KB |
| **The lowest since the boot** | **5,817 KB** | **3,968 KB** |

(the runs of 2026-12-17 with `--pie-check`, gaiachess `cd09e886`, large aligned blocks made with
room, `src/ffi/heap.rs`: some 0.4 MB less free than before, 6,211 KB at the lowest, but blocks of
about 4 MB instead of 3.7; five runs gave the same within 200 KB). The internal RAM's lowest
since the boot is 139 KB, its largest block 104 KB (141 to 148 KB and 110 to 114 KB before the
touch panel's thread and its 6 KB of stack), but 62 KB in one run (Maia's thread's 64 KB stack
freed for Gaia, the tutor's Maia's taken elsewhere).
**Earlier margin with uncompressed assets**: some 5.8 MB of PSRAM stay free with both engines, in blocks of 4 MB at most once
the engines have been built and freed a few times: enough for what the application allocates while
it runs (the network's requests, Lichess's streams, a vintage machine's ROM beside Gaia, some
100 KB to 1 MB), not for a third big engine. **The risk** is the PSRAM's fragmentation, not its
total: an engine built again after others (Gaia after a change of opponent) needs its table's 8 MB
in one block. The allocator makes its blocks of 1 MiB or more so that their holes take them
again, and the run's changes of opponent (Maia to Gaia, Gaia beside Maia to Gaia the opponent)
built it; should a longer game of changes fail on the board,
the log says so (`heap: N bytes not allocated in PSRAM …: F free, the largest block B`, then the
abort), and the table's size (`femtochess_gaia::HASH_MB`, 8) is what would give: 6 MB would leave
2 MB more and a smaller block to find. In internal RAM, an engine's thread whose 64 KB stack finds
no block (`pthread: Failed to create task!`, its engine then not built, the provisional one in its
place for an opponent) would come first: the `engine` thread uses 8 KB of it (`stack of engine`),
and a stack of 32 KB, or in PSRAM as Gaia's, would give that room back.

**Load times.** On the PC, from the page cache (without the disk): Maia's int8 file read in 5 to
7.5 ms; Gaia built in 4 to 6 ms with its network read, 1 to 2.5 ms without. On the board the card
is read in SPI mode by ESP-IDF's SDSPI driver, which reads a 512-byte block at a time (its command,
its data token polled, its CRC). Until the board tells, **these are estimates**, at 1 to 2 MB/s
from the card, as at 20 MHz (it is now read at 40 MHz when it can, [The SD card](drivers.md#the-sd-card)):

| | Estimated on the board | Under esp-emu (not the board's time) |
|---|---|---|
| Maia in int8 (its 5.4 MB file read) | 3 to 5 s | 5.9 to 6.0 s |
| Maia from its f32 file, without the int8 one (20.9 MB read, quantized while read) | 11 to 21 s | 19.0 s |
| Gaia, the first time (its network's 3.25 MB read and checked; 12.5 MiB zeroed in PSRAM) | 2 to 4 s | 3.0 to 3.1 s |
| Gaia, the next times (no card: 12.5 MiB zeroed in PSRAM) | 0.1 to 0.2 s | 0.05 to 0.07 s |
| The tutor's Maia, beside Gaia (on the second core, beside Gaia's analysis) | 3 to 5 s | 10.7 to 12.4 s |

The log has the real ones: `the application started in …, its engine built in …` (the first
engine), `engine: …, in …` (a new opponent chosen: how long the interface waited for the old one's end),
`engine: … built in …` (the new one, on its thread), `analysis: Gaia built in
…, beside …`, `tutor: its Maia built in …, beside …`.

**On a board where Maia and Gaia would not fit** (`maia_and_gaia` false: the CoreP4X while its
Maia was in f32, some other board), **one big engine at a time**: an engine goes, its thread
joined and its memory given back, before the next is built: a new opponent replaces the old one;
the analysing Gaia takes Maia's place during a game against Maia, and Maia comes back, Gaia gone
first, once Gaia is done with (the hint given, the engine no longer watching) or when it must play;
the tutor gives no verdict against Maia but a computer's, and the players' share against the
others from the opening tree alone. The application's tests keep both ways.

**Stacks** (the threads above), measured on the PC with the firmware's optimisation by a probe
that fills a thread's stack and finds the deepest word written; the RV32 stack frames of the
firmware's code are those of the PC's within a few per cent (`riscv32-esp-elf-objdump`, gaiachess at
`opt-level = 2`: Gaia's search 4,928 bytes a ply on the board, 5,064 on the PC; its per-thread data
211 KB against 207 KB). At 3, gaiachess's level since 2026-12-17, the board's search still takes
4,928 bytes a ply and the per-thread data's frame is 114 KB: Gaia's construction takes less stack
than at 2.

| Work | Thread | Measured | Its stack |
|---|---|---|---|
| Gaia's construction (its per-thread data built on the stack) | `gaia` | 375 KB | 1 MB |
| A Gaia search: about 220 KB, then 4.9 KB a ply; depths 18 to 22 | `gaia` | 230 to 320 KB | |
| A Gaia analysis, 3 lines, to depth 18 | `gaia` | 180 to 200 KB | |
| The deepest search Gaia allows (128 plies), computed from the firmware: 279 KB, then 4,928 bytes a ply | `gaia` | 910 KB | |
| The endgame tables' probe (a 5-piece ending's best move and lines) | `gaia` | 130 KB | |
| Each search's helper (its stop; an analysis's lines read and reported) | `gaia-helper` | 2.2 KB (15 KB in a debug build) | 32 KB |
| Maia's weights read; one move | `engine` | 4.3 KB; 5.1 KB | 64 KB |

**Rust's heap in PSRAM first** (`src/ffi/heap.rs`, the firmware's global allocator). ESP-IDF's
`malloc` puts every allocation of 1 KB or less in internal RAM first
(`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL=1024`), and Rust makes many of them: the screen's tree of
Slint items (444 KB of heap besides its frame, 294 KB of it in blocks of 1 KB or less), the
application's state, Maia's biases, norms and scales while it is read (on the PC, up to 201 KB at
once for the f32 file, 42 KB kept with the network; 308 KB for the int8 file, 93 KB kept). Under
esp-emu (#190) they took the internal RAM: 60 KB were left after the screen's start, the largest
block 30 KB, and the engine's thread found no room for its 64 KB stack (`pthread: Failed to create
task!`, then `the application stopped: Not enough space`); reading Maia's int8 file took its last
blocks, and the SD card's SPI driver, which needs internal RAM for its DMA, faulted (ESP-IDF v6.1's
`spi_master` copies from a null pointer, `uninstall_priv_desc`, when
`spicommon_dma_setup_priv_buffer` cannot allocate). The board, with the same heap, would have done
the same. ESP-IDF v6.1.1, which the firmware builds with since #193, has the fix (espressif/esp-idf
7f591008b3, 6c857b01c7 on its release branch): there the same shortage is a read error, no longer
a fault, but still a shortage. So Rust's allocations go to the PSRAM first, whatever their size,
and to internal RAM only when the PSRAM has none; C keeps ESP-IDF's rule. Nothing of Rust's needs
internal RAM: no Rust data is touched by an interrupt that runs with the caches off, the buffers
Rust hands to the drivers are copied into their DMA buffers or bounced by them, and the threads'
stacks are not the allocator's (`src/tasks.rs` puts them). Under esp-emu, the internal RAM free
after the screen's start went from 60 to 305 KB, and after Maia's f32 file was read it is 252 KB
(233 KB at its lowest). A failed allocation of 64 KB or more in PSRAM is told on the console, with
the PSRAM's free bytes and largest block then (`heap::log_failures`, ESP-IDF's failed-allocation
hook): `heap: 8388608 bytes not allocated in PSRAM (heap_caps_aligned_alloc): … free, the largest
block …`, before Rust's abort.

## Compressed resources

Release builds store a seekable Zstandard archive in flash. The host
compresses at level 22 with explicit window limits. Debug builds
skip packing. Both retain all six fonts and the full character set.

[pack.py](https://github.com/jromang/femtochess/blob/main/boards/corep4x/pack.py) runs through ldproxy using the project's ESP-IDF GCC.
A first link collects only the SDF byte arrays and five integer tables
(Gaia's rook and bishop attacks, Shakmaty's sliding attacks and both 68k
opcode decoders). Each raster stores the difference from the preceding
row modulo 256. The script checks the Slint RV32 glyph layout and table
sizes. A second link gives the arrays the same addresses in a PSRAM
`NOLOAD` section and stores the compressed stream in flash. All pointers
and instructions still use ordinary linker relocations.

At boot [assets.rs](https://github.com/jromang/femtochess/blob/main/boards/corep4x/src/assets.rs)
runs on the second core while the drivers start. It checks the seek table
against the linker bounds, reads the header and restores the filtered
data directly into the PSRAM reservation with a 512 KiB window.
It reverses the filter and checks the CRC32 over all restored glyphs,
alignment bytes and tables before any consumer runs. The tables stay in
non-executable memory after the JIT arena. IDF excludes both
from the heap. The build-local PMP configuration counts the heap from
the end of this reservation. The linker fails if a new dependency changes
a checked layout. Review the script when changing Slint, Rust or ESP-IDF.

The other frames have a 128 KiB window limit. Each frame has a checksum.
The third frame is a formatted dictionary whose content is the English
Fluent file. The header lists the language codes in frame order.
The task restores each translation using that dictionary, checks UTF-8
and publishes all six sources at once. This spends the size of the
unused languages in PSRAM to keep decompression and its scratch space
out of gameplay, language changes and concurrent Web requests.
The first request for a language moves its string into Fluent. The bundle
and source accessor share that resource, including for English fallback.

Run `python3 -B -m unittest test_pack` in `boards/corep4x` for the codec fixtures. From
the repository root, `python3 tools/esp-emu/run.py --scenario tutor --no-radio`
exercises Maia and Gaia together. After the checks pass, the
application logs the compressed and restored sizes, elapsed time and heap
watermarks.
