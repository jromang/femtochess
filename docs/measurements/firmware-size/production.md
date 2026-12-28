# Production firmware measurements for #371

The application saves **834,432 bytes** against a clean build of
`6064de0434b6` in a separate worktree. This baseline is 437,424 bytes
larger than the [original study's](README.md). The factory slot still
holds 16,646,144 bytes.

| Release build | Application bytes | Free bytes | Saving at this step |
|---|---:|---:|---:|
| DEFLATE, plain Fluent | 14,968,768 | 1,677,376 | — |
| Indexed Zstd 19 | 14,153,856 | 2,492,288 | 814,912 |
| Zstd 19 and Zopfli gzip | 14,137,072 | 2,509,072 | 16,784 |
| Zstd 22, Zopfli and final reader | 14,134,336 | 2,511,808 | 2,736 |

Across all steps, `.flash.text` grew from 11,042,872 to 11,088,556
bytes, `.flash.rodata` fell from 3,813,176 to 2,932,992 and
`.dram0.data` grew by 64 bytes. The final application fills 84.91% of
the slot. Each measurement uses the normal release profile, nightly
2026-10-19, ESP-IDF 6.1.1, 256 KiB L2 and espflash 4.7.0.
The final step includes the reader's fixed-size chunk iteration and
language initialisation guard. It saved 2,640 bytes in `.flash.rodata`,
92 in `.flash.text` and four in image overhead.

After incorporating the host toolchain update at `a18e5259`, the release
image measured 14,133,856 bytes with 2,512,288 bytes free. The inventory
verified the same archive and Web payloads. The paired comparisons below
use the earlier base for both builds.

## Contents

The 1,005,361-byte archive replaces 1,252,442 packed bytes and 629,280
bytes of plain Fluent. It contains a 2,922-byte header frame, a
899,035-byte boot frame, six language frames and an 81-byte seek table.
The English dictionary frame takes 25,821 bytes. German, Spanish, French,
Italian and Dutch take 15,576, 16,224, 15,733, 15,287 and 14,682 bytes.

A comparison with the control ELF recovered identical bytes for all
2,256 glyph rasters (4,557,505 bytes), alignment and five tables
(6,325,480 bytes together, CRC32 `9cea7ae7`). The 45,360 bytes of Slint
metrics and the 66,137-byte certificate bundle also matched. Each Fluent
source matched its file byte for byte. All 72 Web bodies inflate to the
same 883,685 bytes. Zopfli at 15 iterations reduced their gzip payload
from 286,298 to 269,516 bytes. The extra two bytes saved in the image
come from linking.

## Choosing the compression level

The host repacked the same linked bytes at each positive level, including
dictionary finalisation, checksums and the seek table. Each archive passed
the byte comparison for the boot data and the six original files. The
windows remained 512 KiB for the boot frame and 128 KiB for the others.
The times are single host samples taken during other builds. They exclude
the linker, raster filtering and verification.

| Zstd level | Boot frame | Six language frames | Whole archive | Host ms |
|---:|---:|---:|---:|---:|
| 1 | 1,277,526 | 163,391 | 1,444,210 | 28 |
| 3 | 1,132,099 | 125,141 | 1,260,381 | 40 |
| 9 | 999,032 | 112,263 | 1,114,416 | 92 |
| 15 | 983,490 | 106,109 | 1,092,723 | 595 |
| 16 | 931,283 | 104,033 | 1,038,417 | 856 |
| 17 | 917,714 | 103,581 | 1,024,379 | 942 |
| 18 | 904,481 | 103,393 | 1,010,881 | 1,183 |
| 19 | 901,598 | 103,406 | 1,008,007 | 1,417 |
| 20 | 901,598 | 103,323 | 1,007,924 | 1,559 |
| 21 | 900,397 | 103,323 | 1,006,723 | 1,986 |
| **22** | **899,035** | **103,323** | **1,005,361** | **2,682** |

Level 22 gave the smallest archive, saving another 2,646 bytes over 19.
The compression level applies only to the host encoder.

## Other candidates

The inventory assigns every byte of the final `.flash.rodata` once.
It counts the payloads first, then the parts of named read-only symbols
outside those payloads, then the gaps between them.

| Group | Bytes | Constraint |
|---|---:|---|
| Indexed archive | 1,005,361 | Boot task restores it |
| Web gzip | 269,516 | Served directly, wrapping again costs 936 bytes |
| Three candidate integer tables | 147,456 | Permanent PSRAM |
| Catalogue and programme arrays including `FILES` | 126,676 | References into other data and relocations |
| Certificate bundle | 66,137 | Direct SDK access |
| Slint glyph metrics | 45,360 | Addresses of the restored rasters |
| Voice prompts | 26,472 | Shared static JSON |
| CRC, RPC, powers of five and Zobrist tables | 44,848 | Library and SDK consumers |
| Smaller named items | 208,580 | Each below 4 KiB |
| Other spans including alignment | 992,586 | 1,327 separate ranges |
| **Total** | **2,932,992** | |

Of the unnamed ranges, 15 are at least 8 KiB. The two largest contain
diagnostic strings, paths and descriptors. In isolation, 253,938 and
230,336 bytes compress to 67,627 and 63,436. Some are needed during
startup and faults. The next three ranges (116,620, 79,858 and 47,044
bytes) mix literals and binary data around the catalogue, vintage and
UI symbols. Their combined compressed size is 53,982 bytes. The linker
gaps provide neither resource boundaries nor a guarantee that every
consumer waits for restoration. These estimates contribute nothing to
the reported saving. Executable code, IRAM, initialised DRAM and the
bootloader's other required sections stay in place.

Adding Gaia's `CUCKOO` and `BETWEEN_BB` and shakmaty's `RAYS` to the boot
data in that order grew the level 22 archive by 44,195 bytes. The potential
103,261-byte flash saving would cost 144 KiB of permanent PSRAM. Leave
these tables in flash until a long game on hardware establishes the margin.
The voice prompts compress from 26,472 to 7,252 bytes in isolation.
Keeping the original JSON in flash avoids a separate allocation and
changes to the prompt consumers for a gross saving of only 19,220 bytes.

## Cold boot in Espressif's esp-emu 1.6.0

Three boots of each linked release used the project bootloader, the
two emulated I²C devices, 32 MiB PSRAM, no SD card and no companion radio.
Times are from the emulated firmware log. Restoration overlaps the drivers.
Every start screen had checksum `6fc934b2` and took about 15.49 ms to draw.

| Build | Restore (ms) | Start screen (ms) | Backlight (ms) |
|---|---:|---:|---:|
| DEFLATE | 492 | 3,854 | 3,914 |
| Indexed Zstd 19 | 950 | 3,807 | 3,867 |
| With Zopfli | 950 | 3,806 | 3,866 |
| Final Zstd 22 and Zopfli | 989 | 3,805 | 3,865 |

Restoration took 39 ms longer in the final build than in the level 19
build with Zopfli. The drivers were still starting at that point. The
backlight timings differed by 1 ms. These are emulator observations.

At bring-up the figures below give free memory, minimum free memory
since boot and largest free block, all in KiB. DMA-capable memory is a
subset of internal RAM.

| Build | Internal | DMA-capable | PSRAM |
|---|---:|---:|---:|
| DEFLATE | 186 / 149 / 114 | 152 / 115 / 114 | 23,517 / 23,517 / 23,040 |
| All archive builds | 185 / 149 / 114 | 151 / 115 / 114 | 22,897 / 22,896 / 22,528 |

The asset task restores all six sources before the first screen. That
costs 620 KiB of free PSRAM at bring-up. Each parsed Fluent resource
takes ownership of its string on first use. Neither a second permanent
copy nor a decompressor is needed when switching languages. The boot
window and dictionary are released before the task exits. The application
stack had 77,096 bytes unused at bring-up in all four builds. A separate
`emu` build reported 28,576 of 32,768 bytes unused on the asset stack
during the tutor scenario. Its concurrent SHA test allocates 4 MiB,
so its startup memory minimum is separate from the release figures.

The level 22 tutor run passed all 53 checks without a radio. It saved
both games, captured 98 frames and recorded 23.9 s of sound. After the
hint against Maia, the harness selects the second opponent tab (Gaia)
and White. This keeps the scripted e3 and king moves on the player's
side. The four-tab layout places Vintage at the old tap location.

| Tutor run | Minimum free internal | Minimum free DMA | Minimum free PSRAM | Smallest reported largest PSRAM block |
|---|---:|---:|---:|---:|
| DEFLATE | 92 KiB | 58 KiB | 3,190 KiB | 1,984 KiB |
| Level 22 | 92 KiB | 58 KiB | 2,678 KiB | 1,984 KiB |

The control also passed 53 checks with the same taps and a longer host
timeout (2,400 s per step after the first run reached the 900 s limit).
The PSRAM minimum fell by 512 KiB. Both runs loaded Gaia beside Maia in
2.4 s. The first depth-10 lines arrived 1,380 ms after loading on the
control and 1,400 ms on the final build. Later replies differed between
games, so the complete runs cannot establish relative engine speed.

## Physical CoreP4X

The same ESP32-P4 revision 3.2 board ran the installed DEFLATE release
and the final Zstd 22 release with its original bootloader, partition
table and SD card. The 14,134,336-byte application was written at
`0x20000` and verified against the linked image. Its SHA-256 is
`624c331e190b3e096555595c9bcfb9cd50e3aa3e83e7034c851827332b45e914`.

These are medians of three USB hard resets per build with power
maintained. Times for the screen, backlight and first interactive view
are the board's log timestamps. All six starts reached confirmation,
loaded Maia in int8 and drew the same 480 × 480 start screen
(`6fc934b2`). The extra 897 ms of restoration overlapped the drivers.

| Production image | Restore (ms) | Start screen (ms) | Backlight (ms) | First application view (ms) |
|---|---:|---:|---:|---:|
| Installed DEFLATE | 755 | 5,767 | 5,857 | 8,407 |
| Final Zstd 22 | 1,652 | 5,749 | 5,839 | 8,261 |

At bring-up both had 182 KiB free internally and 148 KiB available for
DMA, with minima of 149 and 115 KiB, a 114 KiB largest block in each
heap and 77,080 bytes unused on the application stack. Free PSRAM
went from 23,451 to 22,831 KiB, minimum from 23,451 to 22,830 KiB
and largest block from 23,040 to 22,528 KiB. At the first application
view, the lowest free DMA memory was 39 KiB on both builds.

### Engine measurements

Separate release builds of the same two revisions enabled `board-bench`
and `stack-report` with `FEMTOCHESS_BENCH_GAIA=1` and
`FEMTOCHESS_BENCH_SETS="turochamp microchess"`. The Gaia positions came
from the pinned GaiaChess benchmark via `tools/vintage/rv32/board.py`.
The table gives median elapsed times for three runs on each build.
Each run returned the same 28 Gaia moves and node counts and all four
vintage replies. The Zstd asset task had 28,576 of 32,768 bytes unused.

| Workload | DEFLATE (ms) | Zstd 22 (ms) | Change in elapsed time |
|---|---:|---:|---:|
| Gaia depth 9, 27 positions | 24,544.544 | 23,150.778 | −5.68% |
| Gaia depth 12, initial position | 2,085.027 | 2,014.513 | −3.38% |
| Gaia combined, 532,373 nodes | 26,628.716 | 25,165.249 | −5.50% |
| MicroChess, two openings | 2,957.316 | 2,969.458 | +0.41% |
| Turochamp, two openings | 25.853 | 25.693 | −0.62% |

The Gaia total ranged from 26.619 to 26.631 seconds on the control
and 25.163 to 25.174 seconds on the candidate. Timing includes the
effects of the instrumented binary's layout. The trials cannot attribute
the difference to the codec or predict the precise speed of another link.

## Signed updates and recovery

The six update sessions with an emulated P4 and C6 passed all 97 checks.
They used the harness's three instrumented images and test key. The
installer refused the wrong chip revision, installed and confirmed
0.1.1, then restored and confirmed 0.1.1 after repeated startup failures
in 0.1.2. It also rejected a different, correctly signed older image
substituted on the virtual card.

The final session interrupted writing after 16 of 217 blocks. As expected
with the single factory partition, the flash contained the first MiB of
the new image followed by old data. The bootloader found no bootable
application. Recovery from a failed start requires an intact application.
An interrupted overwrite still needs an external reflash.

## Reproduction

Activate the [firmware dependencies](../../../boards/corep4x/README.md)
and install GNU binutils and the zstd CLI for the inventory. From
`boards/corep4x`, run the following in each worktree. Use the #371
inventory script for either ELF with its matching Web build outputs.

```sh
femto-cargo build --release --locked
release=target/riscv32imafc-esp-espidf/release
espflash save-image -S --chip esp32p4 --flash-size 16mb \
  --bootloader "$release/bootloader.bin" --partition-table partitions.csv \
  --partition-table-offset 0x9000 "$release/femtochess" target/application.bin
python3 size_report.py "$release/femtochess" target/application.bin --inventory
python3 -m unittest test_pack
```

Add `--levels` to the inventory command for the final release to repeat
the complete sweep. The default must reproduce the linked bytes exactly.
The separate-stream estimates in the inventory use level 19 and a 128 KiB
window throughout for comparison with the historical study.

For the first intermediate result use level 19 and the control's Web
build script and dependencies with the archive implementation. For the
second, build with Zopfli at the same archive level. Use a separate merged
image for booting. For the instrumented scenarios, follow the
[emulator setup](../../book/board/emulator.md) and run
`tools/esp-emu/run.py --scenario tutor --no-radio` and
`tools/esp-emu/run.py --scenario update` from the repository root.

The physical long-game trial stopped after 18 plies on the control.
It gives no paired result for UI responsiveness, heap minima, largest
blocks or stack margins with Maia, Gaia, tutor and sound together.
Power cycling, changing languages during Web access, signed updates
and recovery also remain unverified on hardware.
