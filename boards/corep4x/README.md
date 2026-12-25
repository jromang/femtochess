# FemtoChess for the M5Stack CoreP4X

The firmware for the M5Stack CoreP4X (ESP32-P4NRW32X, chip revision v3, 16 MB flash, 32 MB
PSRAM) with the Stamp-AddOn C6 (Wi-Fi and Bluetooth LE through ESP-Hosted). Rust with ESP-IDF
(`std`), built for `riscv32imafc-esp-espidf` with the bit-manipulation extensions Zba, Zbb and
Zbs.

This crate is its own Cargo workspace: it is built for the board, while the repository's main
workspace is built for the PC. The logic crates of `crates/` are shared by path.

## eFuses: never written

**FemtoChess never writes an eFuse.** eFuses are one-time bits in the chip: a write cannot be
undone. So FemtoChess uses no Secure Boot, no flash encryption, no NVS encryption and no HMAC
key, and none of its code or components programs an eFuse. It only reads some for its log (for
example `USB_PHY_SEL`, step 16).

`build.rs` enforces this. The build fails if a source file under `src/` or `components/` calls
one of ESP-IDF's eFuse-writing functions, or if `sdkconfig.defaults` turns on Secure Boot, flash
encryption or NVS encryption.

**`USB_PHY_SEL` is M5Stack's own setting, and FemtoChess expects it set.** M5Stack's
documentation says the CoreP4X ships with `USB_PHY_SEL = 1`
([CoreP4X](https://docs.m5stack.com/en/core/CoreP4X)), once and for all. With it set:

| GPIO | USB-C socket | Use |
|---|---|---|
| 26/27 | debug | USB-Serial-JTAG: the console, and flashing over USB |
| 24/25 | host | the full-speed host |

The factory firmware checks the bit at start. If a board still has 0, it shows a dialog "USB PHY
eFuse configuration" and programs the bit after a 3 s countdown or on "Yes"; with the bit already
1 it shows nothing. **Accepting it, or letting the countdown end, is fine:** it puts the board in
the configuration M5Stack documents. A board left at 0 would have its console and USB flashing on
the host socket's pins instead of the debug socket.

FemtoChess itself still never writes it. It logs the bit at step 16, and its documentation
assumes 1.

## Building

Needs the pinned nightly (`rust-toolchain.toml`, installed by rustup when first used, with
`rust-src`), Python 3, CMake, Ninja, Git, and:

```sh
cargo install --locked ldproxy espflash
```

Then, from this folder:

```sh
cargo build --release
```

The standard CoreP4X firmware includes the JIT for 68k, H8, H8S, AVR8,
SPARClite and [ARM2/ARM60](../../tools/vintage/rv32/arm.md). Releases and esp-emu use the same [protected memory layout](../../tools/vintage/rv32/sram.md).
If you previously set `ESP_IDF_SDKCONFIG_DEFAULTS` to include
`sdkconfig.jit-sram`, unset it before building.

Cargo appends `sdkconfig.l2-256` to `sdkconfig.defaults` for the
[Fidelity V11 and Tasc R40 speedup](../../tools/vintage/rv32/corep4x/v11-r40.md).
The 256 KiB L2 cache takes an additional 128 KiB of internal RAM.
The 64 KiB engine stack and the 16 KiB V5 worker stack run in PSRAM
to leave room for Ethernet DMA. To use the previous 128 KiB cache
and internal stacks, build with
`ESP_IDF_SDKCONFIG_DEFAULTS=sdkconfig.defaults cargo build --release --locked`.
Start with a fresh ESP-IDF build folder when switching either way.

The first build clones ESP-IDF and installs its tools into `.embuild/`: allow 20 to 30 minutes
and a few gigabytes. The version is `ESP_IDF_VERSION` in `.cargo/config.toml`: **v6.1.1** (#193),
the bug-fix release of v6.1, which is the version of M5Stack's factory firmware. A change of
`sdkconfig.defaults` or of the version is only seen once ESP-IDF's build folder is removed:
`rm -rf target/riscv32imafc-esp-espidf/release/build/esp-idf-sys/`. The component manager's lock,
`components_esp32p4.lock`, records the version and the registry's components.

Since v6.1.1, ESP-IDF builds its C for the ESP32-P4 from revision v3 (`CONFIG_ESP32P4_REV_MIN_300`)
with the bit-manipulation extensions, Zba, Zbb and Zbs (`-march=rv32imafcb_…`, where v6.1 had
`rv32imafc_…`: ESP-IDF's commit 9b554b76ae, "enable zb* extensions for esp32p4 greater v3"); our
components with it. The Rust is built with them too (#195): `-C target-feature=+zba,+zbb,+zbs` in
the rustflags of `.cargo/config.toml`, which `build-std` applies to std, core and compiler_builtins
as to every other crate (below, "Zba, Zbb and Zbs in the Rust": what it makes of them, and the
gain). A change of the rustflags rebuilds every crate.

## Compressed resources

Release builds use DEFLATE by default. To compare Zstandard, install the
`zstd` command and add `--features assets-zstd`. Both variants retain all six
fonts and the full character set. Debug builds skip packing.

[pack.py](pack.py) runs through ldproxy using the project's ESP-IDF GCC.
A first link collects only the SDF byte arrays and five integer tables
(Gaia's rook and bishop attacks, Shakmaty's sliding attacks and both 68k
opcode decoders). Each raster stores the difference from the preceding
row modulo 256. The script checks the Slint RV32 glyph layout and table
sizes. A second link gives the arrays the same addresses in a PSRAM
`NOLOAD` section and stores the compressed stream in flash. All pointers
and instructions still use ordinary linker relocations.

On boot [assets.rs](src/assets.rs) inflates directly into the reserved
6,325,504 bytes of PSRAM, reverses the filter and checks a CRC32 over
the 6,325,480 data bytes before any consumer runs. The tables stay in
non-executable memory after the JIT arena. IDF excludes both
from the heap. The build-local PMP configuration counts the heap from
the end of this reservation. The linker fails if a new dependency changes
a checked layout. Review the script when changing Slint, Rust or ESP-IDF.

Run `python3 -B -m unittest test_pack` here for the codec fixtures. From
the repository root, `python3 tools/esp-emu/run.py --scenario tutor --no-radio`
exercises Maia and Gaia together. Add `--assets-zstd` to change codec. After the CRC passes, the
application logs the compressed and restored sizes, elapsed time and heap
watermarks.

## Flashing

With the board's USB-C debug port connected:

```sh
espflash flash --monitor --partition-table partitions.csv --partition-table-offset 0x9000 \
    target/riscv32imafc-esp-espidf/release/femtochess
```

or `cargo run --release`. For everyone else, `tools/installer/` flashes it from a web page.

### ESP32-P4 cache arbitration during startup

On the CoreP4X (P4 rev 3.2, ESP-IDF 6.1.1), four USB reset logs from different
builds showed a core 0 `Store access fault` at `MEPC 0x4fc1a572`, followed by
an automatic restart. In the display test build the return address resolves to
`prvInitialiseNewTask` while FreeRTOS fills the main task's stack, before
`app_main` and LCD setup. Save the first boot log and the matching ELF when
investigating this. A successful second boot alone hides the original failure.
[ESP-IDF issue 19369](https://github.com/espressif/esp-idf/issues/19369)
reports the same signature. On the dual-core P4, repeated reads by one CPU
can block the other CPU's cache miss indefinitely. We have no bus trace
from the original failures to prove that each one had this cause.

[`femtochess_cache`](components/femtochess_cache/) adapts Espressif's
[December 7 draft, revision 4](https://github.com/espressif/esp-idf/issues/19369#issuecomment-7470582230)
to IDF 6.1.1 and the P4 v3. It changes five sources in the application
build directory. The SDK checkout and bootloader stay intact. The build
checks the upstream file hashes. Review the workaround when upgrading IDF
and remove it once the SDK provides the fix. Use a fresh Cargo target
directory when changing SDK settings or the component.

* The L1 data cache uses strategy 0 while the two cores start. L1 instruction
  and L2 stay on strategy 2. At entry to the Rust application, after FreeRTOS
  starts, the main task checks both DRAM0 monitors and switches L1 data to
  strategy 2 only if their settings match. To keep strategy 0, build with
  `CONFIG_CACHE_ARBITER_LIVELOCK_FIX=n` in the SDK defaults.
* The P4's ASSIST_DEBUG hardware interrupts a stall after 20,000 CPU cycles
  (50 µs at 400 MHz) without a completed access. The DBUS timeout stays
  enabled at 65,536 cycles. The IRAM handler clears stall events on either
  core and still forwards stack guard faults to the panic handler. When
  interrupts are masked, recovery cannot run. Two NOPs in each IPC polling
  loop reduce contention in this case.
* Light sleep temporarily uses strategy 0. Wake-up restores the monitors
  before restoring the saved strategy.

After building the monitored image, run `python3 tests/cache/run.py target`
with `qemu-system-riscv32` installed. It exercises the assembly handler with
256 combinations of simulated status bits and checks register preservation,
stall acknowledgement and stack guard forwarding. QEMU does not model the
hardware contention. See also the [engine measurements](../../tools/vintage/rv32/corep4x/README.md#p4-cache-arbiter-check).

To test the early boot window, run the following from this directory in
the IDF Python environment with the **regular game image** installed.
Keep the raw logs private. This resets the board 100 times over USB.

```sh
python check_boot.py --port "$PORT" --count 100 --out target/boot-check
```

Each reset must reach the monitored mode 2 message with a single USB reset
and no panic. The first 99 cycles stop at that message, before mounting
the SD card. The last cycle waits for the application to confirm startup.
The test stops on a failed or incomplete capture.

On 2026-12-19 the P4 v3.2 at 400 MHz passed all 100 USB resets with the
same `vintage-jit` image (10,817,920 application bytes, SHA-256
`537fab0f4b29be1c13efb314f1f2283121f2e8abd962107fe15b6a55560ac420`).
The handover appeared at 1,961–1,970 ms on the boot log clock. The final
boot mounted exFAT, found Gaia, 415 vintage programs and the DGT board,
and confirmed the start. The test did not cycle external power or force
an actual hardware stall.

## Pins and settings

From M5Stack's factory firmware (`m5stack/M5CoreP4X-UserDemo`, ESP-IDF v6.1) and the CoreP4X's
documentation:

| What | Pins |
|---|---|
| C6 module (ESP-Hosted, SDIO slot 1, 4 bits) | CLK 43, CMD 44, D0–D3 45–48, reset 42 |
| Ethernet (P4 EMAC, IP101GRI at address 1) | Reset 52, MDC 31, MDIO 36, RMII clock 32, TX_EN 33, TXD0 41, TXD1 35, CRS_DV 28, RXD0 29, RXD1 30 |
| microSD (SPI mode, so as not to share SDMMC with ESP-Hosted) | CS 50, MOSI LP7, MISO LP8, SCK LP10; power (the L3B rail) and card detect on the M5IOE1 expander |
| Internal I2C, port 0 (touch 0x58, ES8311 0x18, ES7210 0x40, RTC 0x32, IMU 0x6A, M5PM1 0x6E, M5IOE1 0x6F or found by the driver) | SDA LP11, SCL LP9 |
| I2S (ES8311, ES7210) | MCLK LP2, BCLK LP6, LRCK LP4, DAC data LP3, ADC data LP5 |
| Screen (ST7102, MIPI-DSI 2 lanes) | reset, power and backlight on the M5IOE1 expander; touch interrupt LP1 |
| USB host | USB-C host D−/D+ 24/25 (full speed); USB-A host on the high-speed controller and its own UTMI PHY (the factory firmware's `peripheral_map = BIT0`); 5 V outputs on the M5IOE1 expander (USB-A IO2, USB-C IO4) |

The partition table (`partitions.csv`) has one application slot of 15.9 MB (decided on
2026-12-15, #148): the screen's pre-rendered glyphs and the vintage machines do not fit two slots
of 6 MB. After the initial USB installation, the board can download signed updates
over Ethernet or Wi-Fi to the SD card. The installer saves the previous image
before rewriting the application slot (#58). Its partitions have explicit offsets: without them
espflash starts the first one at the table's own address (0x9000), over the table.

## What it does today

The whole application, `crates/app`, the very code the simulator runs, with every engine linked in
(Maia-3, Gaia, the vintage machines' registry, the provisional engine), the books, the endgame
tables, the voices, the preferences, the games saved on the card and the game in progress kept in
the NVS; and the board's first drivers (below): the internal I2C bus, the power management chip and
the I/O expander (M5Stack's drivers), the rails, the SD card, the clock (the factory firmware's
tools), the LCD and the touch panel (M5Stack's drivers), the USB host and the e-boards on its USB-A
port (Espressif's drivers), the sound (the ES8311 codec through Espressif's `esp_codec_dev`, the
amplifier), the C6 module and the network (Espressif's ESP-Hosted and `esp_wifi_remote`: Wi-Fi,
HTTPS, the local network with mDNS, the network's time), Bluetooth LE through the same module
(ESP-IDF's NimBLE over ESP-Hosted's HCI: the Pegasus emulation for phone apps, Chessnut boards),
Improv Serial on the USB console. The firmware has been used to play chess on a physical CoreP4X.
Testing of individual drivers and board combinations is still in progress. What the firmware has no driver for yet is declared absent in its
`Capabilities` (`src/main.rs`), what did not start is declared failed (`Capabilities::failed`),
and the application does without; its screens grey what needs it, with the reason, and keep the
preferences that need it for the next start:

| Missing | Issue | The application |
|---|---|---|
| The USB host, when its start fails (bring-up step 16) | #47 | no e-board link: the board is lost from the start, as one unplugged (#136); the screen says so: "The e-board's USB port did not start" |
| E-boards over Bluetooth but Chessnut's (Square Off, the Pegasus as a board, ChessLink's Bluetooth module) | #138 | not seen: over USB, Chessnut, Certabo and ChessLink boards are read, and Chessnut boards over Bluetooth LE (their protocols from PicoChess, not yet tried on real boards) |
| The sound, when the codec's set-up fails (bring-up step 17) | #49 | silent (`Capabilities::audio_out` false); Sound and voice greyed: "The sound chip did not start" |
| Voice commands (the microphones only record, `src/recorder.rs`) | #104 | no voice commands |
| The C6 module, when its link or its Wi-Fi does not come up (bring-up step 18) | #50 | no Wi-Fi setup. Ethernet can still bring Lichess, updates and remote engines online (#223) |
| Bluetooth LE, when the module's controller does not start or NimBLE does not sync with it (bring-up step 19) | #51 | no Pegasus emulation, no Bluetooth boards (`Capabilities::ble` false) |
| Updating the C6 module's firmware (`firmware/c6-hosted.bin` on the card) | #50, #58 | the module's firmware is the one it came with (below, "The C6 module and the network") |
| The LCD, when its set-up fails (bring-up step 13) | #46 | the screen is drawn into memory, the backlight stays off; `Capabilities::screen` is `None` |
| The touch panel, when its set-up fails (step 14) | #46 | no touch reaches the screen; `Screen::touch` is false |
| The clock, until it is set (by the network's time once Ethernet or Wi-Fi has an address, step 18; or by the clock chip kept since) | #160 | the date is unknown: games are saved as `games/game-0001.pgn`… (a counter in the NVS), dated `????.??.??` |
| The SD card, when none is in the slot or it fails to mount | #48 | finds no file: the provisional engine plays, the default preferences, no books, voices nor ROMs; nothing saved (`Capabilities::card`) |

Files are read and written under `/sdcard` with `std::fs`, as the simulator does in its folder.

At boot it starts Improv Serial on the USB console, logs the free heap (internal RAM and PSRAM:
free, lowest, largest block), brings the board up (`src/board.rs`, each step logged: the checklist
below; from step 3 on, the C6 module on a thread of its own), times the network's blocked matrix
product (#52), checks the drawing (`src/display.rs`: the FemtoChess startup screen, drawn the
right way up into the LCD's hidden frame buffer, its time and its checksum, which `cargo run
--release -p femtochess-ui --example start_screen` prints on the PC: they should match), shows that
screen and turns the backlight on, starts the USB host and the sound's codec, waits for the C6
module (step 18) and its Bluetooth LE (step 19), then starts the application and logs how long it
took (the card read, the first engine built) and the time the first screen took to draw.
The early reports include the heap and each task's stack high-water mark. Once the startup
screen is visible, the standard build logs only free internal RAM and PSRAM at each stage
and once a minute during play.

The optional `stack-report` feature restores detailed diagnostics while the display is active. Under esp-emu
the full report runs every 20 seconds. On the dual-core board, FreeRTOS scans all stacks
in a critical section. A full report with Gaia loaded took about 80 ms, including logging,
and coincided with a white flash. The LCD needs its DMA interrupt roughly every 16 ms.
Use the detailed report for development only.

### Threads

| Thread | Core | Priority | Stack |
|---|---|---|---|
| `main` | | | ESP-IDF's main task (`CONFIG_ESP_MAIN_TASK_STACK_SIZE`, 16 KB): starts `app` and waits |
| `app`: the screen, the session, the card, the small engines built (a vintage machine's ROM unpacked) | 0 | 5 | 96 KB, internal RAM |
| `engine`: Maia read from the card and playing (5 KB of stack measured for each, on the PC with the firmware's optimisation), the tutor's own Maia beside Gaia, a vintage machine, the provisional engine | 1 | 1 | 64 KB, PSRAM with 256 KiB L2 |
| `v5-sub`: secondary 68000 for the Fidelity V5 | 0 | 1 | 16 KB, PSRAM with 256 KiB L2 |
| `gaia`: Gaia built and searching, the opponent's or the analysing one's, and the endgame tables' probes before its searches | 1 | 1 | 768 KB, PSRAM (`femtochess_gaia::STACK`; below) |
| `gaia-helper`: the threads started from `gaia`, with its core, priority and memory: each search's helper (it stops the search, and reads an analysis's lines), gaiachess's reporter (idle) | 1 | 1 | theirs, in PSRAM: 32 KB (`femtochess_gaia::HELPER_STACK`, 2 KB measured), 64 KB (gaiachess's) |
| `voice`: the voice's clips read from the card and decoded, clip by clip, for the loudspeaker (`femtochess_audio::player`); started with the first voice | 1 | 6: above the engines, Gaia's search and the services' threads | 64 KB, PSRAM (`opus-pure` keeps its buffers on the stack: 37 KB deep on the PC with the firmware's optimisation) |
| `board-reader`: the e-board's link opened, probed, read with the board's protocol, and opened again (`src/usb.rs`); a Bluetooth board looked for and connected (`src/ble.rs`) | 0 | 6 | 16 KB, internal RAM |
| `touch`: the touch panel read every 20 ms when its interrupt says it has a report, and while a finger is down; its touches queued for `app` (`src/touch.rs`, `femtochess_ui::touch`) | 0 | 6 | 6 KB, internal RAM (1.6 KB used under esp-emu) |
| `sound`: the samples taken from the application's mixer and written to the codec, the amplifier switched (`src/audio.rs`); started when the application opens the loudspeaker | 0 | 7 | 8 KB, internal RAM |
| `usb_host` (ours, in C), `USB-CDC` and the HID driver's (Espressif's drivers): the USB host library's events, the class drivers' transfers and callbacks | 0 | 10, 11, 11 | 4 KB each |
| `radio`: the C6 module, Wi-Fi and Bluetooth LE brought up (`src/net.rs`, `src/ble.rs`); ends once done | 0 | 5 | 12 KB, internal RAM |
| `improv`: Improv Serial on the USB console (`src/improv.rs`) | 0 | 4 | 8 KB, internal RAM |
| `web`: FemtoChess Web HTTP and WebSocket worker, started from Settings. Reads and writes SD files. The application handles changes to settings and firmware. | 0 | 5 | 48 KiB, PSRAM |
| the network's services, started by the application through std without a stack size: Lichess, each of its streams and their readers, Wi-Fi and the set-up page's clients, the computers of the network (`pthread` among the tasks) | any | 5 | ESP-IDF's default for threads, `CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT`: 16 KB, internal RAM (a TLS handshake takes some 6 KB of stack, under the application's own frames) |
| ESP-Hosted's (`sdio_rx_buf`, `sdio_read`, `sdio_process_rx`, `sdio_write`, its RPC tasks), started before `main` by its constructor; lwIP's `tiT`, ESP-IDF's `sys_evt`, mDNS's | any | ESP-Hosted's 23, lwIP's 18 | ESP-Hosted's 5 KB each (3 KB for `sdio_rx_buf`, `CONFIG_ESP_HOSTED_DFLT_TASK_STACK`), lwIP's 3 KB, the event loop's 6 KB (it runs our handlers of the Wi-Fi's events), mDNS's 4 KB |
| `nimble_host`: NimBLE's host (its events, the GATT service's accesses, our shim's callbacks), started at step 19 | 0 | 21 | 6 KB, internal RAM (`CONFIG_BT_NIMBLE_HOST_TASK_STACK_SIZE`; ESP-IDF's default is 4 KB) |

`src/tasks.rs` starts the Rust threads through ESP-IDF's pthread settings
(`ThreadSpawnConfiguration`) and logs their stacks' high-water marks, then every task's
(`uxTaskGetSystemState`, `CONFIG_FREERTOS_USE_TRACE_FACILITY`); the USB tasks are created by
`components/femtochess_usb/shim.c` and Espressif's drivers. The sizes are guesses until the board
reports its high-water marks, but Gaia's and Maia's, measured on the PC with the firmware's
optimisation (below). `gaia` sets the settings the threads it starts inherit (ESP-IDF's
`ThreadSpawnConfiguration`, `inherit`): Gaia's helpers are then named `gaia-helper` among the
tasks, on the second core at priority 1, their stacks in PSRAM (without it, gaiachess's reporter
would take 64 KB of internal RAM, and ESP-IDF's defaults: no core, priority 5).

**The task watchdog does not watch the second core's idle task**
(`CONFIG_ESP_TASK_WDT_CHECK_IDLE_TASK_CPU1=n`): that core is the engines', and one at work at
priority 1 (Gaia's search, an analysis without end, a vintage machine emulated, Maia's inference)
keeps its idle task waiting, as it should. Watched, the idle task would only say that an engine
works, every 5 s, with both cores' backtraces on the console that carries Improv's packets; having
the engines yield a tick (10 ms at `CONFIG_FREERTOS_HZ` 100) now and then would need a hook in
every engine's loop, gaiachess's search among them, and would cost them that time. An engine still
stops within 50 ms: it watches its stop flag (Gaia's helper, at the same priority, runs within a
tick; the search checks Gaia's flag every 512 nodes). The first core's idle task is still watched:
the application, the screen and the drivers. The idle task also frees the memory of the tasks
that ended by themselves: the engines' threads are joined instead (`EngineWorker::close`), which
frees theirs at once.

### The engines: memory, stacks and load times

The standard firmware includes the [vintage translators](../../tools/vintage/rv32/sram.md).
They share 32 KiB of internal SRAM for 68k traces and frequently executed
[JIT blocks](../../tools/vintage/rv32/corep4x/tier2.md), plus 2 MiB of PSRAM for linked 68k, H8, H8S, AVR8, SPARClite and ARM code.
ESP-IDF memory protection remains enabled. See the [physical board results](../../tools/vintage/rv32/corep4x/README.md)
for timings.

**Current release budget.** The [restored resources](#compressed-resources)
occupy 6.03 MiB of PSRAM. Gaia uses a 4 MiB transposition table on the board. The JIT
reserves another 2 MiB. The desktop simulator keeps 8 MiB. In the JIT tutor test, an 8 MiB table required
8.25 MiB contiguous while the largest available block was 6.75 MiB.
The smaller tables leave space for both engines and the same allocation
size is reused across games.

The two DEFLATE tutor runs in esp-emu with radio off on 2026-12-19
loaded Gaia beside Maia, then Maia beside Gaia and saved both games.
Each configuration had at least 1,771 KiB of PSRAM free throughout.
The largest free block fell to 440 KiB after the change of opponent,
despite over 2.5 MiB free in total. Check fragmentation
again before increasing either table or adding large allocations.

**Maia in int8 and Gaia together** (#155, #90; decided on 2026-12-17). Maia runs in int8 on the
PIE (below, "Maia's int8 kernels"), which leaves room for Gaia beside it: `capabilities()` says
`maia_and_gaia: true`, and the application keeps both in memory (`crates/app`, `App`). The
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
  (768 KB, below), about 16.4 MiB. Its first construction reads the network in 4 KB parts straight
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
  (`src/heap.rs`) now makes a block of 1 MiB or more aligned beyond 4 bytes from a plain block of
  a class's start, with room for the alignment: freed, it leaves a hole that the same block fits
  again, wherever the hole begins. It costs some 3 % of those blocks: about 0.35 MiB for Gaia's
  tables.

**Before compression, under esp-emu** (#190, `tools/esp-emu/run.py`, below), whose heap is the board's (the same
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
room, `src/heap.rs`: some 0.4 MB less free than before, 6,211 KB at the lowest, but blocks of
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
from the card, as at 20 MHz (it is now read at 40 MHz when it can, "The card's clock" below):

| | Estimated on the board | Under esp-emu (not the board's time) |
|---|---|---|
| Maia in int8 (its 5.4 MB file read) | 3 to 5 s | 5.9 to 6.0 s |
| Maia from its f32 file, without the int8 one (20.9 MB read, quantized while read) | 11 to 21 s | 19.0 s |
| Gaia, the first time (its network's 3.25 MB read and checked; 12.5 MiB zeroed in PSRAM) | 2 to 4 s | 3.0 to 3.1 s |
| Gaia, the next times (no card: 12.5 MiB zeroed in PSRAM) | 0.1 to 0.2 s | 0.05 to 0.07 s |
| The tutor's Maia, beside Gaia (on the second core, beside Gaia's analysis) | 3 to 5 s | 10.7 to 12.4 s |

The log has the real ones: `the application started in …, its engine built in …` (the first
engine), `engine: …, in …` (a new opponent, the old one's end included), `analysis: Gaia built in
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
| Gaia's construction (its per-thread data built on the stack) | `gaia` | 375 KB | 768 KB |
| A Gaia search: about 220 KB, then 4.9 KB a ply; depths 18 to 22 | `gaia` | 230 to 320 KB | |
| A Gaia analysis, 3 lines, to depth 18 | `gaia` | 180 to 200 KB | |
| The deepest search Gaia allows (128 plies), computed | `gaia` | about 735 KB | |
| The endgame tables' probe (a 5-piece ending's best move and lines) | `gaia` | 130 KB | |
| Each search's helper (its stop; an analysis's lines read and reported) | `gaia-helper` | 2.2 KB (15 KB in a debug build) | 32 KB |
| Maia's weights read; one move | `engine` | 4.3 KB; 5.1 KB | 64 KB |

**Rust's heap in PSRAM first** (`src/heap.rs`, the firmware's global allocator). ESP-IDF's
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

### Maia's int8 kernels (#155)

`crates/nn`'s `int8` takes a board's kernels at start-up (`int8::install`, a `Kernels` of three
function pointers); every product then runs them, and without them its pure-Rust references run,
as on the PC. The firmware installs ours at the start of the application's thread, at every boot,
before the application builds its engine (`src/main.rs`; the log says `Maia's int8 kernels on the
PIE installed`), without a check (decided on 2026-12-17): the `pie-check` feature is the board's
diagnostic (the bring-up checklist, at its end). Ours are in assembly, built by ESP-IDF's GCC 15.2
with the PIE and the hardware loops (`-march=…_xesploop_xespv`, as for every component on this
chip), in `components/femtochess_pie`, and reached from `src/pie.rs` (the only `unsafe`, its
invariants checked there: lengths, alignments by the types):

- **The panel product** (`int8_panel.S`, `PanelKernel`): the 16 sums of a panel of 16 outputs
  for every row, in the PIE's accumulator: `esp.zero.qacc`, then for each block of 16 inputs
  (`esp.vld.128.ip` into `q2` or `q3`, in turn) 16 `esp.vsmulas.s8.qacc.ld.incp`, each adding
  one input times the panel's row to the 16 lanes, saturated as the reference saturates, while
  loading the row two ahead (`q0` and `q1`, in turn); `esp.st.qacc.{l.l, l.h, h.l, h.h}.128.ip`
  store the row's sums. Two blocks per turn of a hardware loop (`esp.lp.setup`). 17 instructions
  for 16 × 16 multiply-accumulates, and 15 more a row: at 256 inputs, 286 instructions for 4096
  multiply-accumulates, 1.12 per 16.
- **A row's quantization** (`int8_scale.S`, `QuantizeKernel`): its largest magnitude (four
  running maxima), its scales (two divisions), then four values at a time: `fmul.s`, `fmax.s`,
  `fmin.s`, `fadd.s` of 1.5 · 2²³, `fmv.x.w`, `sb`. Some 11 instructions a value (16 in Rust).
- **A panel's dequantization** (`int8_scale.S`, `DequantizeKernel`): `fcvt.s.w`, two `fmul.s`,
  `fadd.s`, the 16 outputs' scales in registers, four sums at a time. Some 7.4 instructions a sum
  (19 in Rust).

The attention's other scalar work (its keys and values quantized per head, its scores
dequantized with the bias), GELU, the softmax and the norms stay Rust's. Under esp-emu, whose
cycles are not the board's (about one an instruction), a pass of Maia-3 5M in int8 takes 3.36 s
with the Rust kernels and 0.29 s with these: the products 56 ms (3.08 s in Rust), the quantization
31 ms (45), the dequantization 23 ms (59), the rest 183 ms (GELU some 59, the attention's other
work some 110).

### Gaia's P4-B kernels (#83)

Gaia's network on the board is P4-B (gaiachess's `src/nnue_p4/`, `nnue-p4`), whose kernels are
plain Rust (`nnue_p4::scalar`) for the P4: rustc does not know the PIE. gaiachess takes a host's
own under `embedded` (its #502, merged as `555306b2`): **a hook** (`nnue_p4::hook`, reached through
`femtochess_gaia::kernels`), where the host installs function pointers for the kernels it has
(`hook::install`, a `Kernels` of five `Option`s); every kernel left out, and all before the
install, is gaiachess's reference. The firmware installs ours at the start of the application's
thread, at every boot, right after Maia's (`src/main.rs`; the log says `Gaia's P4-B kernels on the
PIE installed (#83)`): every Gaia the application builds evaluates with them. Under `embedded`
gaiachess lays out the arrays the kernels take 16-byte aligned (`repr(C, align(16))`: the weights
in the order of their file, the accumulators of every ply, the Finny table's), as the PIE's 128-bit
loads and stores need; `src/pie.rs` checks each pointer and runs the reference for one that is not
(none is: `pie-check` counts them).

**Which kernels**: those the profile of P4-B on RV32 showed (#195's harness under qemu, the
firmware's profile with Zba/Zbb/Zbs, per function through a TCG plugin that counts each address's
instructions, attributed to the innermost inlined function by `llvm-symbolizer`; n800's network).
A node of the bench costs 39,380 instructions: the head (`forward`: L1's and L2's products, `dot4`
alone 43 % of the node) 27,905 (70.9 %), the accumulators' moves (`add_sub`, `add_sub2`) 3,914
(9.9 %), the pairwise product (`activate`) 1,585 (4.0 %), the refreshes from the Finny table
(`add_row`, `sub_row`) 593 (1.5 %), and the rest of the search 4,800 (12 %). An evaluation
(gaiachess's `bench::run_eval`: a move's updates, then the output) costs 77,730, 55,570 of them in
`forward`. So the hook carries the four rows and **the output**, the pairwise product then the head
in one call (`hook::Output`: no activations to hand over between the two).

The kernels, in assembly in `components/femtochess_pie` (each file's header holds its contract and
why it equals the reference), reached from `src/pie.rs`:

- **The rows** (`gaia_rows.S`: `add_sub`, `add_sub2`, `add_row`, `sub_row`), 16 lanes a step of a
  hardware loop of 16 (`esp.lp.setup`): `esp.vldext.s8.ip` loads 16 int8 of a row sign-extended to
  int16 in two registers; `esp.vsub.s16`, `esp.vadd.s16` and their `.ld.incp` and `.st.incp`
  forms subtract and add, loading the next sums and storing the last ones on the way. 7, 10, 6
  and 6 instructions a step: 0.45, 0.64 and 0.39 an element.
- **The pairwise product** (`gaia_head.S`, `femtochess_pie_gaia_activate`), 16 outputs a step of
  16 instructions: `esp.vmax.s16` and `esp.vmin.s16` clamp both halves to 0…255 (the right one at
  0 too, which changes nothing: a product below 0 gives 0 either way), `esp.vmul.u16` multiplies
  and shifts by 9 (SAR; its rounding is CFG's `vxrm`, which the kernel sets to FLOOR and restores),
  `esp.vunzip.8` packs the low bytes.
- **The head** (`gaia_head.S`, `femtochess_pie_gaia_forward`), on gaiachess's own layout (T7's:
  a group's 4 inputs to its outputs, 16 bytes for 4 outputs): one pass over the groups for each 16
  bytes of a group, `esp.vldbc.32.ip` repeating the group's 4 inputs in a register's 4 words and
  `esp.vmulas.s8.qacc.ld.xp` adding each lane's product into QACC while loading the next group's
  weights (2 instructions for 16 products), then the 16 lanes stored, a 4 × 4 transposition
  (`esp.vunzip.32`) and `esp.vadd.s32` sum each output's 4 lanes and add the biases. L1: 8 passes
  of 64 groups, dense (the zero groups the reference skips cost 2 instructions each here, less
  than finding them); L2: 16 of 16. The squared and linear activations, the gate and L3 in the
  core's integer instructions with Zbb's `min`, `max`, `minu` (from v6.1.1 ESP-IDF assembles our
  components with them), a1 · L3's weights in QACC. About 3,100 instructions an output and 500 for
  the pairwise product.

**Bit for bit, where P4-B goes.** The PIE's `esp.vadd.s16`, `esp.vsub.s16`, its QACC and
`esp.vadd.s32` saturate (GAS sets their sat bit), where gaiachess's reference wraps; the two agree
on every sum within range, and P4-B's always are: an accumulator holds the feature transformer's
bias and at most 32 rows of ±128, 64 on the way between two boards (a refresh from the Finny
table), so within the int16 range for biases within ±24,575 (n3200's: −74 to 281); a head's sums
are at most 256 products of 127 by ±128 besides its bias. Each instruction's sat bit at 0 (GAS's
`trunc` operand) would wrap like the reference, but esp-emu 1.6.0 does not run those forms (an
`Illegal instruction`; it runs every saturating one): the kernels keep GAS's default, which ESP-DL
uses too. The `pie-check` build shows what the PIE does beyond (below).

Under esp-emu (about one cycle an instruction, not the board's time; the `pie-check` run's tables):

| Kernel, a call | PIE | Rust | Speed-up |
|---|---|---|---|
| `add_sub` | 137 | 2,570 | 18.8× |
| `add_sub2` | 187 | 3,082 | 16.5× |
| `add_row`, `sub_row` | 117 | 1,801 | 15.4× |
| `activate` (its wrapper's copy of the 256 bytes out included) | 500 | 3,239 | 6.5× |
| `forward`, the kernel alone (60 % of the groups of activations not zero) | 3,216 | 22,916 | 7.1× |
| the output, as the hook calls it (`activate`, then `forward` on dense activations) | 3,577 | 41,632 | 11.6× |

An evaluation within two moves of 12 positions (its moves' updates and the walk's own moves
included, as `bench::run_eval`): 66,900 cycles with Rust's kernels, 5,801 with the PIE's (11.5×).
A node of a search to depth 8 on four positions (56,829 nodes, the same with both): 32,911 cycles,
6,825 (4.8×): the network is now some 2,000 cycles of a node, the rest of the search 4,800.

### The NVS

The game in progress is kept in the NVS (namespace `femtochess`, `platform::Store`), each write
whole or not at all. The secrets (the Lichess token, the Wi-Fi passwords, the computers' tokens)
are in a namespace of their own, `secrets`, **unencrypted, by decision of 2026-12-15**: NVS
encryption needs flash encryption or an HMAC key in eFuses, which this firmware never turns on.
They never go to the SD card or to the logs, nor to the C6 module's flash: its Wi-Fi driver runs
without its NVS (`src/wifi.rs`), so a network's password lives in the module's RAM only, until the
next network or the module's reset. The `nvs_keys` partition stays, unused. Keys longer than the
NVS's 15 characters are hashed (`src/nvs.rs`).

### Updates: the install mode, the flasher and the rescue (#58)

The board has one application partition, `factory` (`partitions.csv`): no second slot to write
while the firmware runs. A new firmware is downloaded to the card by the application
(`crates/update`, Settings › Updates), then written over the running one at the next start, from
PSRAM, by a flasher in internal RAM. **A power cut during that write (about a minute on the board)
leaves the board without a firmware: it is then reflashed over USB with the web installer.** The
developer chose this over changing the partitions (decided on 2026-12-18).

**The install.** Restart to install writes `fw-install = update` in the NVS (namespace
`femtochess`, `src/update.rs`) and the application restarts the board. Early in the next start,
after the bring-up and the card but before the radio, the engines and the application, the
install mode (`src/install.rs`):
1. copies the running image to the card, `update/previous.bin`, with its version, size and
   SHA-256 in `update/previous.json`, unless that copy is already there (its length from the
   image's header and segments, its SHA-256 read from the flash);
2. reads `update/femtochess.bin` into the PSRAM, whole (14.2 MB, contiguous), hashing it (on the
   SHA accelerator, as every SHA-256 of the install mode: below, #203);
3. checks it against `update/latest.json` and its signature, checked again (the release key; the
   test key too only in the `emu` build): the firmware for the `corep4x`, its size and SHA-256;
4. checks that it is an ESP32-P4 application image: its magic byte, chip id 0x0012, its segments
   up to its checksum, the SHA-256 the build appends (the bootloader's own check), its
   application description; and that this chip's bootloader would start it, with ESP-IDF's own
   checks (`bootloader_common_check_chip_validity`, `bootloader_common_check_efuse_blk_validity`:
   the chip revisions and eFuse block revisions the image accepts). **A release's image must be
   saved with our bootloader** (`espflash save-image --bootloader …/bootloader.bin`): without it,
   espflash writes its own bootloader's range into the header, up to chip revision v1.99, and the
   bootloader of this v3.1 chip refuses it ("chip revision check failed", seen under esp-emu);
   the install mode now refuses such an image before writing anything;
5. shows "Installing FemtoChess X", "Do not switch the board off. It restarts by itself in about a
   minute." with an empty progress bar, in the language of the card's preferences (the updates'
   page drawn by Slint: `femtochess_ui_model::installing_view`, six languages);
6. forgets the install asked for (a start that fails from here on does not try it again) and calls
   the flasher.

Anything wrong before the flasher's point of no return writes nothing: the install is forgotten,
why is kept in the NVS (`fw-note`), and the board restarts as it was; the application then says
"The new firmware could not be installed." on Home and on the updates' page
(`platform::Update::failed_install`). A start that follows a crash while an install was asked
forgets it too (the install mode itself may have crashed).

**The flasher** (`components/femtochess_flasher/`, C, FemtoChess's own code; its header gives the
reasons in full, with ESP-IDF's sources):
- **ESP-IDF's flash driver, not the ROM's legacy functions.** `esp_rom_spiflash_*` read their
  chip's description through `rom_spiflash_legacy_data` (0x4ffbffe8), in the memory ESP-IDF gives
  the heap once the scheduler runs (`heap/port/esp32p4/memory_layout.c`), and the ROM's header says
  not to call them from an application. `esp_flash_*` on the default chip, the NVS's own driver,
  is in IRAM (`SPI_FLASH_PLACE_FUNCTIONS_IN_IRAM`); its OS hooks are the flasher's, as the panic
  handler gets its no-OS ones.
- **The caches and the PSRAM.** The P4's flash and PSRAM have their own MSPI controllers
  (`SOC_PSRAM_MEMSPI_IS_INDEPENDENT`) behind one cache; ESP-IDF keeps that cache on during a write
  when no flash page is mapped (`spi_flash_os_func_app.c`, the firmware run from PSRAM). This
  firmware runs from the flash, so the flasher does what ESP-IDF does for it: each 64 KB block is
  copied from the PSRAM into an internal buffer with the cache on and the flash idle, then erased
  and written with the external memory's cache suspended (`esp_cache_suspend_ext_mem_cache`, its
  `start` hook).
- **Nothing else runs**: all interrupts off on its core, the other core stalled
  (`esp_cpu_stall`), the branch predictor off; its code in IRAM and its data in DRAM
  (`linker.lf`), built without jump tables nor hidden `memcpy`, its stack the application's task's
  (internal RAM, checked). Every function it reaches by direct calls is in IRAM or ROM (checked in
  the ELF); the only exception in ESP-IDF's driver is an error log for an I/O mode the chip lacks,
  which the boot's own reads would have met. Its calls through pointers too: the SPI1 host's
  driver has two functions in the flash (`supports_direct_read`/`_write`, `spi_flash_hal.c`), which
  `esp_flash_read`/`_write` call with the cache on, so once their block is rewritten the new
  image's bytes run there (under esp-emu: an illegal instruction after 211 of 218 blocks, when the
  two images' layouts differed). The flasher writes through a copy of that driver in internal RAM
  with those two replaced, and checks, before the point of no return, that every function of that
  copy and of the chip's driver is in IRAM or ROM.
- **The watchdogs**: the task and interrupt watchdogs (MWDT0, MWDT1) disabled, as
  `esp_restart_noos` does, and the RTC watchdog kept off, as the application keeps it. It is no
  safety net here: a reset in the middle of the write leaves the same half-written partition as a
  hang. (An earlier esp-emu run with it armed and fed reset the chip after 208 of 218 blocks; that
  was the crash above, in the host driver's functions left in the flash, which the panic handler
  ends with an RTC watchdog of its own, `esp_panic_handler_enable_rtc_wdt`, not the feed failing.)
  The flash driver's own timeouts end a wait the flash never ends.
- **The screen**: ESP-IDF's DPI driver restarts the panel's DMA from its interrupt at each frame's
  end, so with the interrupts off the flasher restarts it itself, as that interrupt would, on the
  frame buffer shown (a link list item of its own), between blocks and in the driver's waits. The
  progress bar is copied into that frame from the same screen drawn with the bar full, then
  written back from the cache.
- **The end**: the partition read back and hashed (SHA-256 in software, in IRAM); the same as the
  image's: the chip reset (`esp_rom_software_reset_system`); else the image written once more,
  checked, and the chip reset all the same.
- **Only the factory partition**: the blocks the image covers, within the partition the table
  names `factory` (checked before the point of no return). Never the bootloader, the table, the
  NVS, and never an eFuse (`build.rs`'s guard covers the component).

**The rescue.** Every start that follows a crash (a panic, a watchdog, a locked CPU) counts as a
failed one (`fw-bad-starts` in the NVS); any other start (a power-on, the board's own restart)
begins the count again, and so does a start that runs for 30 s (`App` calls
`platform::Update::confirm` once a start after `CONFIRM_AFTER`; a new firmware's version is kept
then too). At the third failed start in a row, if `update/previous.bin` is there, of another
version than the one that runs, and matches its record, the install mode puts it back the same
way, and the application then says the new firmware could not be installed. A previous image that
does not check is removed, so that it is not tried again.
- **It covers** a firmware that crashes after the early start: once the card is mounted (bring-up
  step 11) and within its first 30 s, as a firmware that fails at every start does.
- **It does not cover** a crash before the install mode (the bring-up's steps 1 to 11, the PIE's
  kernels), a firmware that crashes only after running 30 s, a firmware that hangs without a
  watchdog's reset, a bootloader that cannot load the image, nor a power cut while the flasher
  writes: then only a reflash over USB (the web installer) brings the board back.

### Releases: how a board finds them, how one is made (#58)

**Where a board looks.** Since 0.2.1 the board reads `latest.json` and `latest.json.sig` from
`https://jromang.github.io/femtochess/updates` once a day when online and outside a game,
or on **Check now**. It verifies the signature against `crates/sdpack/keys/release.pub`.
The manifest pins the versioned GitHub Releases application and each SD file by size and SHA-256.
Earlier builds need a one-time USB install.

**Hugging Face's redirects** (`src/https.rs`). Hugging Face answers every `resolve/` URL with a
redirect: its large files (stored by Xet, the firmware's image, Maia's weights, the voices'
packs…) to its CDN, by a signed URL (302, `us.aws.cdn.hf.co` from here); its small files (the
manifest, the voices' indexes, `books.ini`) to a path on its own server (307,
`/api/resolve-cache/…`). ESP-IDF v6.1's client refuses the second: from an HTTPS server it follows
`https://…` targets only (`esp_http_client_set_redirection`), so the board's `Https` follows the
redirects itself: a GET only, up to 5, never from HTTPS down to HTTP, each hop on a connection of
its own, the last one closed first, the `Authorization` header dropped (as ureq does on the PC).
Measured on 2026-12-18 with `curl --http1.1`, Hugging Face's redirects carry 2.7 to 2.9 KB of
headers, their longest line the `Location` (1,049 to 1,162 bytes), and the request line to the
CDN is 1,029 to 1,142 bytes. That line must fit the client's send buffer (`buffer_size_tx`,
written whole, else "Out of buffer"): it is 4 KB now, 2 KB before. The receive buffer
(`buffer_size`, 4 KB) bounds no header: ESP-IDF's parser appends each value across reads, up to
80 KB in all (`HTTP_MAX_HEADER_SIZE`). Both buffers are allocated with each connection, in PSRAM.

**Making a release**

1. Update both Cargo package versions and lockfiles, update `tools/release/notes.md`, and merge
   to `main`. Use a new version for every release.
2. To test before publishing, run `tools/release.sh --key PATH` on a clean checkout and
   `tools/installer/build-firmware.sh` at the same commit. Test the signed folder with
   `tools/esp-emu/run.py --scenario release --release target/release-X.Y.Z`.
3. Publish a stable GitHub Release tagged `vX.Y.Z` at that commit. To ship the tested USB image,
   attach `femtochess-corep4x.bin`, `manifest.json` and `SHA256SUMS` from `tools/installer/firmware/`
   to the draft first. With no attached image, Actions builds it from the tag.
4. The [workflow](../../.github/workflows/installer.yml) checks the tag, USB manifest and image,
   extracts the application at 0x20000, and builds the update manifest. The signing job uses
   the `release` environment’s `OTA_SIGNING_KEY` secret (the complete release key file)
   and verifies the signature with the embedded public key. Restrict that environment to
   release tags and limit tag creation to maintainers. The publishing job uploads the assets
   before deploying the installer and metadata to Pages. Existing assets must match exactly.
5. Check the deployed files with `tools/release.sh --check-published target/release-X.Y.Z`
   against the local signed build. To retry the workflow, select the latest stable release tag.

**Where the version shows**: the boot log's first line (`FemtoChess X on the CoreP4X`,
`update::VERSION`); Settings › Updates (its row and its page); Improv's device info, which the web
installer reads; the web installer's manifest (`build-firmware.sh`: the version and the commit);
the image's own description, which ESP-IDF's boot log prints as `App version` (the commit, as `git
describe` gives it when ESP-IDF's configure step last ran: `tools/release.sh` runs it again).

**The first release on the board.** What esp-emu cannot tell (below) is measured on the board
with the first release, once it is published:
1. on the PC, set `boards/corep4x/Cargo.toml`'s version to `0.1.99` (not committed), build and
   flash with the web installer (`tools/installer/build-firmware.sh`), then set it back;
2. the board joins Wi-Fi; Settings › Updates finds the latest release on Check now. Check the real
   network, GitHub redirects, certificate bundle and release key.
3. Download (with Gaia's network or a voice ticked, for files from the CDN and from Hugging Face's
   cache): note the time; the console's `stack of update: N bytes never used` (32 KB in PSRAM)
   and the internal RAM's lowest mark;
4. Restart to install, on the console: the install mode's lines, then `flasher: pass 1: written
   in N ms, read back and checked in M ms: SHA-256 equal` and `installed in T ms`: **the write
   time** (about a minute expected; esp-emu writes at once) and the panel's frames while it
   writes (the bar must move);
5. 0.2.0 starts, Home says "Updated to FemtoChess 0.2.0", the console `updates: firmware 0.2.0
   confirmed` after 30 s, Settings › Updates "0.2.0 · up to date";
6. the times and marks written here.

### The updates' hashes on the SHA accelerator (#203)

**What runs on it.** Ed25519's SHA-512, in every check of a release's signature (the update
service's, the install mode's), and the large SHA-256s: each download, as it comes; the install
mode's (the image read into PSRAM, the running image kept on the card, the SHA-256 an image
appends); the files of a card without a record, hashed once at its first check. `src/sha.rs`
installs them at start, before the install mode, through `femtochess_sdpack::hash`'s hook; the
PC keeps the `sha2` crate's. The ROM index and each chip loaded from a ZIP use the same
hardware SHA-256. Software SHA-256 remains for Lichess sign-in and the bridge's HMAC,
as does the flasher's own SHA-256 in IRAM,
which runs with the caches and the interrupts off.

**The accelerator** (ESP32-P4 TRM v1.0, chapter 32; `SOC_SHA_SUPPORT_SHA512` and the others in
ESP-IDF v6.1.1's `soc_caps.h`) hashes SHA-1, SHA-224, SHA-256, SHA-384, SHA-512, SHA-512/224,
SHA-512/256 and SHA-512/t, a block at a time or by DMA. The firmware reaches it through ESP-IDF's
PSA Crypto (`psa_hash_setup`, `_update`, `_finish`): with `CONFIG_MBEDTLS_HARDWARE_SHA` (on by
default) its ESP driver runs SHA-256 and SHA-512 there, and TLS already linked it. mbedTLS 4 has no
software SHA-512 in this build (the driver replaces it), and its `mbedtls_sha512` is no longer
public. The driver hashes 513 bytes or more by DMA, 3968 bytes at a time, straight from PSRAM (no
copy: neither flash encryption nor the PSRAM's ECC asks for an alignment), and keeps each hash's
state in a context of its own, in internal RAM; it takes the accelerator for each update under
ESP-IDF's lock, which it shares with the AES accelerator (TLS's records): hashes on several threads,
and TLS beside them, each wait their turn for one update (16 or 64 KB). A hash that fails refuses
the signature, or is not the file's.

**The flash.** 35,792 bytes less: 14,206,528 bytes, from 14,242,320. `sha2::sha512::compress512`
(36,074 bytes) has left the link, with `<sha2::Sha256 as Digest>::finalize`; the hook, the PSA
calls and the strict check's own tests of R and of the key (`VerifyingKey::is_weak`, in place of
`EdwardsPoint::is_small_order`) take some 3 KB.

**The `pie-check` and `emu` builds** check the accelerator at start (`src/sha.rs`, `check`):
FIPS 180-4's examples for SHA-256 and SHA-512 (the one million `a` among them, whole and in uneven
pieces across the blocks and the DMA's sizes), the test key's signature of a fixed message,
accepted, and refused once altered (`femtochess_sdpack::hash::known_answers`, which the PC's tests
check in software); then they time it against `sha2`. Built for esp-emu, `sha2`'s SHA-512 is in
for the comparison (the `emu` feature), and would be used for the run if the accelerator's gave
wrong answers there. Under esp-emu every answer is right (below, "The SHA accelerator"). **On the
board, to confirm**: the `pie-check` build's known answers on the real accelerator (the plain build
has no SHA-512 but the accelerator's: a wrong one would refuse every release), its times against
`sha2` (esp-emu's are not the board's), and a release downloaded over HTTPS and installed.

### Zba, Zbb and Zbs in the Rust (#195)

**The flags.** The rustflags of `.cargo/config.toml` have `-C target-feature=+zba,+zbb,+zbs`, the
bit-manipulation extensions the ESP32-P4 has from revision v3, the only one this firmware accepts
(`CONFIG_ESP32P4_REV_MIN_300`), and with which ESP-IDF builds its C since v6.1.1 (above,
"Building"). rustc and LLVM take them for `riscv32imafc-esp-espidf` without a warning, and
`build-std` builds std, core, alloc and compiler_builtins with them as every other crate: the 160
rustc commands of a verbose build for the target all carry the flag (gaiachess, shakmaty, ours,
std's crates). The PIE's kernels, in assembly, and the C components are ESP-IDF's to build, as
before.

**What LLVM makes of them** (`riscv32-esp-elf-objdump -d` of the ELF, each function by its
symbol): 39,771 of these instructions in the Rust, none before (the C had 4,791 already); the
Rust's code 3.1 % shorter (53,796 instructions fewer) and the image 109 KB smaller (below, "Size"):

| Crate | B instructions | The code's instructions, before → after |
|---|---|---|
| gaiachess's move generation and position | 744: `sh3add` 247, `ctz` 175, `sh2add` 64, `cpop` 64, `sh1add` 51, `andn` 48 | 12,061 → 10,019 |
| gaiachess's search | 1,733: `sh1add` 332, `sh3add` 332, `sh2add` 247, `ctz` 152, `max` 141, `min` 108, `cpop` 106 | 35,988 → 32,835 |
| gaiachess's evaluation (P4-B), and the rest of it | 114: `cpop` 30, `sh2add` 24, `sh1add` 15, `ctz` 12 | 2,636 → 2,218 |
| shakmaty | 418: `sh3add` 89, `andn` 80, `ctz` 78, `cpop` 54, `bset` 44 | 10,848 → 9,285 |
| `femtochess-retro` (the vintage machines) | 15,103: `sh3add` 4,877, `zext.h` 2,108, `sh2add` 1,985, `binvi` 1,913, `sh1add` 887 | 500,220 → 481,255 |
| `femtochess-m68k` (the 68k cores) | 5,805: `rev8` 1,973 (the big-endian words), `sh2add` 1,765, `bseti` 840, `zext.h` 374 | 129,112 → 126,337 |
| `femtochess-maia3`, `femtochess-nn` | 207 | 14,847 → 14,631 |
| core, alloc, std, compiler_builtins | 6,455: `sh2add` 2,010, `sh1add` 1,360, `sh3add` 979, `minu` 699, `maxu` 489 | 269,101 → 257,784 |
| the rest: Slint, the application and the firmware, the other crates | 9,192 | 746,181 → 732,834 |

For example, in gaiachess's `generate_captures`, the king's square (`trailing_zeros` of a 64-bit
bitboard) took a multiply by a de Bruijn constant and a table lookup on the half that has it
(`lui` and `addi` for the constant, `neg`, `and`, `mul`, `srli`, `add`, `lbu`); it is now `ctz`
(and `addi` 32 for the high half). "More than one checker" was `x & (x − 1) ≠ 0` on both halves
(`seqz`, `sub`, `addi`, two `and`, `or`); it is `cpop`, `cpop`, `add` and a compare, as are the
`count_ones() == 1` tests of `is_material_draw` (410 instructions before, 192 after). An array
indexed by a square or a piece is `sh3add` where it was `slli` and `add`.

**The gain, measured without the board.** The same Rust, built as the firmware builds it
(RV32IMAFC, `ilp32f`, static code, `opt-level = "s"` with gaiachess and `femtochess-nn` at 3, fat
LTO, one codegen unit, `build-std`), once without the extensions and once with them, as a Linux
program that `qemu-riscv32` (QEMU 11.1.3, its CPU with the extensions for both) runs and counts the
instructions of: each work at two sizes, the difference of the counts over the difference of the
work cancelling the start-up. Every result is the same with and without (the nodes, the
evaluations' checksum, the perft counts, the cores' state, the machines' moves):

| Work | RISC-V instructions, without → with | Gain |
|---|---|---|
| **Gaia's search**: gaiachess's bench, its 27 positions to depth 9 on one thread, P4-B n800 (435,891 nodes) | 41,300 → 39,993 a node | −3.2 % |
| Gaia's evaluation alone: each legal move's update and forward pass, 27 positions (1,746 evaluations) | 79,467 → 77,731 an evaluation | −2.2 % |
| Gaia's move generation: perft 4 of the start and of "Kiwipete" (4,282,884 leaves) | 129.4 → 103.5 a leaf | −20.1 % |
| shakmaty's: the same perft | 178.5 → 164.7 a leaf | −7.7 % |
| The 6502 core (R65C02, the vintage work's bench program on a flat bus) | 36.85 → 34.76 a 6502 instruction | −5.7 % |
| The 68000 core (the same program) | 92.64 → 87.10 a 68000 instruction | −6.0 % |
| MM IV from its ROMs, thinking on 1. Na3 (1.25 s of its time) | 25.12 → 24.99 a cycle of its 4.9 MHz | −0.5 % |
| Amsterdam from its ROMs, thinking on 1. Na3 (10 s of its time) | 18.88 → 18.47 a cycle of its 12 MHz | −2.2 % |
| Their whole answer to 1. Na3 as engines (the ROMs unpacked, the machine switched on, the move, its thinking): MM IV d5, Amsterdam e5 | 1,263.7 → 1,262.3 and 5,651.5 → 5,531.4 million | −0.1 %, −2.1 % |
| Maia's GELU (64 × 512 values, `libm`'s `erff`) | 126.8 → 125.6 a value | −1.0 % |
| Maia's softmax (a row of 64), layer norm (a row of 256), and a block's int8 attention without the PIE's kernels | 7,296, 5,655 and 5,651,552 → the same within 0.04 % | 0 |
| Rust's int8 kernels, which the board does not run (it installs the PIE's): the panel product, a row's quantization, a panel's dequantization | 3.99 → 4.12 a multiply-accumulate; 16.79 → 16.50 a value; 12.84 → 12.83 a sum | +3.4 %, −1.7 %, 0 |

So Gaia gains 3 % a node: its nodes are mostly the network's evaluation (int8 and int16 sums),
which gains 2 %, while its move generation is a fifth shorter. The vintage cores gain some 6 %, the
machines around them less. Maia's products are the PIE's, and its scalar work does not change;
Rust's panel kernel, the PC's, loses 3.4 %: LLVM's registers allocated otherwise, two more loads
and stores in its loop. The C library is the same in both builds (musl for RV32IMAFC, built by
zig): `expf`, `memcpy` and the like are left out of the comparison, as ESP-IDF's C is already
built with the extensions. (The harness is not in the repository.)

What only the board can tell: that the chip runs them (below, "Bring-up checklist"), and Gaia's
nodes a second (#81), which these counts do not give (the caches, the PSRAM).

### Size

The factory slot holds 16,646,144 bytes. These sizes are production app
images from `espflash save-image` on 2026-12-19, including the decoder.
The times cover decompression, reversing the filter and checking the CRC
in esp-emu 1.6.0 with radio off. Physical board timing remains unverified.

| Configuration | Image bytes | Free MiB | Packed bytes | Restore ms |
| --- | ---: | ---: | ---: | ---: |
| Standard, DEFLATE | 10,370,448 | 5.98 | 1,247,504 | 499 |
| Vintage JIT, before packing | 15,870,048 | 0.74 | — | — |
| Vintage JIT, DEFLATE | 10,793,920 | 5.58 | 1,247,504 | 499 |
| Vintage JIT, Zstandard | 10,658,064 | 5.71 | 1,059,337 | 987 |

Zstandard saves another 135,856 bytes in the application. DEFLATE uses
the existing inflater and starts faster. The PSRAM low-water mark during
startup dropped by 2 KiB with DEFLATE and 601 KiB with Zstandard before
driver initialization. Both released the temporary space. Comparing the
three packed images with the original JIT build gave identical bytes for
all 2,256 nonempty rasters and all five tables.
See [compressed resources](#compressed-resources).

#### Earlier size measurements before compression

The application image weighed 14.21 MB (14,206,528 bytes), 85.34 % of the 15.9 MB
partition (`espflash save-image --chip esp32p4 --flash-size 16mb --partition-table partitions.csv
--partition-table-offset 0x9000 target/riscv32imafc-esp-espidf/release/femtochess app.bin` prints
it); it was 9.25 MB before the
application came in (#152), 12.14 MB before the first drivers (ESP-IDF's FAT, SD and SPI drivers
take some 48 KB of code, M5Stack's chip drivers and our interface 19 KB, the bus tools, the clock's
driver and `i2c_bus` about 13 KB, the rest is their strings and the bring-up), 12.30 MB before the
LCD and the touch panel (77 KB more: ESP-IDF's MIPI-DSI panel driver and its DMA, the LDO, the
ST7102's and the touch panel's drivers, `esp_lcd_touch` and our interface take about 24 KB of code
and data, the rest is their strings, ESP-IDF's DSI and clock layers, and the Rust of the screen and
the bring-up), 12.37 MB before the USB host (108 KB more; by their symbols, roughly: the USB host
library 50 KB, the CDC-ACM driver 19 KB, the HID driver 15 KB, the three chips' drivers 13 KB,
ESP-IDF's USB HAL and PHY layer, our interface 6 KB, then the Rust of the link and the e-boards'
table, and the strings), 12.54 MB before the sound (67 KB more: ESP-IDF's I2S driver, its DMA and
clocks 31 KB, with the PDM and TDM modes that `esp_codec_dev`'s I2S interface refers to;
`esp_codec_dev` 8 KB; the sound's Rust 13 KB, most of it std's channel for the samples; our
interface 1 KB; the strings), 12.60 MB before the network (477 KB more; by their symbols, roughly:
mbedTLS and the drivers of the chip's cryptography 169 KB and ESP-IDF's full certificate bundle
66 KB, HTTPS's TLS, which nothing used before; lwIP's TCP, UDP, DHCP client and server, DNS and
SNTP 45 KB; mDNS 28 KB; ESP-IDF's HTTP client 22 KB; ESP-Hosted's requests and the Wi-Fi's glue
11 KB, ESP-Hosted itself being linked before, its constructor run at every boot; the network's
Rust, ours, `esp-idf-svc`'s and std's, 87 KB; the strings), 13.09 MB before Improv Serial (29 KB
more: its Rust 22 KB, the USB-Serial-JTAG driver and its ring buffer 6 KB), 13.12 MB before
Bluetooth LE (139 KB more: 117 KB of code, NimBLE's host about 84 KB of it, the Rust of Bluetooth
some 19 KB, our interface about 6 KB, tinycrypt's elliptic curve for LE Secure Connections 4 KB,
ESP-Hosted's HCI transport 1 KB, FreeRTOS's event groups 1 KB; and 22 KB of tables and strings),
13.51 MB before Gaia's P4-B network (126 KB less: Gaia's code 43 KB smaller at `opt-level = 2`,
the tables of T7's network gone, 74 KB), 13.38 MB (13,380,272 bytes) before the engines were built
on their own threads, one big engine at a time (#157: 15 KB more, 13,395,856 bytes), 13.40 MB
before gaiachess was built at `opt-level = 3` (9 KB more, 13,405,088 bytes), 14.01 MB (14,011,088
bytes) before the int8 kernels' hook (#155: 1.7 KB more, 14,012,832 bytes; built with the
`pie-check` feature, 14,069,952 bytes: the check, the three kernels and shakmaty's FEN reading,
57 KB more), 14,018,896 bytes with Rust's heap in PSRAM first and the game's log lines (#190: 6 KB
more; built with the `emu` feature for esp-emu, 13,965,840 bytes: the USB e-boards' reader and the
Bluetooth boards left out), before ESP-IDF v6.1.1 (#193: 2.3 KB more; 13,968,736 bytes with `emu`,
14,077,808 with `pie-check`; by their symbols, roughly: NimBLE's host 8 KB more, its connections'
events held until their connection is announced, and its pairing and privacy fixes; the
certificate check 0.6 KB more, for cross-signed roots; the P4's Key Manager, taken out, 1.2 KB
less; the certificate bundle 1.7 KB and mbedTLS 4.1.1 1.9 KB less; the rest of ESP-IDF's C, built
with the bit-manipulation instructions, about 3 KB less), 14,021,232 bytes before Maia in int8
became the board's (#155: 11.3 KB more, 14,032,560 bytes; 13,980,144 with `emu`, 14,085,872 with
`pie-check`, 14,033,472 with both: the PIE's three kernels, 1.5 KB, now in every build; the
tutor's, the hint's and the engines' log lines; Maia's int8 names; the failed allocations' log),
14,032,448 bytes with gaiachess `cd09e886` (#501), before the touch panel was read on a thread of
its own and the allocator made its large aligned blocks from plain ones (5.6 KB more, 14,038,160
bytes), before the Rust was built with Zba, Zbb and Zbs (#195: 109 KB less, 13,926,272 bytes;
13,874,560 with `emu`, 13,979,344 with `pie-check`, 13,927,632 with both: the Rust's code 3.1 %
shorter, `femtochess-retro`'s 33 KB, gaiachess's 19 KB, shakmaty's 9 KB, Slint's 5 KB), before
Gaia's P4-B kernels on the PIE (#83: 2.8 KB more, 13,929,104 bytes; 13,877,392 with `emu`,
14,021,456 with `pie-check`, 13,969,712 with both: the kernels' 1 KB of assembly, their Rust
wrappers and gaiachess's hook; the check 42 KB more, its cases and searches), 13.93 MB before the
updates (#58: 14,206,544 bytes with the update service and its screens, the software SHA-512 of
Ed25519's check among them; 14,236,592 with the install mode and the flasher), before HTTPS
followed its redirects itself (5.6 KB more, 14,242,320 bytes, the first release, 0.2.0), before
the updates' hashes moved to the SHA accelerator (#203: 35.0 KB less, 14,206,528 bytes, `sha2`'s
SHA-512 gone).
From the symbols' sizes, roughly: the screen 5.8 MB as before (4.64 MB of pre-rendered glyphs, six
fonts, 378 characters each as signed distance fields of 72 px; the code generated from the `.slint`
files; Slint itself), the vintage machines 2.1 MB (`femtochess-retro` 1.55 MB, the 68k cores 0.55
MB), Gaia 1.18 MB (built at `opt-level = 3`; 0.99 MB of it precomputed tables, the rooks' magic
attack table alone 800 KB), shakmaty 0.79 MB (its attack tables), the application itself 0.11 MB.
The emulated e-board's window, compiled with the UI, is left out by the linker. Static RAM is 42.2
KB (`.dram0.data` and
`.dram0.bss`; about 32 KB before the USB host, 0.2 KB more with the sound, which also takes 1.2 KB
more of IRAM; 5.6 KB more with the network; 1.7 KB more with Bluetooth LE), and IRAM 83 KB (3 KB
more with Improv Serial, 0.5 KB more with Bluetooth LE, NimBLE's code being in flash; ESP-IDF
v6.1.1 takes 2 KB off `.dram0.data`, its sleep retention's table allocated when used, and puts
0.5 KB more in IRAM): the `bss`
that `riscv32-esp-elf-size` prints is mostly `.flash_rodata_dummy`, an address range, not RAM. See
`crates/ui`'s documentation for what would make the glyphs smaller.

## The drivers

### Sources

M5Stack's factory firmware for this board, on ESP-IDF v6.1 (FemtoChess builds with its bug-fix
release, v6.1.1), under the MIT licence:

- **M5PM1** (power management chip) and **M5IOE1** (I/O expander): M5Stack's own drivers, C++,
  as published, in `components/m5stack_chips/` with their `LICENSE`:
  github.com/m5stack/M5PM1 at `315d2899` (1.0.7) and github.com/m5stack/M5IOE1 at `8401119b`
  (1.0.9). Our `CMakeLists.txt` builds their sources without `espressif/i2c_bus`, which theirs
  require for a mode not used here: they get ESP-IDF's I2C master bus. Their transactions wait
  for ever (`xfer_timeout_ms` -1); `i2c_timeouts.h`, included before their sources, defines in
  place of their I2C functions the same ones with a 100 ms timeout (their headers define them
  only `#ifndef` their names). `shim.cpp` is our thin C interface to their classes (one instance
  each, one function per method used), `src/chips.rs` its Rust side, every call under a lock.
- **The bus tools and the clock's driver**: `i2c_bus_tools` and `rx8130_tools`, from the factory
  firmware's `components/otool_esp_component` (`otool_i2c_bus`, `otool_ic_rx8130`), as published,
  in `components/m5stack_tools/` with their `LICENSE`; they need `espressif/i2c_bus` (Apache-2.0,
  from Espressif's registry at 1.5.2, the version the factory firmware locks). `shim.cpp` is our
  thin C interface to them, `src/i2c.rs` and `src/clock.rs` its Rust side.
- **The bring-up** (`src/board.rs`): the order, the pins and the delays of
  github.com/m5stack/M5CoreP4X-UserDemo's `components/m5_corep4_component`
  (`m5_corep4_component.cpp`'s `init()`, `p4_pm1_irq_init()` and setters, `m5_corep4_pinmap.h`)
  and `main/main.cpp`.
- **The SD card** (`src/sdcard.rs`): the settings and the order of the factory firmware's
  `sd_tools` (`otool_sd`) in SPI mode, written with ESP-IDF's calls (the class is not built in).
- **The LCD and the touch panel**: M5Stack's drivers from the factory firmware
  (github.com/m5stack/M5CoreP4X-UserDemo at `2bd4c443`,
  `components/m5_corep4_component/third_party_component/`), under the Apache-2.0
  licence (each `license.txt`), in `components/m5stack_display/`:
  `esp_lcd_st7102` (1.0.0, Espressif's ST7102 driver as M5Stack adapted it to ESP-IDF v6, with
  the panel's initialisation sequence, `st7102_init_cmds` in its header) and
  `esp_lcd_touch_cst3xx` (Waveshare's CST3xx driver as M5Stack extended it to the CST3530).
  FemtoChess checks the I2C transfers and retries transient failures (#228). The touch driver's
  `CMakeLists.txt` leaves out `cst3530_update/`, the chip's firmware images and their updater,
  which FemtoChess does not take (it never updates the chip's firmware). Neither is in Espressif's
  registry. `espressif/esp_lcd_touch` (Apache-2.0) comes from Espressif's registry at 1.2.1, the
  version the factory firmware locks; `espressif/cmake_utilities`, which `esp_lcd_st7102`'s
  `CMakeLists.txt` uses, too. `femtochess_display/shim.c` is our thin C interface to them: the
  factory firmware's `lcd_init()` and `touch_init()`, with its values; `src/lcd.rs`,
  `src/touch.rs` and `src/display.rs` its Rust side.
- **The USB host and the e-boards**: Espressif's USB host stack from Espressif's registry (esp-usb,
  Apache-2.0), pinned in `components/femtochess_usb/idf_component.yml`: `espressif/usb` 1.6.1 (the
  USB host library, out of ESP-IDF since v6.0), `usb_host_cdc_acm` 2.4.1, `usb_host_cp210x_vcp`
  2.2.0, `usb_host_ch34x_vcp` 2.2.1, `usb_host_ftdi_vcp` 2.1.1 and `usb_host_hid` 1.2.1; they are
  fetched at build time, not in this repository. `femtochess_usb/shim.c` is our thin C interface
  to them; it installs the library as the factory firmware does (`usb_host_lib_task()` of
  `m5_corep4_component.cpp`, `usb_host_background_task()` of `m5_corep4_usb.cpp`) and opens the
  serial devices as ESP-IDF v6.1's CDC host example does (`example_cdc_open()`); `src/usb.rs` is
  its Rust side. The e-boards' USB IDs and settings are a table of the platform's
  (`crates/platform/src/usb.rs`), each entry with its source.
- **The sound**: Espressif's `esp_codec_dev` (esp-adf, Apache-2.0) from Espressif's registry at
  1.5.10, the version the factory firmware locks, pinned in
  `components/femtochess_audio/idf_component.yml` and fetched at build time (the later versions,
  to 1.6.2, add sharing a codec between devices and fix an ADC interface that is off here and
  other chips' drivers). `femtochess_audio/shim.c` is our thin C interface to it: the factory
  firmware's audio set-up (`app_main()`, and its audio tools, `otool_audio` of
  `components/otool_esp_component`, MIT: `audio_system_init()`, `i2s_channel_init()`,
  `i2s_tx_init()`, `es8311_init()`, `set_volume()`, `enable_pa_after_delay()`), with its values;
  `src/audio.rs` is its Rust side.
- **The C6 module and the network**: Espressif's ESP-Hosted (`espressif/esp_hosted`,
  esp-hosted-mcu) and `espressif/esp_wifi_remote` (with what it brings: `wifi_remote_over_eppp`,
  `eppp_link`, `esp_serial_slave_link`), from Espressif's registry (Apache-2.0; `Cargo.toml`'s
  `extra_components`, locked at 2.13.1 and 1.6.5 in `components_esp32p4.lock`, where the factory
  firmware vendors 2.12.9 and 1.4.0), with the factory firmware's SDIO settings
  (`sdkconfig.defaults`); `espressif/mdns` 1.15.1 (Apache-2.0), pinned. All are fetched at build
  time. `femtochess_net/shim.c` is our thin C interface to ESP-Hosted: the factory firmware's
  `esp_hosted_manual_reset()` (`m5_corep4_component.cpp`, run at the boot by
  `start_esp_hosted_reset_task()` of `main/tools.cpp`), the link, both sides' versions.
  `src/hosted.rs`, `src/net.rs`, `src/wifi.rs`, `src/https.rs` and `src/localnet.rs` are its Rust
  side, with `esp-idf-svc`'s Wi-Fi driver, network interfaces, HTTP client and SNTP; the
  approach (`esp-idf-svc`'s Wi-Fi on top of `esp_wifi_remote`) is the one of
  github.com/lilidm-lab/ESP32-P4-JC4880P443C, from which no code is taken (it has no licence).
- **Bluetooth LE**: ESP-IDF's own NimBLE (its `bt` component, Apache Mynewt NimBLE as Espressif
  maintains it, Apache-2.0; built from ESP-IDF v6.1.1, the host alone,
  `CONFIG_BT_CONTROLLER_DISABLED`) over ESP-Hosted's HCI transport
  (`CONFIG_ESP_HOSTED_ENABLE_BT_NIMBLE`, its VHCI driver). `femtochess_ble/shim.c` is our thin C
  interface to them: the module's controller started and NimBLE set up in the order of
  ESP-Hosted's example for this case (`examples/host_nimble_bleprph_host_only_vhci`, Apache-2.0),
  the Pegasus's GATT service and its advertising, and a Chessnut board as a central, found,
  connected and subscribed to as PicoChess's Bluetooth transport does it
  (`eboard/ble_transport.py`, GPL-3.0). `femtochess_ble/bindgen/esp_bt.h` is an empty header for
  esp-idf-sys's bindings (see "Bluetooth LE" below). `src/ble.rs` is its Rust side. No Rust crate
  for it: `esp32-nimble` does not fit a host-only stack (below).

esp-idf-sys builds the C components again only when its build script runs again, which a change
of `sdkconfig.defaults` triggers: after editing a file of `components/`, `touch sdkconfig.defaults`
before `cargo build`.

### The I2C bus

`src/i2c.rs`: the factory firmware's `i2c_bus_tools` on port 0 (SDA 11, SCL 9, 400 kHz, internal
pull-ups on), over `espressif/i2c_bus`. Our shim creates ESP-IDF's master bus first with
the same glitch filter (7). The tools find it on their first lookup, avoiding a misleading
uninitialised-port error from ESP-IDF. Each scan registers the chips that answer at 400 kHz
(the clock is used through its device). The master bus's handle (`Bus::handle`, `Board::i2c`)
is shared by M5Stack's power management and expander drivers, `esp_lcd_touch_cst3xx` and
`esp_codec_dev`. Each adds its own devices at their own clock rates (the M5PM1 at 100 kHz,
the M5IOE1 at the clock it answered at). ESP-IDF's driver locks the bus for each transaction
across tasks. M5Stack's chip drivers' transactions give up after 100 ms; `i2c_bus`'s after its
`CONFIG_I2C_MS_TO_WAIT` (200) divided by the tick period, which it passes as milliseconds: 20 ms
at this firmware's 100 Hz tick (200 ms on the factory firmware's 1000 Hz).

### The bring-up, compared with the factory firmware's

| Step | The factory firmware | FemtoChess |
|---|---|---|
| 1 | `i2c_tools`: the bus at 400 kHz, internal pull-ups, scanned, the chips found registered | the same |
| 2 | `pyb.begin(bus, 0xFF, 400 kHz, polling)`: the expander found among 0x4F, 0x6F, 0x70–0x76, 0x50 | the same call, without interrupt handling (it polls for the card detect's interrupt: card hot-plug is not handled yet) |
| 3 | touch and LCD resets: open-drain outputs, released; L3B rail on, 50 ms; card detect pulled up (and its interrupt) | L3B off for 200 ms before turning it on to reset the SD card on a warm boot, no interrupt |
| 4 | `pm1.begin(bus, 0x6E, 100 kHz)`, watchdog off, LED off | the same |
| 5 | the bus scanned again | the same |
| 6 | single click no longer restarts (it puts the board to sleep instead, in a task), GPIO interrupts masked but the IMU's, system interrupts masked, flags cleared, GPIO 2 interrupt output, GPIO 0 input, the wake-up source read and cleared; a task polls the button | the same registers; no task: a single click of the power button does nothing (double click still switches off) |
| 7 | L3B on (then the C6 module's reset in a task of its own, `start_esp_hosted_reset_task()`); USB-A 5 V off, 200 ms, on; audio power on; amplifier off; LCD power on; Grove power on; USB-C 5 V off, 200 ms, on; charging at 180 mA | the same, in the same order; the C6 module's reset on a thread of its own from step 3 (step 18) |
| 8 | — | the supply logged: source, battery, 5 V input and port voltages, the charge status pin |
| 9 | LCD power, LCD reset (100 ms low, 120 ms), touch reset (100 ms low), then the LCD's and touch panel's set-up and the backlight at 100 % | the power and the resets; the set-up at steps 13 and 14, the backlight at 15 |
| 10 | — | the bus scanned once more, everything powered |
| 11 | the card detect read; `sd_tools` mounts the card in SPI mode at `/sdcard` when present | the same settings (below); mounted even when the expander could not be read |
| 12 | `rtc.init(bus, &device, NC)` on the bus tools' device at 0x32, `initBat()`, `clearIrqFlags()`, its time repaired if needed (`repair_rtc_time_if_needed()`, not among the sources) | the same start; the registers and the time read first, the system's time set from them when they hold a date from 2026 on with neither the lost-time flag (VLF) nor the stop bit; then `initBat()`; the interrupt flags cleared but VLF, kept until the clock is set |
| 13 | (after step 9, before the SD card) `lcd_init()`: the DSI PHY's LDO, the DSI bus, the DBI command interface, the ST7102 panel with two frame buffers, its software reset, its initialisation, display on; the copies into the frame buffer counted | the same, after the clock; the end of each frame counted instead (`on_frame_buf_complete`); skipped without the expander (no power, no reset) |
| 14 | `touch_init()`: the CST3530 on the bus at 0x58, 400 kHz, mirrored in x and y, its interrupt on GPIO 1 (registered by its LVGL port) | the same, each I2C transaction given up after 100 ms (the factory firmware's wait for ever) |
| 15 | 20 ms, the backlight at 100 %, the screen cleared to black (`lcd_clear(false)`), then LVGL turned by 180° | the first frame drawn (turned by 180°) and shown, then the backlight at 100 %; no clearing (the frame buffers start black) |
| 16 | (on demand, for its USB stick, mouse or camera) the USB host library on the high-speed controller (`peripheral_map = BIT0`, level 1 interrupt) and its task, then the class driver | the same library and task, then the CDC-ACM, CP210x, CH34x, FTDI and HID drivers, then the e-board's reader on its own thread (below) |
| 17 | (after step 7, before the LCD) the audio tools' pins; `audio_system_init(bus, I2S_NUM_0, 16 kHz, 32 bits)`: the I2S channels (transmit and receive); `es8311_init(stereo, DAC)`: the transmit channel and the ES8311 through `esp_codec_dev`; `es7210_init(stereo, all microphones, TDM)`; volume 80, record gain 30; the amplifier on 500 ms later (`enable_pa_after_delay(500)`, a task); the microphones' gains | the same for the ES8311, at 24 kHz, the transmit channel alone, after the USB host; no ES7210; the amplifier switched by the sound's thread, before each sound and off after a silence (below) |
| 18 | (before `app_main()`) ESP-Hosted's constructor: the SDMMC host on slot 1 and its tasks; (after L3B on, in a task) `esp_hosted_manual_reset()`: GPIO 42 low 100 ms, high, 1200 ms; (when its Wi-Fi window opens, `wifi_module_init()`) `esp_netif_init()`, the default event loop, the station's interface, `esp_hosted_init()`, `esp_wifi_init()` with more buffers (48 dynamic receive and send, 16 static receive), station mode, its MAC read; (on demand) a scan of up to 32 access points, the country set to `CN` (channels 1–13) | the same constructor and reset (from step 3, on the `radio` thread); then the default event loop, `esp_hosted_connect_to_slave()` and both sides' versions, `esp_wifi_init()` with ESP-IDF's buffers and without the NVS, the station's and the access point's interfaces, station mode, its MAC, mDNS, SNTP (a scan, with ESP-IDF's default country, only when the application asks); waited for after step 17 (below) |
| 19 | — (it does not use Bluetooth) | on the `radio` thread after Wi-Fi's start: the module's Bluetooth controller initialised and enabled (`esp_hosted_bt_controller_init()`, `_enable()`), NimBLE's port, the Pegasus's service, NimBLE's host task and its sync with the controller; waited for and logged after step 18, the advertising started then (below) |

The amplifier is off from step 7 until the first sound (the factory firmware turns it on 500 ms
after its DAC is set up and leaves it on); the sound's thread switches it (below), and it is
switched off before the board switches off or restarts. The IMU and the sleep paths are
not used. Power off (`Power::Off`) asks the M5PM1 to cut the power, and falls back to deep sleep
if the board is still powered a second later (as it may be on USB power).

### Ethernet (#223)

After step 18 a separate task starts the P4 EMAC in RMII mode and the IP101GRI
(address 1, Espressif's `ip101` 1.1.0). The boot never waits for a cable or DHCP.
The task also runs if the C6 fails. Bluetooth and Wi-Fi setup stay on the C6.

The Ethernet DHCP client uses `ETH_DEF` with route priority 150, above the station's
100. ESP-IDF switches the default route and DNS together. The station stays joined
for fallback. Established streams reconnect through their usual retry paths.
Settings → Wi-Fi shows the wired address separately from the remembered SSID.
The phone's setup network retains its own address. mDNS announces `femtochess.local`
and browses all three interfaces.

From the repository root with `ESP_EMU` set (see “In Espressif's emulator” below):

```sh
python3 tools/esp-emu/run.py --scenario ethernet --no-radio
python3 tools/esp-emu/run.py --scenario ethernet
```

These scenarios need no SD card, e-board, BLE client or screen capture. Both check
the first frame, DHCP (10.0.3.2), HTTPS 200, SNTP and an mDNS query. The second
also joins the virtual C6 station (10.0.2.2). Its `emu-ethernet` build alone stops
and restarts the EMAC, checking the default interface address used for sign-in at each transition.
The dual run also reads back the C6 station's WPA-PSK minimum and security ordering.
Use `--wifi-auth wpa2-psk` or `--wifi-auth wpa3-sae` to test each mode separately.
Esp-emu 1.6.0 has no WPA1 access point, so this cannot test a WPA1 handshake.
Do not reuse a plain `emu` build for that run.

The `emu-ethernet` application measured 10,835,184 bytes (65.09% of its partition). ESP-IDF allocates 20 RX and
10 TX buffers of 512 bytes each in internal DMA RAM (15,360 bytes, excluding
descriptors and alignment). In esp-emu 1.6.0 the free internal DMA heap went from
219,623 to 197,531 bytes with both chips running, and from 232,867 to 185,511
bytes with the P4 alone. These differences include concurrent startup allocations.
The dual run selected 10.0.3.2 → 10.0.2.2 → 10.0.3.2. ESP-IDF logged multicast
filter removal errors during the simulated stop. The mDNS query found no bridge,
so discovery after restart remains unverified. The physical RJ45 link, 10 Mbit/s negotiation and
a long-running DHCP renewal remain unverified.

### The clock

`src/clock.rs`: the factory firmware's `rx8130_tools`, the time in UTC. `initBat()` turns the
backup supply's switch and its charging on (control register 1, bits 4 and 5), as the factory
firmware does at every boot. **One correction**, in our shim: `rx8130_tools` writes `tm_mon`
(0–11) to the month register as it is, and the weekday in BCD, where the chip counts months 1–12
and keeps the weekday as one bit a day (Epson's RX8130CE manual; the Linux driver that
`rx8130_tools` cites converts both): its calendar would give February 31 days and December 30.
The shim keeps to the chip: the register's value is the month, and the weekday is written as its
bit. A date the factory firmware wrote therefore reads one month early; a clock FemtoChess set
is right. The application's wall clock, `clock::BoardClock` (`femtochess_platform::WallClock`),
sets the clock and the system's time, and clears the lost-time flag: from the network's time
(SNTP, below, "The C6 module and the network"), at its first synchronisation and every hour after,
and by hand (Settings › Date and time). The clock keeps UTC; the time zone is the application's
(`[device] time_zone`, read in Rust: no `TZ` is set). Whether the time was set by hand is kept in
the NVS (`clock.hand` in the `femtochess` namespace) until the network's time replaces it.

### The SD card

Use a FAT32 or exFAT volume, either directly on the card or in an MBR partition.
This includes SDXC cards with 128 KiB exFAT clusters. The firmware never formats
the card. Insert it before power-on. Step 11 reports the mounted file system,
capacity and free space.

ESP-IDF 6.1.1 ships FatFs R0.16 with exFAT disabled in `ffconf.h`.
[`femtochess_fatfs`](components/femtochess_fatfs/CMakeLists.txt) enables it in
the build directory. The driver, VFS and Rust bindings share the same headers
because exFAT changes the layout of FatFs structures. The build checks that
FatFs file sizes are 64 bits. Sector addresses remain 32 bits for the SD driver.
If an incremental build still has the old bindings, touch `sdkconfig.defaults`
and rebuild to rerun ESP-IDF configuration.

After a game run in esp-emu, run `python3 tools/esp-emu/test-cards.py target/esp-emu/run/p4.bin`
from the repository root with `ESP_EMU` set or `esp-emu` on PATH. The test boots
three temporary cards, checks FAT32 and exFAT with dosfstools and exfatprogs,
and verifies that a blank card stays byte-for-byte unchanged.

`src/sdcard.rs`, as the factory firmware's `sd_tools` in SPI mode: SPI3 (its default host; CS 50,
MOSI 7, MISO 8, SCK 10), transfers of 2048 bytes at most, no
internal pull-ups; the SPI bus, then `esp_vfs_fat_sdspi_mount` at `/sdcard`, the bus
freed if it fails; never formatted (its 64 KB allocation unit only serves a format). One
difference: 32 files open at most where `sd_tools` allows 5 (the books, the opening tree, a voice,
the endgame tables, which `shakmaty-syzygy` keeps open once probed, a ROM set, a game being
written). FatFS has long file names (`CONFIG_FATFS_LFN_HEAP`) and takes UTF-8 names
(`CONFIG_FATFS_API_ENCODING_UTF_8`, as Rust's paths are). **Positioned reads work**: ESP-IDF's
FatFS VFS (v6.1, v6.1.1) implements `pread` (`vfs_fat_pread`: a seek, a read and a seek back
under the file system's lock), which std's `FileExt::read_at`, used by the endgame tables (#87),
calls.

**The card's clock is 40 MHz** where `sd_tools` limits it to 20 MHz (#48). Nothing is run beyond its
rating: 40 MHz is within the SD standard's High Speed mode (50 MHz), which ESP-IDF turns on only
when the card says it has it, and is what the P4 allows on pins that go through its GPIO matrix.
The board's traces are the unknown: the card's answer has half the time to come back. So
`sdcard::mount` reads the card's first 512 KB, each block's CRC checked by the driver, and mounts
the card again at 20 MHz after any error, with a warning in the log. The boot log gives the clock
and the speed measured ("at 40000 kHz, read at … KB/s"). From the driver's own figures (some 95 µs
between two blocks of 512 bytes, on another chip), about 1.7 MB/s at 20 MHz and 2.6 MB/s at 40 MHz
are to be expected, **not yet measured on the board**.
Not handled yet: a card inserted or removed while the board runs.

### The screen

`src/lcd.rs`, `src/display.rs` and `src/touch.rs`, over `components/m5stack_display/`, as the
factory firmware's `lcd_init()` and `touch_init()` with the values of its
`m5_corep4_component.h`:

- **The LCD**: the MIPI DSI PHY powered by the chip's LDO channel 3 at 2500 mV; the DSI bus with
  2 data lanes at 700 Mbps; the commands through the DBI interface (8-bit commands and
  parameters); the DPI panel, 480 × 480 in RGB565, its pixel clock 24 MHz from the default source
  (PLL_F240M), its timings hsync 2, back porch 40, front porch 40, vsync 4, back porch 8, front
  porch 200 (562 × 692 with the blanking: 61.7 frames a second), in burst mode with sync pulses
  (ESP-IDF v6.1's only mode, a setting since v6.1.1), two frame buffers in PSRAM; the
  ST7102's driver with M5Stack's initialisation sequence in video mode (the DPI's stream started
  before the sequence), RGB order, 16 bits a pixel, its reset by command (its reset line is the
  expander's, step 9); display on. The frame buffers start black, the backlight off.
- **Feeding the panel** (#153): Slint draws straight into the DPI driver's frame buffers. The
  driver streams one to the panel without pause; Slint draws into the other with its swapped
  buffers (`RepaintBufferType::SwappedBuffers`: only what changed since that buffer was last
  drawn, this frame's changes and the previous one's), which is then shown from the end of the
  frame being sent (`esp_lcd_panel_draw_bitmap` given the driver's own buffer copies nothing: it
  writes the cache back and points the DMA at it). Drawing into a frame of our own and copying what
  changed through the 2D DMA (`esp_lcd_dpi_panel_enable_dma2d`, ESP-IDF v6.1's and v6.1.1's form
  of `use_dma2d`) would take a third frame (450 KB more), the copy's PSRAM traffic, and would tear
  unless both frame buffers were kept as well. No tearing here: a buffer is shown only once drawn,
  and drawn only once the DMA has left it (two frame ends after the switch, `Lcd::wait_frames`;
  the application's tick, 50 ms, leaves time for three). What remains: while the DMA's interrupt
  is held off by a flash write (the NVS's game in progress, after each move; the factory firmware
  is the same), the DMA restarts late and a frame may be missed, or underrun (the driver logs it).
  `CONFIG_LCD_DSI_ISR_CACHE_SAFE` would keep it running (our callback is in IRAM for it) at the
  cost of the driver's interrupt code in IRAM.
- **Orientation**: the factory firmware turns its UI by 180° (`set_lvgl_rotation(
  LV_DISPLAY_ROTATION_180)`, LVGL turning each frame in software), over the initialisation
  sequence's own `MADCTL` (0x36 = `0b11`). Slint draws each frame turned by 180°
  (`display::UPSIDE_DOWN`), at no cost; turned, a few glyphs' pixels round differently, so the
  boot's check frame is drawn the right way up, for its checksum to be the PC's. The touches are
  turned the same way: the driver mirrors x and y (`x_max − x` on 480), then they are turned as
  LVGL turns its pointer (`479 − x`): together, the chip's own coordinates less one. If the screen
  reads upside down, `UPSIDE_DOWN` turns both the frames and the touches.
- **The touch panel**: read on a thread of its own (`touch`), every 20 ms when its interrupt says
  it has a report, and at every turn while a finger is down; until its interrupt has announced a
  finger put down, at every turn, so that it works even without it (the log says which). Its
  touches wait in a channel for the application's loop, which gives them to the window at its
  next tick. The panel tells only where its finger is now: read by the loop itself, a tap that
  began and ended within one of the loop's ticks left nothing to read, and ticks of 100 to 300 ms
  happen (Gaia's thread started with a game, the opening tree read on the card for the tutor, a
  game saved; under esp-emu, whose taps last 150 ms, a tap made during a game's start was lost,
  and a Hint tapped in the tutor's run never asked for a hint). Its first finger, as the factory
  firmware's LVGL port: pressed, moved, released (then the pointer gone, as on a touch screen),
  in the window's coordinates (the scale is 1), so that a tap, a long press and a drag reach the
  sliders and the lists. Each I2C transaction gives up after 100 ms.
- **Memory**: the two frame buffers take 900 KB of PSRAM (2 × 480 × 480 × 2 bytes, the design's
  budget); there is no frame of ours besides (without the LCD, one of 450 KB). Slint's tree of the
  screens takes 444 KB more, in PSRAM as all of Rust's heap ("Rust's heap in PSRAM first", above).

### The USB host and the e-boards

`src/usb.rs` and `components/femtochess_usb/shim.c`.

- **The USB host**, as the factory firmware installs it: the USB host library on the high-speed
  controller (`peripheral_map = BIT0`, "ESP32-P4 USB-A 2.0 host uses HS DWC/UTMI" in its source),
  its PHY set up by the library, a level 1 interrupt, and a task serving the library's events
  (`usb_host_lib_handle_events()`, every device freed when all are). Its 5 V is the expander's
  IO2, switched off and on at step 7. Differences: the task is pinned to the first core at
  priority 10 (the factory firmware's has none, at 2), above the application (5) and the reader
  (6); the class drivers' tasks at 11 (ESP-IDF's CDC example puts them just above the library's);
  `espressif/usb` 1.6.1 where the factory firmware locks 1.4.1: 1.5 and 1.6 fix two assertions on
  a device's disconnection (one seen on the ESP32-P4), which an e-board unplugged would hit
  (1.4.1 is the fallback if 1.6.1 misbehaves); the DMA buffers in internal RAM (the library's
  default: the CDC buffers are small; the factory firmware moves them to PSRAM for its camera and
  USB stick). External hubs are not supported (`CONFIG_USB_HOST_HUBS_SUPPORTED`, off by default):
  a board must be plugged straight into the USB-A socket. The other host port, the USB-C host on
  GPIO 24/25, is not used.
- **The drivers**: CDC-ACM (the USB e-board's own chip), Silicon Labs' CP210x, WCH's CH34x and
  FTDI's chips (the three open their devices through the CDC-ACM driver, with their own line and
  modem line requests, through their C functions), and HID. Espressif's `usb_host_vcp` service is
  not used: it is C++ that needs C++ exceptions (`CONFIG_COMPILER_CXX_EXCEPTIONS`, off), for what
  is a switch on the VID in `shim.c`.
- **The devices**: every device attached is logged by `shim.c` with its descriptors (address,
  speed, VID:PID, device release, class, interfaces, the current its configuration declares,
  manufacturer, product, serial number), and each HID interface the HID driver finds. The first
  device the platform's table knows is opened; a device it does not know is logged once ("not a
  known e-board").
- **The table** (`crates/platform/src/usb.rs`, each entry with its source): the USB e-board
  `04d8:000a` (CDC-ACM, 9600 8N1, DTR and RTS on, as PicoChess and Linux open it); Chessnut boards
  `2d80:8000`–`86ff` (HID, the interface of usage page 0xFF00, Chessnut's SDK); Certabo
  `10c4:ea60` (CP210x, 38400 8N1, DTR off). CH340/CH341 converters `1a86:7522`, `7523` and
  `5523` use the e-board's line. These USB IDs identify the converter. The reader probes for
  Certabo and ChessLink on CP210x and for the e-board on CH34x.
- **FTDI discovery**. The FT232 (`0403:6001`) opens at 9600 8N1 with DTR and RTS on.
  The reader sends `0x42` and waits up to one second for a complete 64-square DGT board dump.
  On timeout it switches to 38400 8N1 with DTR off and RTS on. The FT-X (`0403:6015`)
  starts at this step. Both then try ChessLink and Certabo, followed by Saitek OSA at
  1200, 9600, 4800 and 2400 baud. An unanswered round restores the original line before retrying.
- **The link** (`UsbLink`, the platform's `BoardLink`): what a device sends is copied by the
  drivers' callbacks into a message buffer (a USB transfer or a HID report each, 2 KB in all), the
  only work done in the drivers' tasks; the reader reads it, 20 ms at a time. Writes: a serial
  link's bytes (2 s at most), or a HID output report (`SET_REPORT`, the first byte its report ID,
  as hidapi takes it). The link says which board it is (`BoardLink::kind`) and, when its IDs are a
  USB-serial chip's own, which boards to probe for (`BoardLink::probe`, from the table): the
  application's reader (`femtochess_core::reader`) speaks each board's protocol
  (`femtochess-eboard-proto`: the e-board's; Certabo's, ChessLink's and Chessnut's, ported from
  PicoChess, #138), probes the uncertain ones as PicoChess does (it listens 2 s, a Certabo talks;
  then asks a ChessLink for its version, an e-board for its trademark), and sends the lights the
  application asks for (the engine's move, a board shown wrong, the hint) in the board's own way.
  The firmware has nothing to do for it: the protocols are the same code as on the PC. `UsbLink`
  logs what a board other than the e-board sends (its first 64 chunks in hexadecimal and as text,
  then a count every 10 s), until real boards have confirmed their protocols. Only a converter not
  yet identified (a CH340 that answers no probe) is said "not supported", its link held until it
  fails.
- **Reconnection**: the reader runs on its own thread (`board-reader`). At the boot it waits 2 s
  for a known board (one plugged in at the boot is enumerated about half a second after the
  host starts), then reports it lost. Whenever the link fails (unplugged: the driver's
  disconnection event; or a transfer error, after which the drivers stop reading) the device is
  closed at once, the loss reported, and the devices attached are looked at every second
  (`femtochess_core::reader`'s `RETRY`) until a known board is back. So a board plugged after the
  boot, unplugged and plugged again, or dropping by itself (the e-board did, 3 s after being
  plugged in, on Linux; possibly a Linux service probing the new serial port, which nothing does
  here) all take the same path; the application reads the board's pieces anew each time.
- **Power**: when a board is opened, the log gives the current its configuration declares and
  the M5PM1's 5 V input and 5 V port voltages with it plugged (step 8 has them before); the
  host library reports no over-current to its users (its root port's over-current shows as a
  disconnection), so a board the port cannot power shows as one that drops and comes back, or
  never enumerates (CLAUDE.md §12, point 4: measure with a USB tester).
- **The eFuse `USB_PHY_SEL`**: 1 as M5Stack ships the board (see "eFuses: never written" above).
  With 1, USB-Serial-JTAG (the console, flashing over USB) is on GPIO 26/27, the debug USB-C, and
  the full-speed controller is on GPIO 24/25, the USB-C host. On a board still at 0, the factory
  firmware programs it after a dialog (`ui_usb_phy_guard.cpp`), which may be accepted. FemtoChess
  only reads it, for the log (step 16), and never writes an eFuse. The USB-A port, on the
  high-speed controller's own PHY, does not depend on it.

### The sound

`src/audio.rs` and `components/femtochess_audio/shim.c`.

- **The codec**, as the factory firmware sets it up: I2S port 0, master, a transmit channel of 6
  DMA buffers of 256 frames (12 KB of internal RAM), standard (Philips) format, 32-bit stereo
  slots, MCLK 256 × the rate; MCLK on GPIO 2, BCLK 6, WS 4, the codec's data on 3 (the factory
  firmware's "data in" pin: its audio tools cross the data pins, `i2s_cross_data_pins`, "because
  of the board's wiring"); the ES8311 at 0x18 on the shared I2C bus (`esp_codec_dev` adds its own
  device to it, at 100 kHz, each transaction given up after 100 ms), a slave clocked by MCLK, its
  DAC alone, no PA pin, at volume 80 (`esp_codec_dev`'s curve: −10 dB), opened at the rate: the
  I2S clock set to it, the ES8311's dividers set for MCLK = 256 × the rate, its DAC started and
  unmuted. Differences: 24 kHz where the factory firmware runs at 16 kHz; no receive channel (the
  factory firmware's is for the ES7210's microphones); the DMA's buffers cleared once sent
  (`auto_clear_after_cb`), so that the codec gets silence, not the last buffers again, when
  nothing is written; the codec's identity (registers 0xFD to 0xFF) read before its driver writes
  it, and a few registers read back for the log.
- **The rate**: 24 kHz. The voices are Opus at 24 kbit/s, super-wideband (12 kHz of audio:
  their packets are hybrid and CELT of that bandwidth), and `femtochess-audio` decodes them
  straight at the speaker's rate when Opus gives it (8, 12, 16, 24 or 48 kHz): at 24 kHz nothing
  is resampled and nothing of the voices is lost, with half the samples of 48 kHz. The cues are
  rendered at it. The ES8311's driver has the coefficients of 6.144 MHz at 24 kHz.
- **The loudspeaker** (`Speaker`, the platform's `AudioOut`): the application gives the `sound`
  thread what it plays, once (an `AudioSource`: `femtochess_audio::player`'s mixer, as in the
  simulator, where cpal's callback takes from it). The thread takes 16-bit mono samples from it
  256 at a time and writes them to the codec, each sample on both channels in the top half of a
  32-bit slot (the ES8311 plays the left one), waiting while the DMA's buffers are full (64 ms of
  sound queued at most): the DMA sets the pace. The mixer plays what is handed to it in turn, but
  a cue handed over while a sentence is being said sounds over it at once, so within 64 ms. The
  application's cues are rendered once; its sentences are handed to the `voice` thread as the
  names of their clips (below), and a sentence that waits for its next clip goes out as silence.
  The thread is started when the application opens the loudspeaker (when its sounds are on at
  the start).
- **The amplifier** (AW8737A, its enable on the expander's IO3): off from step 7; switched on by
  the thread before a sound, never earlier than 500 ms after the codec's start (the factory
  firmware's delay after its DAC's set-up, against the noise of a DAC still settling) and 50 ms
  before the sound's first sample (the AW8737A's start-up time, 40 ms by its datasheet); switched
  off after 2 s without sound, the DAC sending silence all along, so that it neither hisses while
  idle nor pops (the factory firmware leaves it on once started). A sound after a silence
  therefore starts 50 ms late. The AW8737A's enable also selects its mode by the number of pulses
  it sees in a short time; it is only ever held high or low for seconds here (mode 1, as the
  factory firmware's).
- **The microphones** (the ES7210 at 0x40, #104) serve "Lend your voice" alone (`src/recorder.rs`,
  `crates/voice`), which runs in the application's place once the settings asked for it and the
  board restarted: the I2S port is then a full-duplex pair (`i2s_new_channel(&cfg, &tx, &rx)`, as
  the factory firmware), the receive channel in the same standard mode with its data on GPIO 5, and
  `esp_codec_dev`'s ES7210 driver takes MIC1 and MIC2, one in each 32-bit slot, at 30 dB (the
  factory firmware takes the four inputs as TDM, at 27 to 33 dB; by its notes MIC3 is what the
  loudspeaker plays). The two directions share BCLK and WS, so one rate for both, 24 kHz. They take
  16 KB of internal RAM: 12 for the receive DMA, 4 for their thread. Measured on 2026-12-24, a man's
  voice at 40 cm: -26 dBFS over a room, the board included, at -68 (MIC1) and -70 dBFS (MIC2), no
  tone in the silence. The two microphones hear the same; the recorder keeps MIC2.
- **Memory**: the DMA's 12 KB and the `sound` thread's 8 KB stack in internal RAM; the `voice`
  thread's 64 KB stack in PSRAM; the sounds queued in PSRAM (a sentence of the voices, about 2 s,
  is 96 KB, decoded a clip at a time). A voice is never in memory whole: its index and its
  pages' positions (a few KB), its clips read from the card as they are said.
- **Decoding the voices** (`femtochess-audio`, on the `voice` thread, #166: the application
  hands the clips' names over and goes on), measured on the PC with `opus-pure` 0.2.6 and the
  English man's voice, "Knight takes e5, check" (4 clips, 2.1 s of sound, each clip decoded from
  its Ogg page with 80 ms of pre-roll):
  42 M x86-64 instructions at 24 kHz with `opus-pure`'s x86 paths cut out and LLVM's vectorisers
  off (the code a RISC-V build compiles), 36 M with them (AVX2); 52 M at 48 kHz (24 % more).
  That is 20 M instructions a second of sound. On the P4 (RV32IMAFC, in order, 400 MHz), counting
  1.2 to 1.5 RISC-V instructions per x86 one and 0.7 to 0.9 instructions a cycle: about 0.14 to
  0.23 s a sentence (65 to 110 ms a second of sound), around #49's estimate of 100 to 200 ms; to
  be timed on the board. The application's loop no longer waits for it; the sentence starts once
  its first clip is decoded (some 50 ms) and plays while the next ones are, on the second core
  (the `voice` thread holds an engine up that long). Not counted under `qemu-riscv32`: the RISC-V
  bench is `no_std`, and `opus-pure` needs std (its tables behind `LazyLock`, `std::io`, std's
  `f32` maths).

### The C6 module and the network

`src/hosted.rs`, `src/net.rs`, `src/wifi.rs`, `src/https.rs`, `src/localnet.rs`, `src/improv.rs`
and `components/femtochess_net/shim.c`.

- **The link** (ESP-Hosted over SDIO slot 1, 4 bits, 40 MHz; CLK 43, CMD 44, D0–D3 45–48, the
  module's reset on 42; the factory firmware's queues of 8): ESP-Hosted's constructor sets up its
  side before `main` (the SDMMC host and its tasks). At step 3, `net::start` creates the shared event loop and
  initialises the network stack. The `radio` thread resets
  the module as the factory firmware does (`esp_hosted_manual_reset()`: GPIO 42 low 100 ms, high,
  1.2 s to start) and asks ESP-Hosted for the link
  (`esp_hosted_connect_to_slave()`: the module's SDIO card initialised, reset once more if it does
  not answer, `CONFIG_ESP_HOSTED_SLAVE_RESET_ONLY_IF_NECESSARY`, then its first event awaited, 20 s
  at most); the link is up when the module answers the request for its version. ESP-Hosted's
  options to restart the board when the module does not answer or the link fails are off (its
  defaults have them on; the factory firmware turns them off too): the board goes on without
  Wi-Fi. After step 17 the boot waits for the outcome until 12 s after the radio's start
  (`net::LINK_WAIT`: the reset, ESP-Hosted's own wait of some 6 s for a module that does not
  answer, Wi-Fi's start); a module that answers later is left unused until the next
  start.
- **The versions**: ESP-Hosted's here (2.13.1, built in) and the module's firmware's, which
  ESP-Hosted compares itself when the module first speaks: the same major and minor versions are
  compatible; otherwise it warns (`Version mismatch: Host [..] > Co-proc [..] ==> Upgrade
  co-proc to avoid RPC timeouts`, or the other way), and step 18 says so. The module also tells
  its chip and its firmware's project, version, ESP-IDF and build date, when its firmware knows
  the requests. The factory firmware is built with ESP-Hosted 2.12.9: if the module's firmware
  is 2.12 and requests time out, `^2.11.0` in `Cargo.toml` pinned to `=2.12.9` (and the lock
  updated) is the first thing to try.
- **Wi-Fi** (`platform::Wifi`, `src/wifi.rs`): ESP-IDF's `esp_wifi` API, forwarded to the
  module by `esp_wifi_remote`, through `esp-idf-svc`'s driver and network interfaces. The
  module's driver runs without its NVS: it keeps no network and never joins one by itself (the
  networks are the application's, `femtochess_wifi::known`, in our secrets); a network the
  module's firmware joined by itself at its start (some ESP-Hosted builds keep one) is left as the
  station starts. The station joins
  what the application's Wi-Fi service asks (the remembered networks at the boot, again when one
  drops, the one a phone chose). The station scans every channel. With a password it accepts
  WPA-Personal (WPA-PSK), WPA2 and WPA3 (SAE with both PWE methods). It prefers stronger
  security over signal strength for the same SSID. This also applies to saved networks.
  Prefer WPA2-AES or WPA3 where available. Legacy WPA/TKIP is deprecated. Without a password,
  the station still sorts by signal strength. It uses protected management frames when offered
  and gives DHCP the hostname `femtochess`. Joining waits up to
  25 s for an address; the module's reason for giving up is told as the application's failures
  (201 and 212: not found; 14, 15, 202, 204: wrong password; 210 and 211: incompatible
  Wi-Fi security; others by number). The access point for the set-up (`FemtoChess-XXXX`, WPA2-AES,
  its 8-digit password on the screen, 4 phones at most) is 192.168.4.1/24, its DHCP server giving
  the board itself as the phones' DNS (the captive page answers every name); it runs alongside
  the station (APSTA), on the station's channel while it is joined (the radio has one channel:
  the station joining a network on another channel moves the access point, and the phone on it
  reconnects), else on channel 1. Before anything starts, the access point is given a hidden name
  and a random password: the module would otherwise open it, for a moment, under its default name
  without a password. ESP-IDF's default country (`01`, policy auto) scans channels 1 to 11
  actively and 12 to 14 passively: a network on 12 or 13 is found more slowly; once joined, the
  station takes the access point's country. Power saving stays ESP-IDF's default (the modem
  sleeps between beacons), which Bluetooth LE on the same module (#51) needs.
- **HTTPS** (`platform::Http`, `src/https.rs`): ESP-IDF's HTTP client through `esp-idf-svc`, TLS
  by mbedTLS with ESP-IDF's full certificate bundle, one connection a request (closed when its body
  is dropped). Timeouts: 10 s to connect, as the PC's, and for the response's headers and each
  write; a body may be silent 90 s (Lichess's streams send something every few seconds, and the
  application's own limits are 20 s and 60 s) before its read fails, so that a connection the
  network lost frees its thread; TCP keep-alives (after 20 s, every 5 s, 3 tries) notice a dead
  connection sooner. A read takes what has come as it comes: `esp_http_client_read` fills the
  whole buffer it is given, waiting up to its timeout for the rest, so a read waits for one byte,
  then takes what is already there with the client's timeout at 0. A POST always carries its
  length (without it the client sends the body chunked). Only GET follows redirects, as ureq on
  the PC; the user agent is `FemtoChess`. Headers are never logged (the Lichess token). mbedTLS's
  memory is in PSRAM (`CONFIG_MBEDTLS_EXTERNAL_MEM_ALLOC`: its 16 KB in and 4 KB out buffers, its
  contexts and the certificates parsed, some 40 to 50 KB a session); the first request logs its
  time and the memory taken while its connection is open.
- **The local network** (`platform::LocalNetwork`, `src/localnet.rs`): TCP connections with
  std's `TcpStream` over lwIP, as on the PC; the computers' services found with Espressif's mDNS
  (a PTR query of `_femtochess-uci._tcp`, its answers' instance names, addresses, ports and TXT
  records; the address asked for when an answer did not carry it). The board announces its hostname
  `femtochess.local`. The computers advertise the UCI service. The listening sockets (the set-up page on port
  80 and the captive DNS on 53, `femtochess_wifi`; the Lichess sign-in's return page on 8645) are
  std's, opened by the application: lwIP has 16 sockets (`CONFIG_LWIP_MAX_SOCKETS`, 10 by
  default).
- **The network's time**: lwIP's SNTP (`0.pool.ntp.org`, through `esp-idf-svc`), started at step
  18, asked again when either interface gets an address; each synchronisation (then every hour)
  sets the system's time, and the application's loop sets the clock chip from it
  (`clock::BoardClock::set_from_network`, which also clears its lost-time flag): `clock: set from
  the network's time, …`. The games are dated from then on, and after a power cut by the clock chip.
- **Improv Serial on the USB console** (`src/improv.rs`, `femtochess_wifi::improv`): right after
  flashing, the installer's page offers to set Wi-Fi up over the same cable. ESP-IDF's
  USB-Serial-JTAG driver is installed at the start for the console's input, and the console's
  output goes through it too (a log line still never blocks without a computer reading: the
  driver drops what it cannot send after 50 ms). The `improv` thread reads the console and
  answers the board's state and its firmware at once (`FemtoChess`, its version, `ESP32-P4`),
  from the boot on; the application's loop hands it the installer's requests (join a network,
  scan) for the Wi-Fi service, and the service's news back (joined, failed, the networks).
  Packets are written whole, each after a newline, without the console's `\n` to `\r\n`
  translation. Without Wi-Fi, a request to join fails at once ("unable to connect"). It takes
  3 KB of IRAM (the ring buffer's interrupt-safe functions, which the driver needs) and its
  thread's 8 KB of stack.
- **Bluetooth LE** goes over the same link (below, "Bluetooth LE"); Wi-Fi's power saving is kept
  for the coexistence.
- **The module's firmware from the card** (`firmware/c6-hosted.bin`): not done. It would be
  ESP-Hosted's OTA over the same link, after step 18: the image's header and version read and
  compared with the module's, then `esp_hosted_slave_ota_begin()`, `esp_hosted_slave_ota_write()`
  in parts read from the card (1 to 4 KB), `esp_hosted_slave_ota_end()`,
  `esp_hosted_slave_ota_activate()`, the module reset, and the link brought up again (ESP-Hosted's
  `host_performs_slave_ota` example does this from a partition or over HTTP). An image ESP-Hosted
  does not accept leaves the module's running firmware as it was.
- **Memory**: static, 5.6 KB more of internal RAM (lwIP's DNS table 1.2 KB, its sockets and ARP
  table, mDNS's packet buffer 1.5 KB, the Wi-Fi's OS functions 0.5 KB). At run time (estimates,
  to be read on the board): the tasks' stacks in internal RAM, lwIP's 3 KB, the event loop's
  6 KB, mDNS's 4 KB, `radio`'s 12 KB until it ends; the
  services' 16 KB each, three always there (Wi-Fi, Lichess, the computers), four more during an
  online game (the events' and the game's streams and their readers), the set-up page's clients
  for a moment; ESP-Hosted's tasks were there before (its constructor). Some 60 KB of internal
  RAM without a game online, 125 KB with one. In PSRAM: mbedTLS (40 to 50 KB a session, two or
  three at once in an online game), lwIP's buffers (`CONFIG_SPIRAM_TRY_ALLOCATE_WIFI_LWIP`),
  ESP-Hosted's (`CONFIG_ESP_HOSTED_MEMPOOL_PREFER_SPIRAM`), the HTTP client's (4 and 2 KB).
  To estimate the network's memory use, enable `stack-report` and compare the `network:`
  and `bring-up` reports. Other tasks run during step 18, so the difference is approximate.
  Check the first HTTPS request's log entry and each service's stack high-water mark before
  reducing the 16 KB default (`CONFIG_PTHREAD_TASK_STACK_SIZE_DEFAULT`).

### Bluetooth LE

`src/ble.rs` and `components/femtochess_ble/shim.c`.

- **The link**: Bluetooth LE goes over the C6 module's link (step 18). The host stack runs on the
  P4: ESP-IDF's NimBLE, without a controller (the P4 has none: `CONFIG_BT_CONTROLLER_DISABLED`,
  NimBLE's UART transport off); the controller is the module's. ESP-Hosted carries the HCI packets
  between them over the same SDIO bus as Wi-Fi, each with its header (its "Hosted HCI", VHCI:
  `CONFIG_ESP_HOSTED_ENABLE_BT_NIMBLE`, ESP-Hosted's `vhci_drv.c` being NimBLE's transport). Once
  the link is up and Wi-Fi started, the `radio` thread asks the module to initialise and to enable
  its controller (`esp_hosted_bt_controller_init()`, `esp_hosted_bt_controller_enable()`: since
  ESP-Hosted 2.5.2 the module starts with it off), starts NimBLE's port, registers the Pegasus's
  service, starts NimBLE's host task, and waits up to 5 s for NimBLE's sync with the controller (a
  dozen HCI commands: its reset, its features, its buffers); then reads our address and the
  controller's version (HCI's Read Local Version Information) for the log. The order is that of
  ESP-Hosted's own example for a P4 with a C6, `host_nimble_bleprph_host_only_vhci`. Wi-Fi and
  Bluetooth LE share the module's one radio: the module's firmware arbitrates (its coexistence); the
  host keeps Wi-Fi's modem sleep (ESP-IDF's default), which the coexistence needs.
- **The module's firmware**: whether M5Stack's has Bluetooth is not known. ESP-Hosted logs what
  the module's firmware offers when it starts (`transport: Features supported are: * WLAN, - HCI
  over SDIO, - BLE only` when it has Bluetooth over SDIO). Without Bluetooth, the request to
  initialise the controller fails, step 19 says so and the boot goes on without it; the fix is the
  module's firmware, ESP-Hosted's slave built for the C6 with its defaults (Bluetooth on, its HCI
  over the transport, `CONFIG_BT_LE_HCI_INTERFACE_USE_RAM`), flashed as "The module's firmware
  from the card" above would.
- **esp-idf-sys's bindings**: they include the controller's header, `esp_bt.h`, whenever
  `CONFIG_BT_ENABLED` is set, and ESP-IDF (v6.1, v6.1.1) has none for the ESP32-P4.
  `components/femtochess_ble/bindgen/esp_bt.h` is an empty one in its stead, seen by the bindings'
  compilation only; ESP-IDF's own sources include `esp_bt.h` only with a controller.
- **Why not `esp32-nimble`** (crates.io, 0.14): its `BLEDevice::init()` calls the controller's own
  functions (`esp_bt_controller_mem_release()`; `esp_ble_tx_power_set()` for its power levels),
  declared in that `esp_bt.h`; it never starts the module's controller (ESP-Hosted's requests); it
  waits for NimBLE's sync for ever, which would hang the boot with a module without Bluetooth; and
  it initialises the NVS itself, erasing it on some errors, where the game in progress and the
  secrets are. `esp-idf-svc`'s own NimBLE wrapper is left out of its builds for the ESP32-P4 (it
  needs the chip's modem). The shim calls NimBLE's C API directly, its GATT table a C structure.
- **The Pegasus emulation** (`Uart`, the platform's `BleUart`): the Nordic UART service
  (`6e400001-…`, `femtochess_eboard_proto::pegasus`), a characteristic the phone writes (`…0002`,
  with or without a response) and one we notify (`…0003`), advertised as `PCS-REVII-081500` (the
  name DGTCentaurMods' emulator uses, with which DGT's app connected to the simulator on iOS),
  connectable, every 100 to 150 ms: the flags and the service's UUID in the advertisement, the name
  in the scan response (both do not fit in its 31 bytes; phones scan actively and see both); the
  GAP device name is the same. A phone is connected, for the application, once it subscribed to the
  notifications (as with the simulator's BlueZ peripheral); what it writes comes to `poll()`, and
  `notify()` sends a message in notifications of the connection's MTU less 3 bytes (20 until the
  phone exchanges a larger MTU; NimBLE offers 256), waiting up to half a second for a buffer when
  NimBLE has none. The advertising stops while a phone is connected (one at a time) and starts
  again at its disconnection, and after NimBLE resynchronises with the controller. No pairing is
  needed: the characteristics ask for no encryption; a phone that asks to pair gets "Just Works"
  without bonding (nothing kept).
- **The e-boards over Bluetooth LE** (`Boards`, `BleLink`; #138): while no board is on the USB-A
  port, the e-board's reader looks for one over Bluetooth, once Bluetooth LE is up: an active scan
  of 3 s every 10 s (50 ms every 100 ms, the radio shared with Wi-Fi and the advertising), for an
  advertised name holding `Chessnut` (PicoChess's rule; Chessnut's boards advertise "Chessnut Air"
  and the like). The first found is connected (NimBLE gives up after 8 s), the MTU exchanged
  (Chessnut asks for a large one: its position's message, 38 bytes, does not fit in 20), its
  characteristics found among all its services, and the notifications of its position
  (`1b7e8262-…`) and of its replies (`1b7e8273-…`: the battery, the model; PicoChess subscribes to
  the position's only) turned on, each by writing its client configuration right after its value
  (the value's handle + 1, as PicoChess does). The link is then a `BoardLink` of kind Chessnut,
  read with the same protocol as over USB (`femtochess-eboard-proto`'s `chessnut`): its messages
  written to `1b7e8272-…` with a response (as PicoChess writes them), a message longer than the MTU
  as a long write. After 3 s the reader asks for the model with one Bluetooth write
  (`41 01 15 31 01 00`) and repeats it every 3 s until the board answers. The parser joins
  notifications cut in two.
  The board's first 64 notifications are logged in hexadecimal, as a USB board's first chunks. A
  disconnection (the board switched off, out of range) is the link's loss: the reader looks for a
  board again, the USB port first. A board connected to its own app does not advertise, and is not
  found. The names and the UUIDs come from PicoChess (`eboard/chessnut/protocol.py`) and Chessnut's
  description of its boards' Bluetooth interface (github.com/chessnutech/Chessnut_eBoards).
- **Both roles at once**: NimBLE and the C6's controller are multi-role, so the Pegasus emulation
  advertises and serves a phone while the board is connected as a central's: a phone app (DGT's,
  through the emulation) can play on a Chessnut board. NimBLE keeps two connections
  (`CONFIG_BT_NIMBLE_MAX_CONNECTIONS`); the module's controller has its own limit (3 by ESP-IDF's
  default for the C6).
- **Other boards over Bluetooth** (not done): the Pegasus as a board would need a central to the
  same Nordic UART service, the developer key sent first, the USB e-board's protocol in the
  Pegasus's framing and its occupancy-only dump (a codec of the Pegasus's own, the occupancy-only
  game of `crates/core`'s `sentio`, the promotion piece asked on the screen). Square Off would need
  its service's UUIDs and its protocol (none in PicoChess), the occupancy-only game, and the
  engine's moves sent for its arm to play. Millennium's ChessLink module over Bluetooth would need
  only its UUIDs (PicoChess has a Bluetooth transport for it): its codec is the USB one.
- **Memory**: static, 1.7 KB more of internal RAM and 0.5 KB of IRAM (NimBLE's code is in flash,
  `CONFIG_BT_NIMBLE_LOW_SPEED_MODE`). At run time: NimBLE's pools and buffers in PSRAM
  (`CONFIG_BT_NIMBLE_MEM_ALLOC_MODE_EXTERNAL`: its mbufs, 12 of 256 bytes and 24 of 320, its HCI
  event and ACL buffers, its connections, some 30 KB), its host task's 6 KB of stack, its queues and
  our interface's two message buffers (2 KB each) in internal RAM: some 12 KB. Step 19's line says
  how much each heap gave up meanwhile (roughly: other threads allocate too), and the `bluetooth:`
  report after it the stacks (`nimble_host` among the tasks).

### Bring-up checklist

Flash (`cargo run --release` or `espflash flash --monitor …`, above) and read the log. Each step
logs `bring-up n/19 …`, `FAILED` or `skipped`; M5Stack's drivers and tools log their own lines in
between (`M5PM1`, `M5IOE1`, `i2c_bus_tools`, `i2c_bus` tags: addresses found and tried, versions,
each pin set and read back).

1. **I2C bus**: the addresses found, `0x32 0x6E 0x6F` and more (the others once their rails are
   up, step 10). `FAILED` or `nothing`: the bus itself; check SDA 11 and SCL 9, the pull-ups, a
   chip holding a line low.
2. **I/O expander M5IOE1**: its UID and firmware letter (`'A'` at 0x6F–0x76). `FAILED` with
   "rule violation"/I2C errors: its address and revision (the driver's log lists the addresses it
   tried); without it, steps 3, 7 and 9 are skipped and the card is mounted blind.
3. **Expander's first settings**: a failure names the pin; the driver reads each setting back.
4. **Power management M5PM1**: id, model, hardware, firmware; watchdog and LED off. `FAILED`: it
   answers at 0x6E only after a wake-up; the driver retries after 800 ms and at 400 kHz.
5. **I2C bus scanned again**.
6. **M5PM1 interrupts** and what woke it ("power button", "5 V input plugged", or "first
   power-on").
7. **Rails**: then the USB-A port has 5 V (the e-board's port, #47), the LCD, audio and Grove
   rails are on, the amplifier off. A failure names the rail.
8. **Supply**: on USB, "from the 5 V input" and about 5000 mV; the battery's voltage if one is
   connected. The charge status pin's meaning is to be found (the factory firmware never reads
   it).
9. **LCD and touch panel**: the reset pulses done; the screen stays dark until step 15.
10. **I2C bus, rails up**: `0x18` (ES8311), `0x40` (ES7210), `0x58` (touch), `0x6A` (IMU) should be
    there now.
11. **SD card**: "none in the slot", or its name, size, clock and free space. If the card
    times out, returns an invalid response or reports a CRC error during initialization, the
    firmware retries after 200 ms and then 500 ms. Other errors return immediately.
    `FAILED` with a card in: `ESP_ERR_TIMEOUT` or `0x107` (no answer: its power, the L3B rail of step 3, or its
    pins). For `ESP_FAIL` with FatFs error 13 (`FR_NO_FILESYSTEM`), inspect the partition
    table and check the FAT32 or exFAT volume on a PC before changing it.
    Then the application's log says what it found on the card (preferences, openings,
    books, voices, ROMs, endgame tables, the engine built).
12. **Clock RX8130CE**: the date in its registers and what was done with it: "the system's time
    set from it" (the games are then dated), "it LOST its time (VLF set)", "STOPPED", or "never
    set (before 2026)"; then its flags, control register and backup control register before and
    after `initBat()` (bits 4 and 5 set after). `FAILED` with `ESP_ERR_NOT_FOUND`: no chip at
    0x32 in the scans of steps 1 and 5. A month off by one: a date the factory firmware wrote
    (see the clock, above).
13. **LCD ST7102 (MIPI-DSI)**: 480×480 RGB565, 2 lanes at 700 Mbps, 24 MHz, 61.7 frames a
    second, LDO 3 at 2500 mV, and the two frame buffers' addresses; the driver logs `st7102:
    version: 1.0.0`. `FAILED` names the step and what to suspect: the LDO (channel 3 taken, or
    not this chip revision), the DSI bus (the PHY's PLL, the lane rate), the DPI panel (900 KB of
    DMA-capable PSRAM, the DMA channel, the pixel clock). The commands over DSI are not
    acknowledged: a dead link mostly passes here, and shows at step 15. `skipped`: no expander
    (step 2), so neither power nor reset.
14. **Touch panel CST3530**: the driver's lines (`CST3XX`: channels, resolution, 480 × 480
    expected, project, chip and firmware ids) and the interrupt line's level, "high (idle)".
    `first complete report` marks the first successful read, even with no finger down.
    On a bus error, `CST3XX` logs the address, TX or RX, register and SDA/SCL levels sampled
    after the transfer. Register `0xD0070000` selects a report and `0xD00002AB` acknowledges
    it. A NACK gets one retry, starting a failed read again at the first byte. Setup also
    retries a timeout once. During play a timeout or an exhausted retry leaves the finger
    and pending interrupt unchanged until the next poll (every 20 ms). The reader logs
    consecutive failures at powers of two and reports recovery. Run the fault tests from
    `boards/corep4x` with `cc -std=c11 tests/touch.c -o /tmp/test-touch && /tmp/test-touch`.
    `FAILED` at "its driver" with an I2C error: the chip does not answer at 0x58 (the line says
    whether 0x58 answered step 10's scan): its power (L3B, step 3), its reset (step 9). Then, at
    the first touch, "its interrupt works (GPIO 1)", or "a finger found without the interrupt":
    GPIO 1 is not seen (its pull-up, the pin), and the panel is read at every tick, which works.
15. **Backlight**: "the first frame drawn and shown in … (N frames sent since the LCD's start);
    backlight on": the screen lights with the FemtoChess knight, the right way up. The
    stages follow in the language of the preferences (tables, engine, openings, ROMs). The
    counter tracks all supported sets, including missing ones. The first live view replaces it.
    `ROM scan` logs the duration, cache hits and sets checked. A single FatFs directory walk
    reads sizes and timestamps. Each valid set contributes a 32-byte key to
    `engines/retro/femtochess.idx`. Its inputs include the set name and expected chip hashes.
    Only a changed index is written. Losing it or using a read-only card still allows play.
    The menu can be stale if a same-size replacement falls within FAT's two-second timestamp
    resolution. Starting a machine always verifies the actual bytes against the catalogue.
    With 423 archives on one CoreP4X, a full SHA-256 scan took 31.76 s. Two USB resets
    with the index took 280 and 279 ms for the scan. The game started 17.48 and 17.45 s
    after reset, down from 49.42 and 49.41 s on the same board and card before the change.
    All runs offered the same 425 programs, including Turochamp and MicroChess.
    Before it, the check: "the start screen … drawn in …,
    checksum …", to compare with the PC's (`cargo run --release -p femtochess-ui --example
    start_screen`): a different checksum is the drawing (Slint's build, the fonts), not the LCD.
    What else to suspect:
    - "the panel did not take it … (0 frames sent …)": the DPI's DMA does not run (the panel's
      set-up, the DPI clock).
    - Dark: the backlight (the expander's PWM on IO9, step 2), or the panel not lit (its power and
      reset, step 9; its initialisation sequence; `init_in_command_mode`, which the driver's
      README suggests when the panel stays dark).
    - Black, white or noise, the backlight on: the lanes or the lane rate (700 Mbps), the
      pixel clock.
    - Stripes, the image shifted, rolling or torn: the porches and sync widths, the pixel clock.
    - Red and blue swapped: the RGB order (`LCD_COLOR_SPACE`, the sequence's `MADCTL`).
    - Upside down or mirrored: `display::UPSIDE_DOWN` (the frames and the touches together), the
      sequence's `MADCTL` (0x36, `0b11`).
    - "can't fetch data from external memory fast enough, underrun happens" (a blue screen):
      PSRAM's bandwidth, with an engine at work.
    - Touches in the wrong place (mirrored, or at the opposite corner): the touches' turn
      (`touch.rs`) against the frames'.

    ESP-IDF's `esp_lcd_dpi_panel_set_pattern` (colour bars from the DSI host, without the frame
    buffers) tells the link from the frame buffers.
16. **USB host (USB-A port)**: "the high-speed controller and its PHY; drivers CDC-ACM, CP210x,
    CH34x, FTDI, HID; the port's 5 V on (step 7); 7 known e-boards; eFuse USB_PHY_SEL 0 or 1"
    (which socket USB-Serial-JTAG is on; not this port's concern). `FAILED` names the stage: the
    USB host library on the high-speed controller (its PHY, its interrupt), or the CDC-ACM driver;
    then the e-board is left out (no link: the board is lost from the start) and the boot goes on.
    "no HID": Chessnut boards are not seen, the rest works. "the port's 5 V NOT switched on": step
    7's USB-A rail failed, a bus-powered board stays dark.

    Then, the e-board (`femtochess_usb` and `e-board` lines, then the application's `board`
    lines). The USB e-board plugged, at the boot or later:
    - `attached: address 1, full speed, 04d8:000a (device …), class 02/00/00, 2 interface(s), … mA,
      "…" "…", serial "…"`: the device's own descriptors, its strings as it reports them;
    - `e-board: USB e-board opened: … declares … mA; CDC-ACM: line 9600 8N1 done, DTR on, RTS on
      done, read back 9600 8N1` (a line request "not supported by its driver" means the device
      has no line coding: harmless for a native CDC-ACM board);
    - `e-board: the supply with it plugged: 5 V input … mV, 5 V port … mV …`: against step 8's,
      the drop the board's current causes;
    - `board: connected, "…"` (its trademark) and `board: its pieces rnbqkbnr/pppppppp/8/8/…`:
      the first board dump, its eighth rank first; the screen shows the board.

    Unplugged: `e-board: USB e-board unplugged`, `board lost: board disconnected`, then
    `detached: address 1, 04d8:000a` when the devices are next looked at; plugged again: a new
    `attached` line (another address), the board opened again, `board: connected`. The drop seen
    on Linux 3 s after plugging, if it happens here, looks the same within a few seconds.

    The other boards (`crates/platform/src/usb.rs`), each opened, then read with its protocol;
    what it sends first is logged (`e-board: … sent … bytes: … |…|`), to compare with what
    PicoChess's code expects:
    - **Chessnut** (`2d80:80xx`–`86xx`): `HID interface n of address …` for each of its HID
      interfaces, `e-board: Chessnut board opened: … HID interface n (subclass 0, protocol 0),
      report descriptor … bytes, usage page 0xff00`; an interface of another page is logged and
      left. The reader logs the HID output report IDs and asks for real-time reporting
      (`21 01 00`). Report `43` selects Move lights. Other boards use regular lights (`0a`).
      This avoids the Bluetooth model query that the Air rejects over USB. Look for `sent`
      lines of `01 24 …` (its position), then `board: connected, "Chessnut board"` and the
      pieces. A board supporting battery queries is polled every 3 s (`2a 02 …` on an Air).
      The engine's move lights its two fields. If "no HID interface of usage page 0xff00
      announced yet" persists, check the interface lines for the usage pages the driver found.
    - **Certabo** (`10c4:ea60`, a CP210x): `CP210x: line 38400 8N1 done, DTR off, RTS on done,
      read back 38400 8N1`, `the reader probes for Certabo board, then Millennium ChessLink`, then
      its text lines (`:… \r\n`, readable in the log's text column), `board: probe: Certabo board
      answers`, `board: connected, "Certabo board: calibrating, …"`: the board's lights show the
      starting position's four ranks (and d3, d6); set the pieces up (the extra queens on d3 and
      d6 if you have them): `board: Certabo: calibrated, 32 pieces known` (34 with the queens),
      `board: connected, "Certabo board"`, then the pieces once the plain starting position
      stands. A board that acknowledges lights with `L` has single lights, with `D` RGB ones;
      until it has said, each lights' command goes both ways, 0.4 s apart. A board of 8 numbers
      a line senses occupancy only (`Certabo-compatible board without piece recognition`).
    - **DGT via FT232** (`0403:6001`). Look for `FTDI: line 9600 8N1 done`, then
      `board: probe: e-board answers at 9600 baud`, `board: connected` and `board: its pieces`.
    - **Millennium ChessLink** (`0403:6001` or `0403:6015`, FTDI). At 38400 8N1 with
      DTR off and RTS on, the module says nothing until asked. After 2 s of listening
      the reader sends `V` (`d6 b5 b6`, odd parity). The board answers
      `v…` (`board: probe: Millennium ChessLink answers`), then `board: connected, "Millennium
      ChessLink 01.10"` (its version), its settings read back (`setting 01 is 30`: a scan every
      100 ms), the pieces. Its 81 lights blink around the engine's move's fields.
    - **A CH340/CH341 converter** (`1a86:…`): opened at 9600 8N1, probed as an e-board (its
      trademark asked for); one that never answers: `board lost: no answer as e-board yet`.
    - **Another device**: `e-board: vvvv:pppp "…" "…" at address …: not a known e-board`, and at
      the boot the screen's "the USB device vvvv:pppp is not a known e-board": add its IDs to the
      table, with its transport and settings.

    What to suspect when the board is not seen:
    - No `attached` line: the 5 V (step 7, and the board's own lights if it has any), the cable,
      the PHY (step 16); ESP-IDF's USB tags (`ENUM`, `HUB`, `USBH`) log the enumeration's errors
      (`ENUM: … FAILED`: its descriptors unread: the cable, the power, a slow device).
    - A hub: `External Hubs support disabled, Hub device was not initialized`: plug the board
      straight into the USB-A socket.
    - `attached` but `could not be opened`: the driver's lines (`cdc_acm`: "Could not open
      required interface as CDC": its descriptors are not CDC-ACM at interface 0).
    - Opened, but no `board: connected`: it did not answer the trademark request: its line
      (DTR, RTS, the speed), its firmware.
    - Lost and back again and again: its power (the supply line with it plugged; a 5 V input
      well under 4.75 V), the cable; measure the port with a USB tester (CLAUDE.md §12, point 4).
    - A reset or an assertion of the USB stack on unplugging: the library's version (1.6.1; the
      factory firmware's 1.4.1 to compare).
17. **Sound (ES8311, I2S)**: "ES8311 at 0x18, chip 0x83 0x11 version …; I2S 0 at 24000 Hz, 32-bit
    stereo slots (Philips), MCLK 6.144 MHz (256 ×), BCLK 1.536 MHz, pins MCLK 2, BCLK 6, WS 4,
    data 3; DMA 6 × 256 frames (64 ms); volume 80; registers 01=3F 02=00 05=00 09=10 0D=01 12=00
    13=10 31=00 32=B2; the amplifier off until the first sound". Those registers are what the
    ES8311's driver writes: MCLK as its clock and every clock on (01), no pre-divider nor
    multiplier (02) nor DAC divider (05) for 6.144 MHz at 24 kHz, 32-bit I2S input (09), powered
    up (0D), DAC on (12), output driver on (13), not muted (31), the volume (32: −6.4 dB, the
    driver's −10 dB less its default board gain of −3.6 dB). Before it, `esp_codec_dev`'s own
    lines: `ES8311: Work in Slave mode`, `I2S_IF: STD: TX, data_bit: 32, slot_bit: 32, … slot_mode:
    STEREO`, `I2S_IF: STD: TX, sample_rate_hz: 24000, mclk_multiple: 256`, `Adev_Codec: Open codec
    device OK`.
    - `FAILED` at "the codec's identity": nothing answers at 0x18 (the line says whether 0x18
      answered step 10's scan): the audio chips' power (the expander's IO1, step 7), the L3B rail
      (step 3). Another chip id than 0x83 0x11: another chip at 0x18.
    - `FAILED` at an I2S step: the pins (GPIO 2 to 6 taken by another driver), port 0 taken, or
      no internal RAM for the DMA (12 KB).
    - `skipped` without the expander: the audio chips would have no power.

    Then what to hear. A normal boot is silent; the first sound is the application's (a game's
    cue or a move said, when the sounds are on), with `sound: the amplifier switched on for the
    first sound, … ms after the codec's start` (500 ms at least), and `sound: the amplifier
    switched off after 2 s of silence` after it. Built with the test sound (`cargo build
    --release --features test-sound`), `sound: the test sound queued (an A, 440 Hz, 600 ms)` at
    the boot, and about half a second after step 17 an A for 600 ms: a tuner app on a phone should
    read A4 (440 Hz). What to suspect:
    - Nothing, though the amplifier's line says it switched on: the amplifier (its enable is the
      expander's IO3; the 5 V it runs from), the loudspeaker's connector; MCLK (GPIO 2: without
      it the ES8311 answers on I2C but its DAC does not run); the codec's data (GPIO 3; the
      factory firmware's crossed pins: GPIO 5 is the ES7210's); BCLK and WS (GPIO 6 and 4).
    - "the amplifier could not be switched on": the expander's error names the cause.
    - Another note than A4: another rate than 24 kHz reaches the DAC (D4, 293 Hz: 16 kHz; A5:
      48 kHz): MCLK's multiple (256), the registers 02 and 05 against the values above.
    - Noise or distortion: the slots' width against the codec's word length (09 = 10: 32 bits),
      the format (Philips); too loud and clipping: the volume (80).
    - Clicks or gaps within a sound: the thread starved (it is at priority 7) or the I2S
      interrupt held off while the flash is written (the game kept in the NVS after each move):
      more DMA buffers, or `CONFIG_I2S_ISR_IRAM_SAFE`.
    - A pop as the amplifier switches on or off: longer delays (`AMPLIFIER_START`, `DAC_SETTLE`
      in `src/audio.rs`).
    - A hiss that never stops: the amplifier was not switched off (its line).

18. **C6 module and Wi-Fi (ESP-Hosted, SDIO slot 1)**: logged after step 17 (the module was
    brought up meanwhile, from step 3 on; ESP-Hosted's own lines come in between, tags `H_API`,
    `transport`, `sdio_wrapper`, `H_SDIO_DRV`, `rpc_*`): "reset on GPIO 42, the link up 2.1 s
    after; ESP-Hosted 2.13.1 here, 2.x.y on the module (esp32c6 (chip id 13), "…" …, ESP-IDF …,
    built …): compatible (the same major and minor versions); Wi-Fi started, station MAC
    xx:xx:…; a scan: N access points, the strongest at −NN dBm on channel C; mDNS, SNTP; N s in
    all". Then `network:` lines: the heap and every task's stack (ESP-Hosted's `sdio_*`, lwIP's
    `tiT`, `sys_evt`, `mdns`). What to suspect:
    - `FAILED: no answer from the module … after its reset on GPIO 42`, with ESP-IDF's
      `sdmmc_init_ocr: send_op_cond (1) returned 0x107` and ESP-Hosted's `card init failed` (then
      `card init failed even after slave reset`): the module is not there or not powered (it is
      fitted on the CoreP4X's SDIO connector; the L3B rail, step 3), its reset line (GPIO 42: the
      factory firmware's `esp_hosted_manual_reset()`, low 100 ms then high), the SDIO lines (CLK
      43, CMD 44, D0–D3 45–48, and the external pull-ups SDIO needs on CMD and D0–D3, 51 kΩ by
      ESP-Hosted's `docs/sdio.md`: the factory firmware sets no internal pull-up either, so the
      boards must have them; a bent pin, a module badly seated), the clock (40 MHz:
      `CONFIG_ESP_HOSTED_SDIO_CLOCK_FREQ_KHZ` at 20000 to try a slower one).
    - The card initialised (`Card init success`), then `Not able to connect with ESP-Hosted slave
      device` every 10 s, and `not up 12 s after its start`: the module answers SDIO but its
      firmware does not speak ESP-Hosted's SDIO protocol (another firmware, or ESP-Hosted's in SPI
      or UART mode), or not in the host's mode (`SDIO mode mismatch`: the host is in streaming
      mode, which takes a module in either).
    - `Identified slave [..] != Expected [esp32c6]` and a restart: another module than the C6
      (`CONFIG_SLAVE_IDF_TARGET_*`).
    - `MISMATCH` in the versions (ESP-Hosted's `Version mismatch` warning): it may still work; if
      requests time out (`rpc_core`: `Response not received`), the host's ESP-Hosted pinned to the
      factory firmware's 2.12.9 (`Cargo.toml`), or the module's firmware updated (not done by this
      firmware: see "The C6 module and the network").
    - `the link is up …, but the module's Wi-Fi did not start`: the module's firmware without
      Wi-Fi, or requests the module does not know (the versions).
    - `a scan: NOTHING in range`: the antenna (the module's own, on its edge: the case or a metal
      surface over it), or the module's radio; `a scan FAILED`: the module busy (it is tried three
      times).
    - `NO mDNS` / `NO SNTP`: the computers of the network are not found / the clock is not set;
      the rest works.

    Then, in the application's log, Wi-Fi (`wifi:` lines, and the Wi-Fi service's): with a
    network remembered, `wifi: joined "…" on channel C`, `wifi: address 192.168.…`, then `clock:
    set from the network's time, …` within a few seconds (the clock chip and the games' dates).
    Without one, Settings › Wi-Fi opens the board's network: `wifi: the board's network
    "FemtoChess-XXXX" on channel C, at 192.168.4.1`; a phone that joins it (`wifi: a phone joined
    the board's network`, `wifi: a phone got 192.168.4.2 …`) should open the set-up page by
    itself (else `http://192.168.4.1/`), list the networks, and join the chosen one. What to
    suspect:
    - The board's network not seen by the phone: the access point's start (`the access point's
      start was not reported`), the channel (12 or 13 are not used by the access point; a phone
      that only sees 5 GHz).
    - The phone joins but no page: the captive DNS (port 53) or the page (port 80) did not open
      (the Wi-Fi service's `wifi: no page` line), or the phone keeps its mobile data (open
      `http://192.168.4.1/`).
    - Joining fails with "wrong password" (reasons 14, 15, 202, 204) though it is right: a
      WPA3-only network (SAE), or protected management frames required; "not found" (201): the
      network on channel 12 or 13 (scanned passively until a network gives the country), hidden,
      or out of range; incompatible Wi-Fi security (210, 211): check for WEP or Enterprise authentication.
    - `address` never comes after `joined` ("no address"): the network's DHCP server.
    - The phone dropped from the board's network as the board joins: the network is on another
      channel and the radio has one: the access point follows the station (expected; the page
      shows the result when the phone comes back).
    - HTTPS (the Lichess sign-in, a game): `https: the first request (lichess.org): 200 in …;
      while its connection is open, internal RAM … KB less, PSRAM … KB less`; an error naming the
      host and `ESP_ERR_HTTP_CONNECT` or an mbedTLS code (`esp-tls`, `esp-x509-crt-bundle` lines):
      the network's DNS, the certificate bundle (`CONFIG_MBEDTLS_CERTIFICATE_BUNDLE_DEFAULT_FULL`;
      certificates' dates are not checked, `CONFIG_MBEDTLS_HAVE_TIME_DATE` off, so the clock does
      not matter), TLS 1.2 (1.3 is off), PSRAM for mbedTLS.
    - A computer of the network not found: mDNS (multicast blocked by the network: "client
      isolation" on guest networks), the bridge's announcement (`_femtochess-uci._tcp`).
    - Improv (the installer's "Connect to Wi-Fi" right after flashing): `improv: Improv Serial on
      the USB console …` at the start; the installer then says the board is ready, and its
      networks list comes from a scan. Not offered by the installer: the console's driver
      (`improv: no USB-Serial-JTAG driver`), the debug USB-C socket (USB-Serial-JTAG is on it with
      `USB_PHY_SEL` = 1).
19. **Bluetooth LE (NimBLE over ESP-Hosted's HCI)**: logged after step 18 (the module's start told
    its features before, among ESP-Hosted's lines: `transport: Features supported are: * WLAN, -
    HCI over SDIO, - BLE only`; and `vhci_drv: Host BT Support: Enabled`): "the module's controller
    started, NimBLE in sync 0.2 s after; our address xx:xx:xx:xx:xx:xx (public); the controller:
    Bluetooth 5.x (HCI n, revision 0x…; LMP n, subversion 0x…), Espressif; MTU 256 preferred;
    advertising as "PCS-REVII-081500" (the Pegasus emulation, the Nordic UART service); Bluetooth
    boards: Chessnut board, looked for 3 s every 10 s while no board is connected; about N KB of
    internal RAM and N KB of PSRAM taken; N s in all"; then the `bluetooth:` heap and stacks
    (`nimble_host` among the tasks) and `capabilities: … ble: true`. What to suspect:
    - `skipped (no link to the C6 module (step 18))`, or `(the C6 module not up in time (step
      18))`: step 18's link.
    - `FAILED: the module's controller did not start (ESP-Hosted's request to initialise it: …)`:
      the module's firmware has no Bluetooth (its features line has no "HCI over SDIO"), or its
      ESP-Hosted is older than 2.5.2 and does not know the request (`rpc_core: Response not
      received`, the versions of step 18). The fix is the module's firmware (above, "Bluetooth
      LE").
    - `FAILED: … NimBLE not in sync with it 5 s after its start (N resets, the controller not
      answering)`, with `femtochess_ble: NimBLE reset (reason 19: the controller did not answer)`:
      HCI does not cross the link: the module's firmware with Bluetooth, but its HCI elsewhere (on
      UART pins, `CONFIG_BT_LE_HCI_INTERFACE_USE_UART`), or ESP-Hosted's HCI transport (its
      `vhci_drv` lines). NimBLE keeps trying; if it gets there later (`femtochess_ble: in sync
      with the controller again`), Bluetooth comes at the next start.
    - `FAILED: no memory for NimBLE's buffers` or `NimBLE's port`: internal RAM or PSRAM (the
      `network:` report before it).
    - `advertising FAILED (…, NimBLE error n)`: NimBLE's error codes (`host/ble_hs.h`); no Pegasus
      emulation, the boards still work.

    Then a phone app on the Pegasus emulation. DGT's app on iOS (it worked with the simulator on
    2026-12-12, with this name and the same emulation): with an e-board on the USB-A port, the app
    lists `PCS-REVII-081500` among the boards; choosing it logs `femtochess_ble: a phone connected:
    xx:… (random), interval … ms`, `the phone's MTU: …` (iOS asks for 185 or more), `the phone
    subscribed to the notifications`, then the application's `phone app connected` and `phone app
    unlocked the board` (the developer key); the app shows the board's pieces, a move on the board
    goes to the app, and the app's moves appear on the screen (the arrow) and in the voice. Leaving
    the app: `the phone disconnected (reason 0x213)`, `phone app disconnected`, and the board
    advertises again. The other apps (CLAUDE.md §12, point 9; not tried yet): Chess.com on Android,
    White Pawn, Chess for Android; for each, whether it lists the board, connects, unlocks it and
    gets its pieces (the same lines). What to suspect:
    - Not listed: the advertising (step 19's line); an app that scans passively sees the
      advertisement only (the service's UUID without the name, which is in the scan response); a
      phone's cache of an earlier name for the address (iOS: forget the device, or turn Bluetooth
      off and on).
    - Listed, but the connection drops at once or after a while: the disconnection's reason
      (0x208: the link's supervision timed out, the radio; 0x213: the phone left; 0x23e: the
      connection did not establish); the coexistence with Wi-Fi (try with the Wi-Fi idle, no
      online game); the module's antenna.
    - Connected, but no `subscribed`: the app looks for other characteristics, or a cached GATT
      table (forget the device).
    - Messages cut or missing: the MTU's line; `bluetooth: N bytes to the phone not sent (NimBLE
      error 6)`: NimBLE's buffers (more mbufs, `CONFIG_BT_NIMBLE_MSYS_*`); `bluetooth: N bytes
      received found no room`: the application read too slowly.
    - The app asks to pair, and fails: pairing is "Just Works" without bonding; an app that needs a
      bond is not supported yet.

    A Chessnut board over Bluetooth (no board on the USB-A port; the Chessnut switched on, not
    connected to its own app): within 10 s, `e-board: "Chessnut Air" found over Bluetooth at …,
    −NN dBm; connecting`, `femtochess_ble: the board connected: …`, `e-board: "Chessnut Air"
    connected over Bluetooth: MTU N, its notifications on`, then `e-board: Chessnut board
    (Bluetooth) sent 38 bytes: 01 24 …`, the reader's `board: connected, "Chessnut board"`, `board:
    Chessnut board: not a Move (one light per field)` and the pieces; the engine's move lights its
    two fields. Switched off: `femtochess_ble: the board disconnected (reason 0x208)`, `e-board:
    "Chessnut Air" disconnected over Bluetooth`, `board lost`, and the search again. What to
    suspect:
    - Never found: its advertised name (it must hold `Chessnut`), the board connected to its own
      app, the scan's share of the radio.
    - `… not found among its characteristics`: another model with other UUIDs.
    - `its position's notifications not turned on`: its client configuration elsewhere than right
      after the value (then to be found by its descriptors).
    - Positions in two parts, or none: the MTU (its line), the parser's (`sent` lines in two).
    - `refused a command over Bluetooth`: a request this model does not know (the Move's to an
      Air): harmless.
    - With a phone on the Pegasus emulation at the same time: both connections in the log; if the
      second fails (`the connection did not come up`, status 0x…), the module's controller limits
      its roles: one at a time is then the rule.

For the engine tests (#157), enable `stack-report`. Each minute the detailed `running:`
report includes the current and minimum free PSRAM since boot, the stack usage of `gaia`
and `engine`, and the task list including any `gaia-helper` threads.

- **At the start**, Maia (the human-like opponent, by default, in int8): `the application started
  in …, its engine built in …` is Maia's reading from the card (its 5.4 MB file, 3 to 5 s
  estimated, above): the card's speed, for #48.
- **Strong**: New game, Strong, Start: `engine: Gaia, in …` (Maia gone first; Gaia's first
  construction, 2 to 4 s estimated). Play a few moves: `stack of gaia` (of 786,432 bytes: some
  400,000 never used expected), two `gaia-helper` among the tasks while it searches (its helper, of
  32 KB, and gaiachess's reporter, of 64 KB), no `engine` unless the tutor is on (its own Maia,
  beside Gaia, on `engine`). `A stack overflow in task gaia`: `femtochess_gaia::STACK`. A Depth
  cadence times Gaia's moves, its stack in PSRAM, against the PC's (#83).
- **Analyse** (Home's Analyse, or the analysis mode) for two minutes or more: the depth goes on;
  no `task_wdt` line (the second core's idle task is not watched), the screen and the touches stay
  smooth (the first core); `stack of gaia` during an analysis. Back on Home, the analysis stops at
  once.
- **A hint during a game against Maia** (New game, Human-like): Hint logs `analysis: Gaia built in
  …, beside Maia …` (0.1 to 0.2 s expected once its network is read; nothing when the tutor's judge
  built it already), then `game: the hint, …` after its 1.5 s. No `put away` nor `comes back` line:
  Maia stays beside Gaia (#155), and replies at once to a move played after the hint. The PSRAM's
  lowest free since the boot is then both engines' (some 6 MB left under esp-emu: "The engines:
  memory, stacks and load times").
- **A vintage machine live** (the Stratos, a 68000 machine): `stack of engine`, no `task_wdt`
  line while it thinks.

Then **the bit-manipulation instructions** (#195; "Zba, Zbb and Zbs in the Rust", above). The Rust
runs them from its first lines (std's own code has them), as ESP-IDF's C does since v6.1.1: a
boot that logs `bring-up 1/19` has run them. Otherwise an `Illegal instruction`
fault on a `cpop`, `ctz`, `sh2add`… (the instruction at its `MEPC`: `riscv32-esp-elf-objdump -d
--start-address=…`): this chip lacks them; to report in #195, and the firmware built without them
by taking `-C target-feature=+zba,+zbb,+zbs` out of `.cargo/config.toml`. Then **Gaia's speed**
(#81): the tutor's judge's times to depth 10 and 14 (below) and a Depth cadence's moves (above),
against the PC's; qemu counts some 40,000 RISC-V instructions a node of Gaia's search, 3 % fewer
than without the extensions, and only the board says how many cycles they take.

Then **Maia in int8 on the PIE** (#155). Maia runs in int8 on the board by default, its kernels
installed at every boot without a check: in the log, `Maia's int8 kernels on the PIE installed`
before the bring-up, then `Maia's network in int8 (…)` as the application starts (or, without the
int8 file on the card, `Maia: no int8 file, so …maia3-5m.safetensors is quantized to int8 while it
is read` first). The `pie-check` build is the diagnostic: the board's kernels (above) against the
references, bit for bit, and their timing. Build with the check, and keep Maia's int8 weights on
the card for its second half:

```sh
cargo build --release --features pie-check   # then flash it as above
```

`engines/maia3/maia3-5m-int8.safetensors` on the card: the installer's pack has it (Hugging Face
`jromanghf/femtochess-maia3`, commit 28690621), or `femtochess-maia3 quantize` makes it from the
f32 file (`crates/maia3/README.md`). The check holds the boot up some 2 s before step 1, and some
10 s after step 14 with the file; the kernels are installed after its first half, as without it.
In the log:

- **Before `bring-up 1/19`**: `PIE check: all equal (1123 cases, 347926 values, in …)`. Otherwise
  `PIE check: DIFFERENT, first in <case>: <where>: board …, Rust …`, the case naming the kernel:
  `… rows × … blocks of 16 inputs`, `a layer of …`, `saturation, …` (the panel product),
  `quantization of …`, `dequantization of …`; `saturation` alone different: the PIE's sums wrap
  instead of saturating (`esp.vsmulas.s8.qacc`'s `sat` bit, which GCC sets), which Maia never
  reaches (fewer than 131,072 inputs). Then two tables (report them in #155 and #52): each of
  Maia-3 5M's products, all its panels, the PIE's cycles (its first run, its weights just written,
  then its best of three) against Rust's, their multiply-accumulates a cycle and the speed-up, and
  the products of a pass from them; then the quantization's and the dequantization's cycles a
  value, the board's and Rust's. Under esp-emu (about one cycle an instruction): 14.3
  multiply-accumulates a cycle at 256 inputs, 56 ms of products a pass against 3.1 s in Rust;
  10.9 and 16.2 cycles a quantized value, 7.4 and 18.9 a dequantized sum. On the board, the
  PIE's first runs show what the PSRAM costs (the weights are read from it once a pass).
  - An `Illegal instruction` fault in `femtochess_pie_panel_s8` instead: the PIE or the hardware
    loops not enabled for the task (ESP-IDF's FreeRTOS port enables the PIE at a task's first PIE
    instruction, `rtos_save_pie_coproc`), or an instruction this chip revision lacks (the
    disassembly: `riscv32-esp-elf-objdump -d --disassemble=femtochess_pie_panel_s8
    target/riscv32imafc-esp-espidf/release/femtochess`).
- **After `bring-up 14/19`**, with the file: `PIE check: Maia read in …`, the memory then (`PIE
  check: Maia read, its workspace made: …`), and for each of two positions `PIE check: Maia on
  <FEN>: all 4355 logits equal; Rust … ms, board … ms (…×)` (or `DIFFERENT, first policy logit
  …`), with its table by part: the segments between the network's products (the token projection;
  each block's attention bias, query, key, value, attention, feed-forward 1 and GELU, feed-forward 2;
  the heads), each in all and in the products, the quantization and the dequantization, with the
  Rust kernels and the board's. Under esp-emu: 3.36 s and 0.29 s (above). Without the file: `no
  …maia3-5m-int8.safetensors on the card: no pass of Maia`.
- **Last**: `PIE check: passed: Maia in int8 runs the board's kernels (installed)`, or `PIE check:
  FAILED (the difference above): Maia in int8 runs the board's kernels all the same (installed);
  report it in #155`: a difference is a bug to report, not a switch.
- A `Load access fault` in `uninstall_priv_desc` while Maia is read: the internal RAM ran out
  (above, "Rust's heap in PSRAM first"), with Rust's allocations in the PSRAM.

**The switch is made** (decided on 2026-12-17, before the board arrived, and proved under esp-emu
only): the kernels installed at every boot (`src/main.rs`), `maia3-5m-int8` Maia's default on the
board (`femtochess_app::Config::maia_int8`), `maia_and_gaia: true` in `capabilities()`, and the
int8 file in `tools/installer/sd-pack.json`, on by default. What only the board can tell: the
`pie-check` run above (the kernels bit for bit on the real chip, and their cycles, #52); Maia's
time a move in int8 (estimated 0.35 s a pass, with the PSRAM's reads); the card's speed (Maia's
5.4 MB file, Gaia's network); the PSRAM's lowest free with the real Wi-Fi and Bluetooth LE
(`running:` reports with `stack-report`, or under esp-emu, "The engines: memory, stacks and load times"); and the
tutor's judge's time to depth 10 and 14 (estimated 3 to 12 s and 30 to 90 s).

Then **Gaia's network on the PIE** (#83, "Gaia's P4-B kernels", above). Its kernels are installed
at every boot after Maia's, without a check: `Gaia's P4-B kernels on the PIE installed (#83)`
before the bring-up. The `pie-check` build checks them too, with Gaia's network on the card for
its second half (`engines/gaia/gaianet-p4b-n3200.bin`); under esp-emu it holds the boot up some
1 s more before step 1 and some 10 s more after step 14 (most of it the searches with Rust's
kernels). In the log:

- **Before `bring-up 1/19`**, after Maia's lines: `PIE check: Gaia's kernels: all equal (1570
  cases, 95920 values, in …)`. Otherwise `PIE check: Gaia's kernels: DIFFERENT, first in <case>:
  lane …: PIE …, Rust …`, the case naming the kernel and its inputs (`add_sub, Reachable sums,
  Extremes rows`, `add_row to the ends, …`, `activate, … to move`, `forward, <network>, head …,
  activations …`, `output, …`); or `DIFFERENT paths: N calls ran Rust's kernels`: arrays not
  16-byte aligned, which the hook's contract rules out (gaiachess #502). Then `PIE check: Gaia's
  rows beyond P4-B's reach: 38 of 16384 sums leave the int16 range, the PIE saturates them, as the
  TRM says`: `NOT as the TRM says` would mean the chip's `esp.vadd.s16` or `esp.vsub.s16` does
  something else there, which Gaia never meets, worth a line in #83 all the same. Then the table
  of each kernel's cycles, the PIE's (the best of three) against Rust's (report it in #83). Under
  esp-emu: `add_sub` 137 against 2,570, `add_sub2` 187 against 3,082, `add_row` and `sub_row` 117
  against 1,801, `activate` 500 against 3,239, `forward` 3,216 against 22,916, the output 3,577
  against 41,632.
  - An `Illegal instruction` fault in a `femtochess_pie_gaia_…` function: an instruction this chip
    lacks (the disassembly, as for Maia's), or one esp-emu runs but the chip does not: to report
    in #83, and the hook's kernel left out (`src/pie.rs`, `GAIA_KERNELS`).
- **After `bring-up 14/19`** and Maia's passes, with the network: `PIE check: Gaia built in …`,
  then `PIE check: Gaia's evaluations: all 9928 equal (within two moves of 12 positions); cycles an
  evaluation …: Rust …, board … (…×)`, for each of four positions `PIE check: Gaia to depth 8 on
  <FEN>: <move>, <N> nodes, both` (or `DIFFERENT: Rust …, board …`), and `PIE check: Gaia's
  searches: 56829 nodes; cycles a node: Rust …, board … (…×); Rust … ms, board … ms at 400 MHz`.
  Under esp-emu: 66,900 and 5,801 cycles an evaluation, 32,911 and 6,825 a node; on the board,
  with the caches and the PSRAM, the real ones (the network's weights are in PSRAM: a head's 12 KB
  read an evaluation, a row's 256 bytes an update; #81). Without the network: `no …
  gaianet-p4b-n3200.bin on the card: no evaluations nor searches of Gaia`.
- **Last**: `PIE check: passed: Gaia's P4-B runs the board's kernels (installed)`, or `PIE check:
  FAILED (the difference above): Gaia's P4-B runs the board's kernels all the same (installed);
  report it in #83`.

What only the board can tell (#83): the kernels bit for bit on the real chip (the run above);
their cycles, an evaluation's and a node's, with the PSRAM's latencies; and Gaia's speed in play,
the tutor's judge's times to depth 10 and 14 and a Depth cadence's moves (with the kernels, under
esp-emu, the judge's depth 10 came 1.85 to 1.90 s after Gaia was built, 9.3 s before: "In
Espressif's emulator"). Whether the head's
weights would gain from internal RAM (12 KB a head, 96 KB for the eight) is the board's to measure
too: here they stay in PSRAM, with the rest of the network.

Then **the tutor, whole** (#90), Maia and Gaia together: Settings › Tutor, "Mistakes and
players", then a game against Maia: `analysis: Gaia built in …, beside Maia …` (the judge), then
`tutor: the judge's lines before 1., depth 10: …` (and 14) while you think, its times the board's;
a blunder (from a set-up position, the move numbers start at 1): `tutor: 1. Bb5: …% of players at
1500 play it (from Maia)` and `tutor: 1. Bb5 ??: … at depth 10, LosesPiece; it stops the game on
the tutor's screen`; a hint: `game: the hint, …`, and no `put away` nor `comes back` line. Then
New game, Strong, Start: `engine: Gaia, in …`, `tutor: its Maia built in …, beside Gaia`, the
shares `(from Maia)` out of the opening tree. Settings › Tutor shows no "not against Maia".

Then switch off from the screen, or press the power button twice: the board should switch off.

## In Espressif's emulator (esp-emu, #190)

Before the board, the whole firmware runs in Espressif's emulator, esp-emu (Apache-2.0,
github.com/espressif/esp-emulator, v1.6.0): the release build's merged image, ROM and bootloader
included, on an emulated ESP32-P4 with 32 MB of PSRAM, and an emulated ESP32-C6 for the radio.
`tools/esp-emu/run.py` runs it headless, plays the user, and sums the bring-up checklist up.

```sh
tools/esp-emu/install-esp-emu.sh     # esp-emu 1.6.0 with Espressif's installer, once
rustup target add wasm32-unknown-unknown
tools/esp-emu/run.py --esp-emu ~/.local/share/femtochess/esp-emu/esp-emu [--pie-check] [--no-radio] \
    [--scenario tutor|game|update|release] [--release DIR] [--no-int8]
```

It builds the firmware with its `emu` feature (below; with `pie-check` too for `--pie-check`),
the parts, the e-board and the C6's firmware, makes the card image, starts everything, and leaves
in `target/esp-emu/run/`: `summary.txt` (each step of the checklist, then the checks below),
`p4.log` (the firmware's console), `c6.log`, `ble.log`, `eboard.log`, `frames/` (the screen),
`sound.wav` and `sound-heard.wav` (its non-silent parts), `games/` (the PGN files the firmware
saved on the card), `tutor-frames/` (the tutor's screens, picked by the summary), `card.img`. Its
scenario: `tutor` by default (below), `game` (Play, Start, a game against Maia with a takeback
by hand, the kings in the centre), `update` (the board's own updates, below: "The updates'
run"), or `release` (a real release installed before it is published, below: "The release's
run"); `--no-int8` leaves Maia's int8 file off the card. A run takes
some 8 to 15 minutes with the builds. Needs, besides the firmware's toolchain: mtools and
`mkfs.vfat`, uv (Bumble, from PyPI), git (Espressif's co-simulation tools, cloned at v1.6.0 into
`~/.cache/femtochess/esp-emu`), and some 300 MB of disk.

What `tools/esp-emu/` holds:

| File | What |
|---|---|
| `run.py` | the run: two emulators, the parts, the devices on the co-simulation socket, the e-board, the phone, the script, the summary |
| `make-card.py` | the SD card image: FAT32, 128 MiB (sparse, some 71 MB used): Maia in int8 and in f32 (`--no-int8`: f32 only), Gaia's network, the opening tree (40 MB), the English voice, the default book and `books.ini`, the openings' names, preferences with Maia answering at once (`--tutor`: and the tutor at "Mistakes and players", 10 s a move); the files pinned and checked by SHA-256; `--update PACK.json`: a small card for the updates' scenario instead (the book, the openings' names, PACK.json's files and its record `femtochess/pack.json`, no clock at rest) |
| `parts/` | the board's I2C chips as esp-emu's virtual parts, in Rust (Espressif's `esp-part`, built to WebAssembly): `corep4x-chips` (the M5IOE1 with its revision and its pins' state, the M5PM1 at 5 V, the RX8130CE keeping the time from the PC's, the ES8311's identity, the ES7210, the IMU) and `cst3530`, the touch panel, which `run.py` taps (`part touch input tap:X,Y` on the control channel, in the chip's coordinates: the window's pixel plus one) |
| `frames.py` | the MIPI-DSI panel on the co-simulation socket (Espressif's `dsi-view`), a PNG for each frame that changed |
| `compare.py` | a captured frame against the PC's drawing of the same screen, pixel by pixel in RGB565 |
| `pegasus_central.py` | Bumble's virtual Bluetooth controller for the C6, and a phone on the same link that does what the phone apps do first |
| `build-c6.sh` | the C6's firmware: ESP-Hosted's slave (`network_adapter`) from the `esp_hosted` the firmware builds with (2.13.1), with the firmware's ESP-IDF |
| `install-esp-emu.sh` | esp-emu 1.6.0, by Espressif's `install.sh` (which checks the release's SHA-256) |

`sim`'s `femtochess-eboard` is the e-board: the simulator's emulated board on the emulator's UART1,
its pieces moved by `run.py` (or by hand: `move e2e4`, `back`, `setup FEN`…), or with `--real
/dev/ttyACM0` a real e-board's bytes passed through.

**The `emu` feature** (`src/emu.rs`), never built for a board: esp-emu's USB-OTG is a device only
(espressif/esp-emulator#104), so the e-board's link reads UART1 at 9600 8N1 instead of the USB
host's CDC-ACM port (`--uart1-tcp` bridges it to the PC), with the same reader and protocols; the
USB host is still started (step 16). Once online it makes one HTTPS request to a
neutral site (example.com) and one mDNS query. For update and release tests, the preferred P4 Ethernet link uses
`10.0.2.0/24` and the C6 uses `10.0.3.0/24`. The P4 reaches the test server on the host at
`http://10.0.2.1:8649` even before Wi-Fi connects. The emulator verifies the manifest using the
release key or the test key. `emu::Mirror` maps the versioned GitHub application URL to that
server so the signed image can be installed before publication. Card assets still use their
real URLs. For the updates' runs, its version is given at build time
(`FEMTOCHESS_EMU_VERSION`) and it can be built to fail at every start (`FEMTOCHESS_EMU_PANIC`). The application's log has a line for each move,
takeback, hint and end of game (`game: …`) and for what the tutor finds (`tutor: …`), which the
script reads to play the engine's moves on the e-board and to know when to move or tap.

**The bring-up checklist under esp-emu** (run of 2026-12-17, `--pie-check`):

| Step | Under esp-emu | What stands in for the board | Still for the board |
|---|---|---|---|
| 1, 5, 10. I2C bus | passes: 0x18 0x32 0x40 0x58 0x6A 0x6E 0x6F | the parts (alone on the port: the emulator's own EEPROM at 0x50 then does not answer; without parts it does, and the M5IOE1's driver, which tries 0x50 last, gives up there) | the real chips, the pull-ups, the rails' timing |
| 2, 3. M5IOE1 | passes: UID, firmware `'A'`; every setting read back | `corep4x-chips` | its firmware's real revision |
| 4, 6, 8. M5PM1 | passes: 5 V input 5000 mV, woken by the 5 V input | `corep4x-chips` (its values preloaded) | the supply's real voltages, the battery, the button, the power-off |
| 7, 9. Rails, resets | passes | `corep4x-chips` records the pins (`part chips state`) | the rails themselves |
| 11. SD card | passes: SPI, CS 50, detected, mounted | `--sd card.img,cs=50` | the card's speed (#48), a real card |
| 12. Clock | passes: the system's time set from it | `corep4x-chips`'s clock, from the PC's time | the chip, its backup supply |
| 13, 15. LCD, backlight | passes: the DSI bus, the DPI panel, the first frame shown | `frames.py`: the frames as the firmware draws them | the panel lit (its initialisation sequence is sent, not obeyed), the pixel clock, underruns |
| 14. Touch | passes: its interrupt works; taps reach the screen (Play, Start; in the tutor's run Home's set-up, Set up a position, Start, Take back, Hint, New game, Strong) | `cst3530` | the real controller's report format and coordinates |
| 16. USB host | starts, but no device can be attached (USB-OTG is a device only) | the `emu` feature's UART1 | the USB host driver and the e-boards on it (#47) |
| 17. Sound | passes: ES8311, I2S 0 at 24 kHz; the cues and Maia's moves said, recorded (`--i2s-wav`) | `corep4x-chips`'s ES8311 identity | the codec's analog side, the amplifier, the loudspeaker |
| 18. C6, Wi-Fi | passes: the link up 1.8 s after the reset, 2.13.1 on both sides, a scan; Improv on the USB console joins the emulator's network, DHCP, SNTP sets the clock, HTTPS 200 with the certificate bundle, mDNS | a second esp-emu with ESP-Hosted's slave (`--hosted`, `--hosted-reset-gpio 42`), its access point and user-mode network | the module's own firmware (#50), the antenna, real networks |
| 19. Bluetooth LE | passes: NimBLE in sync with the module's controller, advertising as `PCS-REVII-081500`; a phone connects, subscribes, unlocks the board with the developer key and reads its trademark and pieces | Bumble's controller (`--ble-hci`) and a Bumble central | the C6's real controller and radio, phone apps (#51) |

Then the application: started in 9 s of emulated time with Maia's int8 file read (6 s), the
PIE's kernels installed before. The `game` scenario: a game against Maia in int8 on the e-board
over UART1, Play and Start tapped on the screen, the player's moves and the engine's played on the
board as announced, a takeback by hand (`game: 1 move(s) taken back`), the result declared with the
two kings in the centre (`game: over, Draw`), the game saved on the card. With `--pie-check`: `PIE
check: all equal (1123 cases, 347926 values)`, both positions' 4355 logits equal, `PIE check:
passed: Maia in int8 runs the board's kernels (installed)`.

**The tutor's run** (`--scenario tutor`, the default; #155, #90; run of 2026-12-17 with
`--pie-check`, 7 minutes with the builds, 150 s of emulated time), **Maia in int8 and Gaia in
memory together**, the tutor at "Mistakes and players", 10 s a move:
- the Ruy Lopez of the tutor's mock-up set up from the screen (Home's "or set up the pieces", "Set
  up a position", Start); `analysis: Gaia built in 3.1s, beside Maia 1500`, the judge's lines to
  depth 10 9 s of emulated time later (`tutor: the judge's lines before 1., depth 10: O-O +0.2,
  d3 +0.1, Nc3 +0.1`; depth 14 some 30 s after that, in another run);
- Bb5?? (`tutor: 1. Bb5: <0.1% of players at 1500 play it (from Maia)`; `tutor: 1. Bb5 ??: +0.2 →
  −4.8 at depth 10, LosesPiece; it stops the game on the tutor's screen`), the tutor's screen, Take
  back, the board set back; O-O, its share in the game's news (`51% of players at 1400–1599 play
  it (from the opening tree)`);
- a hint against Maia (`game: the hint, …`), played: Maia read once in the whole game, never put
  away nor read again;
- New game, Strong, Start: `engine: Gaia, in 53ms` (its network kept), `tutor: its Maia built in
  11.6s, beside Gaia` (11 to 38 s, Gaia working on the same core); 1. e3, 2. Ke2, 3. Ke1, each
  judged by Gaia, the last one's share from the tutor's Maia, played once it is built (`3. Ke1: 18%
  of players at 1500 play it (from Maia)`; after 1. e4 e5 2. Ke2 Nf6, the opening tree has 3. Ke1,
  its share the tree's); the kings in the centre, both games saved with the tutor's marks;
- the PSRAM's lowest free since the boot 5,817 KB, its largest block 3,968 KB at the smallest; the
  internal RAM's lowest 139 KB ("The engines: memory, stacks and load times").

`tutor-frames/` has the tutor's screen, the share in the game's news, the hint and the share from
Maia against Gaia, as the summary finds them after their log lines. With `--no-int8` (the `game`
scenario, without the radio), Maia's f32 file is quantized while it is read: `Maia: no int8 file,
so /sdcard/engines/maia3/maia3-5m.safetensors is quantized to int8 while it is read`, then
`Maia's network in int8 (…)`, Maia built in 19 s of emulated time instead of 6 (its 20.9 MB read
instead of 5.4), and the same PSRAM after it as from the int8 file (24,404 KB free, 24,100 KB at
the lowest while it was read).

Found by these runs and fixed: Gaia could not be built beside Maia (its table's allocation, above,
"Maia in int8 and Gaia together"), and a hint during the tutor's analysis never came (the judge's
analysis took its place on the same Gaia; it now waits for the hint). With gaiachess `cd09e886`:
Gaia the opponent could not have its table, the old one's hole too small for an aligned block of its
size (the allocator now makes its large aligned blocks from plain blocks with room for the
alignment, "The engines: memory, stacks and load times"); and, in one of the eight runs that got to
it, a tap was lost (Hint tapped, no hint ever asked for, the run giving up after 15 minutes): the
loop read the touch panel between its ticks, and a tap of 150 ms within a long tick left nothing to
read; the panel is now read on a thread of its own ("The screen").

**The screen.** The frame buffers are captured as the firmware fills them, turned by 180° for the
panel mounted upside down. The original start screen (`sample::start_of_game`) is the
PC's drawing pixel for pixel, both turned (`cargo run --release -p femtochess-ui --example
start_screen FILE.ppm --turned`) and upright then turned (`compare.py FRAME.png FILE.ppm --turn`):
0 pixels differ either way.

**With ESP-IDF v6.1.1** (#193), the same run gives the same results: every step of the checklist,
the game, the PIE's check (all equal, the kernels' best cycle counts the same), Wi-Fi, SNTP, HTTPS,
mDNS and Bluetooth LE, the same warnings in the log; esp-emu 1.6.0 runs v6.1.1's C, built with the
bit-manipulation instructions, and the C6's slave, rebuilt with v6.1.1. The frames are the same
pixels wherever they show the same thing: Home's bar shows the time, and Maia draws its moves
(temperature 1), so that the game's frames follow its choice. What else differs: emulated time (the
application up in 8.8 s, Maia's file read in 5.8 s, some 0.2 s sooner each), the frame buffers'
addresses in PSRAM (v6.1.1's DPI driver allocates them aligned for the 2D DMA, and what is allocated
before them changed), and both sides' Wi-Fi capabilities, which have WPA3 OWE for a station since
v6.1.1.

**With Zba, Zbb and Zbs in the Rust** (#195; run of 2026-12-18, `--pie-check`, the tutor's
scenario, 7 minutes with the builds), esp-emu 1.6.0 executing them throughout: every step of the
checklist and every check `ok`. The PIE's check all equal (1123 cases, 347926 values), both
positions' 4355 logits equal, `passed`, the PIE's cycle counts the same; the tutor's run the same
(the judge's lines before 1. at depth 10 the same, Bb5's verdict, O-O's share, the hint, Gaia the
opponent, the tutor's Maia and its share, both games saved), Wi-Fi, SNTP, HTTPS, mDNS and
Bluetooth LE. In emulated time, about one cycle an instruction: the judge's depth 10 came 9.3 s
after Gaia was built (9.5 to 9.6 s in three runs before); Maia's pass with the PIE's kernels
291 ms (293), with Rust's 3,467 ms (3,363; "Zba, Zbb and Zbs in the Rust"); the PSRAM's lowest
free 5,818 KB, its smallest largest block 4,032 KB, the internal RAM's lowest 139 KB.

**With Gaia's P4-B kernels on the PIE** (#83; two runs of 2026-12-18, `--pie-check`, the
tutor's scenario, gaiachess `979ff6dd`, merged unchanged as `555306b2`, some 10 minutes with
the builds):
every step of the checklist and every check `ok`, the new ones too: `Gaia's P4-B kernels on the
PIE installed (#83)`; Gaia's kernels all equal (1570 cases, 95920 values), the rows beyond P4-B's
reach saturated as the TRM says (38 of 16,384 sums); all 9,928 evaluations equal, four searches
to depth 8 the same (56,829 nodes, their best moves), `passed`; Maia's check unchanged (all equal,
4355 logits, 291 ms against 3,467). In emulated time: an evaluation 5,801 cycles with the PIE's
kernels against 66,900 with Rust's (11.5×), a node 6,825 against 32,911 (4.8×); **the judge's
depth 10 came 1.85 and 1.90 s after Gaia was built**, 9.3 s before (Gaia built in 38 ms: the
check had read its network). The tutor's run as before, with a judge that searches deeper in the
same time: its lines before 1. at depth 10 the same (Nc3 +0.2, Nc3 +0.2, d3 +0.1), Bb5's verdict
at depth 10 (−4.9 and −4.7, −4.7 before: the table filled by deeper searches meanwhile), O-O's
share, the hint (Nxe5, Bb3 before), Gaia the opponent, the tutor's Maia built beside it in 7.4 and
7.9 s (10.7 to 12.4 before), its share, the judge at depth 14 before 1. of the game against Gaia
4.7 to 5.6 s after its depth 10, a verdict at depth 14 (10 before); the PSRAM's lowest free 5,707
and 5,708 KB, its smallest largest block 3,968 and 3,776 KB (the check's Gaia reads the network,
which stays, before the application's engines; 5,818 and 4,032 before), the internal RAM's lowest
139 KB.

**The updates' run** (`--scenario update`, #58; run of 2026-12-18, some 35 minutes with the
builds): v1 (0.1.0), v2 (0.1.1) and v3 (0.1.2, which panics at every start), each built with `emu`
and `pie-check`, served from the PC as releases signed by the test key, each with a new version of
a card file (`books/emu-card.txt`). In `target/esp-emu/update-run/`: `summary.txt`, `p4.log` (the
four sessions' consoles one after the other; `p4-sN.log` each), `frames-sN/`, `boot-after-cut.log`,
the flash below the factory partition at each point of no return and at the next start's first
line (`flash-below-factory-NN.bin`), the factory partition after each install (`factory-*.bin`).
- **Session 1**: v1 finds 0.1.1 by itself, Settings › Updates, Download, Restart to install. Its
  image was saved without our bootloader (espflash's own then gives the chip revisions up to
  v1.99): the install mode refuses it before writing (`the bootloader would not start this image
  on this chip (its chip revisions, error 266): refused`), the board starts v1 again, and the
  application says so. The running image was kept first (`update/previous.bin`, 17.3 s).
- **Session 2**: the right 0.1.1, Check now, Download, Restart to install. The install mode:
  `update/previous.bin` already the running image (1.6 s to check), the image read into PSRAM
  (11.7 s), its manifest (signed by the test key, the board, the size, the SHA-256), an
  application image this chip's bootloader takes (1.4 s), the screen, ready 14.8 s after the
  install mode's start; the flasher: 218 blocks written in 1.7 s and read back in 2.2 s, SHA-256
  equal, 245 frames sent to the panel while it wrote (the bar moves in `frames-s2/`). v2 says
  "Updated from 0.1.0 to 0.1.1" and confirms; the card's file is the release's.
- **Session 3**: 0.1.2 installed the same way (126 blocks), the running 0.1.1 kept first. It
  panics at each start: `last reset Crash, 1`, then `2`, then `3 failed start(s) in a row`; at the
  third, the rescue: `update/previous.bin` read, checked against its record, written. v2 starts,
  says "0.1.2 failed to start 3 times in a row: back to 0.1.1", and confirms after 30 s.
- **Session 4**: 0.1.2 once more, and the power cut (`reset` on the control channel) after 16 of
  its 126 blocks: the factory partition holds v3's first 1,048,576 bytes (16 blocks), then v2's. The
  bootloader, at each start: `Segment 1 0xfffff060-0xfffff0c0 invalid: bad load address range`,
  `Factory app partition is not bootable`, `No bootable app partitions in the partition table`,
  and again (in the same emulator, then in a new one, `boot-after-cut.log`). **The board no longer
  starts: only a reflash over USB, with the web installer, brings it back**, as accepted.
- **Untouched**: the flash below 0x20000 (the bootloader, the table, the NVS, `otadata`,
  `phy_init`, `nvs_keys`) the same at each start's first line as at the point of no return before
  it, the bootloader and the table as flashed throughout; the factory partition, after each
  install, the image installed byte for byte.
- **Measures**: the PSRAM, 31.8 MB free at the install mode's start, 17.7 MB with the 14.3 MB
  image in it, 16.8 MB at the point of no return (the screen's two frames); the update thread's
  stack (32 KB, in PSRAM): at most 12.9 KB used, over HTTP (over HTTPS: the release's run,
  below). The
  emulated times above are not the board's: esp-emu writes its flash at once, where the board's
  flash erases and writes 14 MB in about a minute (to measure on the board, #58).

**The release's run** (`--scenario release --release DIR`, #58; run of 2026-12-18, some 7 minutes
with v1 built, 3.5 minutes of emulated time): a release as `tools/release.sh` leaves it, before it
is published, installed by v1 (0.1.0, `emu` and `pie-check`). The server on the PC serves DIR; the
`emu` build's mirror gives it the release's firmware URL on GitHub. The card holds two of the
release's items with older files (Gaia's network and the French voice's index), in a record of
0.1.0. In `target/esp-emu/run/` by default: `summary.txt`, `p4.log`, `frames-s1/`, the flash
below the factory partition at the point of no return and at the new firmware's first line, the
factory partition after the install, `card-files/`.
- v1 finds 0.2.0 by itself (the signature checked: the release key, or the test key for a dry
  run, which the summary then marks), Settings › Updates, Download 17.9 MB: Gaia's network
  (3.2 MB) and the French voice's pack from Hugging Face's CDN over HTTPS (`https: 302 from
  huggingface.co: on to us.aws.cdn.hf.co`), the voice's index through Hugging Face's cache (`https:
  307 from huggingface.co: on to huggingface.co`, the relative redirect ESP-IDF's client refused),
  the firmware from the server on the PC; each file's SHA-256 the manifest's.
- Restart to install: the manifest checked again, the image an application this chip's bootloader
  takes, ready 30 s after the install mode's start; the flasher writes 218 blocks, SHA-256 equal.
- 0.2.0, the plain build (no `emu` line after its start, the USB host at step 16), starts, says
  "Updated from 0.1.0 to 0.2.0" and confirms after 30 s. The factory partition is the release's
  image byte for byte, the bootloader and the table as flashed; the card's files are the
  release's, its record says 0.2.0.
- **The update thread's stack over HTTPS** (32 KB in PSRAM): at most 12.8 KB used, as over plain
  HTTP (mbedTLS keeps its buffers on the heap): no change. The internal RAM's lowest 133 KB, while
  Gaia's network came over HTTPS.
- What it cannot show: the board's own network, radio and flash (esp-emu's user-mode network
  reaches Hugging Face from this PC; its flash writes at once), and the dataset itself, before it
  is published: the board's first release on the board (above, "Releases") does.

**The SHA accelerator** (#203; the update's and the release's runs of 2026-12-18, the release
folder signed by the test key, as a dry run). esp-emu 1.6.0's documentation lists SHA-1, SHA-224
and SHA-256 for its accelerators, yet it runs the P4's SHA-512 too: at each v1 start, all 12 known
answers right on the accelerator (SHA-256 and SHA-512, by blocks and by DMA from PSRAM, and the
test key's signature), so the runs used it for both; every check of both summaries passed (but the
release's "signed by the release key", a dry run's). Emulated times, against `sha2` in the same
build (esp-emu computes the accelerator's hashes at once: its times are not the board's):
- **SHA-256 of 4 MiB in PSRAM**: `sha2` 412 ms (10.2 MB/s), the accelerator 6.4 ms by 64 KiB, 8.3
  ms by 16 KiB, the same digest.
- **The install mode's image** (14.3 MB): read and hashed in 10.31 s, 21.9 ms of it the hash, where
  it took 11.68 s before (`sha2`'s 1.4 s); ready to write 10.7 s after the install mode's start,
  where it was 14.8 s (the running image's check from the flash and the image's appended SHA-256 on
  the accelerator too).
- **A download's hashing**: 50 ms for the 14.3 MB image (`sha2`: some 1.4 s), 6.5 ms for Gaia's
  network (3.2 MB) over HTTPS, beside TLS on the AES accelerator, which shares its lock.
- **One Ed25519 check**: 8.0 ms with either SHA-512 for the 62-byte message (the curve's
  arithmetic is the rest); of a manifest's 20 KB, 12.6 ms with `sha2`'s, 8.0 ms with the
  accelerator's. The release's real manifest (30 KB), with the release key tried before the test
  key: 16 to 20 ms.
- The update thread's stack: at most 14.4 KB of its 32 KB used (12.9 KB before).

**What esp-emu does not tell.** Emulated time is not the board's: esp-emu counts about one cycle an
instruction, without the caches' and the PSRAM's latencies (the GEMM line, a `board-bench` build's, reads 0.10
multiply-adds a cycle; Maia's pass 0.29 s with the PIE, 3.4 s without; Wi-Fi's link 1.8 s after the
reset): none of these is a measure of the board. Nor the USB host driver, the analog parts (power,
the 5 V rails' current, the loudspeaker), the radio, or the panel's own behaviour.

**What esp-emu lacks for us** (worth a request to Espressif):
- **USB host**: USB-OTG is a device only (espressif/esp-emulator#104, filed): the e-board's USB link,
  the CDC-ACM, CP210x, CH34x, FTDI and HID drivers cannot be exercised.
- **Wi-Fi while a Bluetooth central is active on the C6's virtual controller**: with Bumble's phone
  scanning while the station joins, the station joins (WPA3-SAE) but DHCP never answers (`wifi:
  joined`, then no address, `left … (reason 8)` after the firmware's 25 s); with the phone connected
  (12.5 ms interval) while it joins, the join fails (`reason 36`). With no central, or one that
  scans and connects once the station has its address, Wi-Fi works throughout. `run.py` sequences
  them so.
- **Standard input to USB-Serial-JTAG with UART0's output**: with ESP-IDF's default console (UART0,
  USB-Serial-JTAG secondary), `--console auto` sends the standard input to UART0, so Improv on
  USB-Serial-JTAG gets it only with `--console usb-jtag`, which drops UART0's output (the ROM's and
  the bootloader's lines).
- **Wi-Fi's DHCP early after the boot**: built without `--pie-check`, whose check holds the boot
  up some 15 s, the firmware brings the C6 module's link up 4 s after the boot instead of 19; the
  station then joins (WPA3-SAE) but DHCP never answers (three runs of 2026-12-17, the station
  joining 16 or 37 s after the boot, the engines at work or not; `wifi: left … (reason 8)` after
  the firmware's 25 s). With the check, it works throughout. The tutor's run is therefore made
  with `--pie-check`; on the board, the module's own firmware and a real network (#50).
- **The default EEPROM at 0x50** answers on every HP I2C port without parts; a driver that probes
  0x50 (M5Stack's M5IOE1) takes it for a device. A way to leave it out would help register-file
  boards (`--i2c-dev`).
- **The C6 module across a P4 restart** (#58's runs): the P4's reset pulse on GPIO 42
  (`--hosted-reset-gpio 42`) did not restart the C6's emulator, whose ESP-Hosted slave then keeps
  its old session, and the restarted P4's link fails ("Failed to get ESP_Hosted slave transport
  up"); a reset of the C6 on its own control channel brings the link and Bluetooth back, but the
  station, joined, never gets DHCP's answer again. The updates' scenario therefore needs the
  network only in the first start of each emulator pair, and powers the board on again between
  its phases (the flash kept with `--save-state`).
- (Bumble's, not esp-emu's: its link carries no scan response, so the board's name, in the scan
  response, is not seen; and it routes a controller's data by its random address.)

## Credits

The bring-up (`src/board.rs`: its order, the expander's and the power management chip's pins, the
delays) and the SD card's settings (`src/sdcard.rs`) follow M5Stack's factory firmware for the
CoreP4X, github.com/m5stack/M5CoreP4X-UserDemo (`components/m5_corep4_component`,
`components/otool_esp_component/otool_sd`, `main/main.cpp`). `components/m5stack_chips/` holds
M5Stack's M5PM1 and M5IOE1 drivers, and `components/m5stack_tools/` the same firmware's
`i2c_bus_tools` and `rx8130_tools`, as published, each with its `LICENSE`. All under the MIT
licence:

> Copyright (c) 2025–2026 M5Stack Technology CO LTD; 2025 exia (`i2c_bus_tools` and the
> factory firmware's tools); 2025 ESP-IDF Community (`rx8130_tools`)
>
> Permission is hereby granted, free of charge, to any person obtaining a copy of this software
> and associated documentation files (the "Software"), to deal in the Software without
> restriction, including without limitation the rights to use, copy, modify, merge, publish,
> distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the
> Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or
> substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING
> BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
> NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
> DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

`espressif/i2c_bus` (Espressif's esp-iot-solution, Apache-2.0) comes from Espressif's component
registry at build time; it is not in this repository.

`components/m5stack_display/` holds the same firmware's LCD and touch panel drivers, each with
its `license.txt`. FemtoChess modified the touch driver's I2C error handling and its
`CMakeLists.txt`, which says what it leaves out. Both drivers use the Apache License 2.0.
`esp_lcd_st7102` (Copyright 2024 Espressif Systems
(Shanghai) CO LTD, adapted by M5Stack, with M5Stack's initialisation sequence for the CoreP4X's
panel) and `esp_lcd_touch_cst3xx` (Copyright 2015–2024 Espressif Systems (Shanghai) CO LTD, 2025
Waveshare, extended by M5Stack). `femtochess_display/shim.c`, ours, follows the factory firmware's
`lcd_init()` and `touch_init()` (MIT, above). `espressif/esp_lcd_touch` (Espressif's esp-bsp,
Apache-2.0) and `espressif/cmake_utilities` (Apache-2.0) come from Espressif's component registry
at build time.

The USB host stack comes from Espressif's component registry at build time, under the Apache
License 2.0 (Copyright 2015–2026 Espressif Systems (Shanghai) CO LTD): esp-usb's `usb` (the USB
host library), `usb_host_cdc_acm`, `usb_host_cp210x_vcp`, `usb_host_ch34x_vcp`, `usb_host_ftdi_vcp`
and `usb_host_hid`. `components/femtochess_usb/shim.c`, ours, installs the library as the factory
firmware does (MIT, above) and opens the serial devices as ESP-IDF's CDC host example does
(Apache-2.0).

`esp_codec_dev` (esp-adf's, Copyright 2023–2026 Espressif Systems (Shanghai) CO LTD) comes from
Espressif's component registry at build time, under the Apache License 2.0.
`components/femtochess_audio/shim.c`, ours, sets the codec up as the factory firmware's audio
tools do (`otool_audio`, Copyright 2025 exia, MIT, above).

The network's components come from Espressif's component registry at build time, under the
Apache License 2.0 (Copyright 2015–2026 Espressif Systems (Shanghai) CO LTD): `esp_hosted`
(esp-hosted-mcu), `esp_wifi_remote` with `wifi_remote_over_eppp`, `eppp_link` and
`esp_serial_slave_link`, and `mdns`. `components/femtochess_net/shim.c`, ours, resets the C6 module
as the factory firmware's `esp_hosted_manual_reset()` does (`m5_corep4_component.cpp`, run by
`start_esp_hosted_reset_task()` of `main/tools.cpp`; MIT, above). The use of `esp-idf-svc`'s Wi-Fi
over `esp_wifi_remote` follows github.com/lilidm-lab/ESP32-P4-JC4880P443C, from which no code is
taken.

Bluetooth LE's host is ESP-IDF's NimBLE, built with ESP-IDF (not in this repository): Apache Mynewt
NimBLE, Copyright 2015–2022 The Apache Software Foundation, modifications Copyright 2017–2022
Espressif Systems (Shanghai) CO LTD, under the Apache License 2.0 (with parts under the 3-clause
BSD licence: tinycrypt, FreeBSD's `queue.h` and the mbufs' origin; its `NOTICE` and `LICENSE`).
ESP-Hosted's HCI transport is part of `esp_hosted` (above). `components/femtochess_ble/shim.c`,
ours, starts the module's controller and NimBLE in the order of ESP-Hosted's example
`host_nimble_bleprph_host_only_vhci` (Apache-2.0), and finds, connects and subscribes to a Chessnut
board as PicoChess's Bluetooth transport does (`eboard/ble_transport.py`, GPL-3.0, itself from
python-mchess); the Chessnut boards' Bluetooth names and UUIDs (`crates/eboard-proto`'s `chessnut`)
come from PicoChess (`eboard/chessnut/protocol.py`) and Chessnut's description of its boards'
Bluetooth interface (github.com/chessnutech/Chessnut_eBoards).

The e-boards' USB IDs and serial settings (`crates/platform/src/usb.rs`) come from PicoChess
(github.com/JohanSjoblom/picochess, GPL-3.0: `dgt/board.py`, `eboard/certabo/usb_transport.py`,
`eboard/chesslink/chess_link_usb.py`, `eboard/citrine/board.py`), Chessnut's EasyLinkSDK
(github.com/chessnutech/EasyLinkSDK, MIT), cer2nut (github.com/gkalab/cer2nut, GPL-3.0), HIARCS's
ChessLink driver page and the developer's own board, as each entry says. The boards' protocols
the reader speaks (`crates/eboard-proto`'s `certabo`, `chesslink`, `chessnut`; `crates/core`'s
`debounce` and `sentio`) are ported from PicoChess's `eboard/` (GPL-3.0), partly from Dominik
Schlösser's python-mchess (MIT), checked against Chessnut's EasyLinkSDK and the ChessLink
protocol's description (python-mchess's `magic-board.md`).
