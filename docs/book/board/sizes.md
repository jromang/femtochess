# Sizes and measurements

## Size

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
See [compressed resources](memory.md#compressed-resources).

### Earlier size measurements before compression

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

## Zba, Zbb and Zbs in the Rust (#195)

**The flags.** The rustflags of `.cargo/config.toml` have `-C target-feature=+zba,+zbb,+zbs`, the
bit-manipulation extensions the ESP32-P4 has from revision v3, the only one this firmware accepts
(`CONFIG_ESP32P4_REV_MIN_300`), and with which ESP-IDF builds its C since v6.1.1 ([Building](https://github.com/jromang/femtochess/blob/main/boards/corep4x/README.md#building)). rustc and LLVM take them for `riscv32imafc-esp-espidf` without a warning, and
`build-std` builds std, core, alloc and compiler_builtins with them as every other crate: the 160
rustc commands of a verbose build for the target all carry the flag (gaiachess, shakmaty, ours,
std's crates). The PIE's kernels, in assembly, and the C components are ESP-IDF's to build, as
before.

**What LLVM makes of them** (`riscv32-esp-elf-objdump -d` of the ELF, each function by its
symbol): 39,771 of these instructions in the Rust, none before (the C had 4,791 already); the
Rust's code 3.1 % shorter (53,796 instructions fewer) and the image 109 KB smaller ([Size](#size)):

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

What only the board can tell: that the chip runs them ([Engine checks on the board](bring-up-engines.md)), and Gaia's
nodes a second (#81), which these counts do not give (the caches, the PSRAM).
