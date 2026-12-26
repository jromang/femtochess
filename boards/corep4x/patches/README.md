# The changes made to ESP-IDF

FemtoChess builds against **ESP-IDF 6.1.1** (`ESP_IDF_VERSION` in `.cargo/config.toml`) with the
patches of this folder. The installed ESP-IDF is never edited: [`apply.cmake`](apply.cmake) applies
each patch to copies in the build folder, which the components of `components/` compile in place of
the originals. Each patch says at its top what it is for, where it comes from and what would let us
drop it.

| Patch | For | Applied by | Upstream |
|---|---|---|---|
| `0001-hal-start-l1-data-cache-on-strategy-0` | The board restarts at random as it starts | `femtochess_cache` | [#19369](https://github.com/espressif/esp-idf/issues/19369), open: Espressif's own draft |
| `0002-detect-and-break-cache-stalls` | The same, once the application runs | `femtochess_cache` | The same |
| `0003-protect-the-jit-arenas` | The vintage machines' translated code | `femtochess_jit` | A hook for the application's memory regions could be proposed |
| `0004-enable-exfat` | SDXC cards as they are sold | `femtochess_fatfs` | Left to each project on purpose |
| `0005-keep-thread-data-until-the-destructors-ran` | Each thread that ended left 184 bytes or more of internal RAM behind | `femtochess_pthread` | Fixed in Rust 1.101 ([#163799](https://github.com/rust-lang/rust/pull/163799)); [#19697](https://github.com/espressif/esp-idf/pull/19697) is open |
| `0006-start-spi-once-the-dma-has-data` | Reads of the SD card fail while SHA or AES reads the PSRAM | `femtochess_spi` | Fixed on `release/v6.1` after 6.1.1 ([eff2a888fb](https://github.com/espressif/esp-idf/commit/eff2a888fbc8defa1380a0c8e8148827b093254d)) |

The `index` lines of a patch hold the git hash of the files it was made for. With any other file the
build stops: a patch is never applied to something it was not reviewed against.

Two other places depend on ESP-IDF's internals without changing its sources:

- `pack.py` rewrites the linker script that ESP-IDF generated, and stops when it does not find what
  it expects;
- `components/femtochess_flasher` includes ESP-IDF's private headers to write the flash.

## Moving to another ESP-IDF

1. Read the release notes and the [migration guide](https://docs.espressif.com/projects/esp-idf/en/latest/esp32p4/migration-guides/index.html).
2. Is #19369 fixed in it? Then 0001, 0002 and `components/femtochess_cache` go.
3. In a clone of ESP-IDF at the new tag, for each patch that stays: `git apply --3way <patch>`.
   Read each file as a whole, not only the lines that moved: the patch may apply and be wrong.
   - 0002: every loop that waits for the other core, every path into and out of light sleep;
   - 0003: the numbers of the PMP entries, those the bootloader locks, the P4's errata;
   - 0004: `ffconf.h` may have a new option that the exFAT code reads;
   - 0005: goes with a nightly of 24 October 2026 or later, or an ESP-IDF that has #19697;
   - 0006: goes with an ESP-IDF that has eff2a888fb (`SPI_LL_SUPPORT_FD_TX_WAIT_DMA` in `spi_ll.h`).
4. Write the patch again with its header, then `git diff --full-index -- <its files>`.
5. Change `ESP_IDF_VERSION`, delete `target/`, and build. `pack.py` and the components' own checks
   stop the build where they no longer recognise ESP-IDF.
6. `python3 tests/cache/run.py target` and `cargo xtask firmware`.
7. On a CoreP4X: `check_boot.py` for 100 restarts, a game against a vintage machine, a card in FAT32
   and one in exFAT, an update installed from the card.
8. Compare the image's size and the free memory with those of the last release
   (`docs/book/board/sizes.md`).

### Dry run of 25 December 2026

Steps 1 to 3 were followed without changing version:

| ESP-IDF | 0001 | 0002 | 0003 | 0004 |
|---|---|---|---|---|
| `release/v6.1`, after 6.1.1 | applies | `sleep_modes.c` changed around the light sleep | applies | applies |
| `v6.2-beta1` | `cache_hal.c` moved | `sleep_modes.c` moved | `cpu_region_protect.c` changed in the two RAM sections | applies |

#19369 is still open, so the next 6.1 release needs 0002 to be reviewed, and 6.2 the first three.

## exFAT

FatFs's code is free to use, exFAT code included. The format itself is another matter: Microsoft
[licenses exFAT](https://www.microsoft.com/en-us/legal/intellectualproperty/mtl/exfat-licensing.aspx)
to makers of devices. In 2019 it [published the specification](https://opensource.microsoft.com/blog/2019/08/28/exfat-linux-kernel/)
and backed exFAT in the Linux kernel; that commitment is about Linux, not about other
implementations such as FatFs. This is why ESP-IDF ships with exFAT off and asks each project to
[review the question](https://docs.espressif.com/projects/esp-idf/en/v6.1.1/esp32p4/api-reference/storage/fatfs.html).

FemtoChess keeps it: [the decision](../../../docs/adr/0006-exfat.md). Leaving 0004 out gives a
firmware that reads FAT32 only.
