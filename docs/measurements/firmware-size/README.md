# CoreP4X firmware size, 28 December 2026

For the integrated release and its memory cost, see the
[production measurements for #371](production.md). The study below
describes the earlier baseline and prototypes.

At `3d89bc4961da` (0.3.0), the standard release application takes
**14,531,344 of 16,646,144 bytes** in the factory partition (87.30%).
That leaves 2,114,800 bytes (2.02 MiB). The full installation image also
contains the bootloader, partition table and padding. The ELF contains
symbols and address gaps. Only the application image matters for this limit.

**First choice for more room** — compress the six Fluent files at build
time and restore only a requested language, preserving the existing English
fallback. The six files account for over half a megabyte of flash. The
[archive experiment](translations.md) recovers them byte for byte and
compares costs. All measurements here keep every feature, font, language,
machine, JIT, log level and certificate. No additional file on the SD card
is required. No runtime change has been applied to the release.

## Inventory

The three groups sum to the application size. Code attribution uses the
first namespace in each demangled symbol. LTO, generics and inlining
move costs between components. The section totals are exact.

| Flash contents | Bytes | Share |
|---|---:|---:|
| Code in `.flash.text` | 10,872,648 | 74.82% |
| Constants and resources in `.flash.rodata` | 3,545,976 | 24.40% |
| Other loaded sections and image overhead | 112,720 | 0.78% |

The last row includes 87,958 bytes of IRAM code, 20,218 of initialised
DRAM and 4,544 of other sections and packaging. The 5,409,648 bytes
restored to PSRAM and the 2 MiB JIT arena are separate RAM reservations.

| Within flash code | Approximate bytes |
|---|---:|
| Vintage machines, CPU cores, devices, m68k and RV32 | 4,820,758 |
| UI, UI model, Slint core, API and software renderer | 2,026,594 |
| Rust core, std and alloc | 980,642 |
| Native functions and names without a namespace | 939,472 |
| Firmware, application and game core | 580,858 |
| Web, Lichess and update | 239,728 |
| Gaia, Maia, NN and shakmaty | 232,198 |
| Other code, including serialisation, audio and protocol libraries | 1,052,398 |

Vintage accounts for a third of the entire image. Of that code,
3,178,552 bytes are attributed to `femtochess_retro`, 1,146,456 to
`femtochess_retro_cpu` and 445,722 to `m68k`. Code executes directly
from flash. Compressing the installer would save download bytes only.
The release already uses fat LTO, a single codegen unit and size optimisation
outside selected speed-sensitive crates. Any attempt to share more
machine code or change those overrides needs the golden games and speed
checks on hardware. No such gain is included here.

The clearest place to investigate code size is the per-machine
specialisation of [Follower](../../../crates/retro/src/follow.rs) and
[Opponent](../../../crates/retro/src/opponent.rs). The four largest method
families alone account for 1,270,300 bytes within the vintage subtotal.

| Method | Linked symbols | Bytes |
|---|---:|---:|
| `Follower::enter` | 105 | 422,578 |
| `Opponent::go` | 106 | 385,944 |
| `Follower::rested` | 105 | 252,836 |
| `Follower::attempt` | 105 | 208,942 |

These versions include different inlined machine operations. Only a
fraction may be shareable. First isolate common decisions about the
game history, clocks and search result from the generic machine calls.
Keep CPU dispatch and the JIT hot paths specialised. Check takebacks,
interrupted search and live play, and compare cycles and stack use before
making any change permanent.

| Within read-only data | Bytes |
|---|---:|
| DEFLATE payload including glyph dimensions and CRC | 1,017,657 |
| Six Fluent sources | 621,967 |
| 72 Web bodies, already gzip | 282,830 |
| Contiguous SDK data range containing diagnostics, names and descriptors | 229,760 |
| Three additional integer tables in Gaia and shakmaty | 147,456 |
| ROM identifiers, machines and programme records (three largest arrays) | 120,088 |
| ESP-IDF certificate bundle | 66,137 |
| Slint glyph metrics | 36,540 |
| Voice commands and recording prompts in `lines.json` | 26,472 |
| Other tables, literals, descriptors and alignment | 997,069 |

The SDK range is an estimate from the adjacent symbols at 0x40ba9aa0
and 0x40be1c20 and sampled contents. Some strings are needed before
PSRAM and during faults. Leave this range alone. The catalogue holds
metadata. ROMs, voices and large engine models live outside this image.
The catalogue arrays and Slint metrics include addresses that need
relocation. Their compressed lengths alone would overstate usable savings.

## A single archive

These are **host measurements of payloads**. They include the seek table
and dictionary data. They exclude the firmware code needed to read the
archive and any alignment changes. Each row is an alternative.

| Resources included | Current bytes | Indexed Zstd bytes | Gross saving |
|---|---:|---:|---:|
| Glyphs, five packed tables and six languages | 1,639,624 | 946,611 | 693,013 |
| Same plus three further integer tables | 1,787,080 | 990,918 | 796,162 |
| Same base plus the 72 Web files from their original bytes | 1,922,454 | 1,194,424 | 728,030 |
| Same base plus the 72 Web files kept in gzip | 1,922,454 | 1,230,953 | 691,501 |

The first archive has eight independently addressable frames. The first
two hold the existing header and the DEFLATE payload after inflation,
before reversing the raster filter. The remaining six use the English
dictionary described in [the language experiment](translations.md).
The header and rasters can be decoded at boot. Each other language can
then be fetched using only the dictionary frame and its own frame.
pyzstd read every frame in reverse order and matched its source bytes.

For the second row, append Gaia's `CUCKOO` and `BETWEEN_BB` and
shakmaty's `RAYS` to the uncompressed second frame, in that order. The
cost is a further 147,456 bytes (144 KiB) of permanent PSRAM. Integration
would need linker assertions on sizes and addresses, CRC coverage and a
check that no consumer reads those tables before restoration.

For the third row, train a 48 KiB dictionary on 2,048-byte chunks of
the original Web files in lexical order of the generated gzip filenames.
Append the dictionary as a compressed frame and each Web file in its own
frame using that dictionary. This adds 35,017 bytes of savings over
the base archive. The current HTTP path serves gzip directly from flash.
These frames require server-side decoding for clients that need the
original data. Allow for concurrent requests, first-load latency, ETags
and compatibility. Compressing existing gzip files again increases size.
The simpler Web option is Zopfli (15 iterations) at build time. Its 72
gzip responses total 266,168 bytes, a saving of 16,662 with the same
content encoding. Every decompressed body matched.

The voice prompts alone would take 7,252 bytes with Zstd, saving 19,220
before integration. Compressing the 66,137-byte certificate bundle would
save only 14,231 and introduce a lifetime dependency for TLS. Keep the
bundle and the SDK's early-boot resources directly available.

## Release images and boot tests

Two normal builds from the same worktree, ESP-IDF 6.1.1, the board's
pinned nightly, default features and the 256 KiB L2 configuration.
The second enables only the existing `assets-zstd` switch. Both run the
same production startup code with no `emu` feature.

| Build | Application bytes | Packed bytes | Free bytes |
|---|---:|---:|---:|
| Standard DEFLATE | 14,531,344 | 1,017,657 | 2,114,800 |
| Zstd level 19, 128 KiB window | 14,413,440 | 847,757 | 2,232,704 |

The **measured net saving is 117,904 bytes**. The stream saved 169,900
bytes. Flash code grew by 38,184, other constants by 13,804 and packaging
by 8. The 5,409,648 restored bytes match between builds after undoing the
glyph filter, including 3,641,675 bytes of raster data, alignment and the
five tables. Both CRCs were `0x90f86f2c`. The uncompressed header and
dimensions occupy 3,642 bytes in each payload.

| Boot payload | Payload bytes | Restore ms | Minimum free PSRAM at bring-up, KiB |
|---|---:|---:|---:|
| DEFLATE, zlib 9 | 1,017,657 | 410 | 24,411 |
| DEFLATE, Zopfli 5 iterations | 962,565 | 417 | 24,411 |
| Zstd 128 KiB | 847,757 | 802 | 24,411 |
| Zstd 512 KiB | 732,148 | 719 | 23,804 |
| Zstd 1 MiB | 713,433 | 700 | 23,011 |

These are single observations in esp-emu 1.6.0 with the two virtual
I²C parts, no SD card or C6 radio. The radio retries are expected. The
test stops after checking restoration, bring-up and the display log.
The three encoder experiments used copies of the corresponding release
ELF with a shorter stream substituted in `.flash.rodata`, zero padding to
keep every address fixed, and a fresh espflash image. Their payload sizes
exclude that padding. Only the two builds in the preceding table measure
a reduction of the entire application.

All five runs passed the firmware CRC, logged the display at about
3.82 s, and had 24,411 KiB PSRAM and 152 KiB DMA-capable internal memory
free at bring-up. The DMA low-water mark was 115 KiB. Restoration overlaps
driver initialisation. These low-water marks cover all startup work to
that point and cannot isolate the decoder's allocations. A 2 MiB Zstd
window saved just 3,089 more bytes than 1 MiB in a host compression test.

## What to try first

* **Zstd with a single indexed archive** — try a 512 KiB window on the
  boot frame and 128 KiB on the others. The measured archive is 832,540
  bytes for the header, rasters, five tables and six languages. Subtract
  it from the standard 1,639,624 bytes and allow the observed 51,996
  bytes for the existing Zstd switch. That gives **755,088 bytes** of
  potential savings before the archive reader, dictionary handling and
  linker effects. The 1 MiB window gives 774,438 on the same basis,
  trading another 793 KiB of startup PSRAM headroom for 19,350 bytes of
  flash. Keep Web gzip separate. A 512 KiB boot frame including the three
  additional integer tables gave an 876,789-byte archive, or 858,295
  potential savings with their original flash space counted. Only
  consider that after measuring the permanent PSRAM cost in a long game.
* **Lower temporary memory use** — Zopfli on the existing payload, the
  six independent languages and Web files offers 55,092 + 479,615 +
  16,662 = **551,369 bytes** gross, with the decoders already available.
  The language path still needs new runtime code and stack checks.

The estimates overlap. Neither full archive has been integrated into the
firmware. Before choosing a default, test the exact linked image on a
physical CoreP4X, including startup, updates and recovery, cold language
changes and fallback, Web access and a long tutor session with Maia and
Gaia. Recheck internal DMA memory, PSRAM, thread stacks and screen
responsiveness. The PC archive tests and emulated boots cover only parts
of that work.

## Reproduce the inventory

Use the study revision `1067ac8e` for the two historical configurations.
From `boards/corep4x`, with GNU binutils, espflash and zstd on PATH.
Run the following twice, adding `--features assets-zstd` to the build
command on the second pass. Keep the first report before rebuilding.

```sh
femto-cargo build --release --locked
release=target/riscv32imafc-esp-espidf/release
espflash save-image --chip esp32p4 --flash-size 16mb \
  --bootloader "$release/bootloader.bin" --partition-table partitions.csv \
  --partition-table-offset 0x9000 "$release/femtochess" target/application.bin
python3 size_report.py "$release/femtochess" target/application.bin
python3 -m unittest test_pack
```

[The inventory tool](../../../boards/corep4x/size_report.py) checks for
the ELF's flash code and constants in the application, ignores uninitialised
sections and counts overlapping code symbols once. It checks which generated
gzip files are present, finds the original Fluent sources and compares
separate zlib and Zstd streams. It also measures individual large tables
without assuming they can safely be moved. Use the same source revision
and Cargo outputs as the image.
