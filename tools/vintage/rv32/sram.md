# CoreP4X memory budget for the 68k JIT

## Experimental 32 KiB code cache

The `m68k-jit-sram` feature selects a 32 KiB arena in internal SRAM.
**Development only.** Its ESP-IDF settings make all internal SRAM and
PSRAM executable, including stacks. Keep the standard settings for releases.
The normal `m68k-jit` feature uses 2 KiB of scratchpad with memory protection.

Run the [board emulator](../../../boards/corep4x/README.md) from the
repository root. The runner builds in a separate `target/jit32` directory.
Use `--m68k-jit` for the protected comparison build.

```sh
python3 tools/esp-emu/run.py --scenario game --m68k-jit-sram --pie-check \
    --genius "$FEMTOCHESS_ROMS/gen32.zip" --out target/esp-emu/jit32
```

To compile the development firmware for the board, run the following in
`boards/corep4x`. Keep the override local to this command. The build checks
the resolved ESP-IDF settings in both directions.

```sh
ESP_IDF_SDKCONFIG_DEFAULTS='sdkconfig.defaults;sdkconfig.jit-sram' \
    cargo build --release --target-dir target/jit32 --features m68k-jit-sram
```

The linker reserves the arena in `.noinit.jit` before the heap. Each new
entry is written back in whole cache lines under the program lock. The
calling core executes `fence.i` before each call. A full arena or a failed
writeback sends the trace to the interpreter. The log reports a new trace
only after its first native call returns.

The same build enables [linked code](README.md#linked-code-on-the-68020-68030-and-68040).
The 32 KiB reservation is for loop traces. The separate region compiler
initially requests 768 KiB per 16 KiB guest region, 1,020 KiB per 32 KiB
region or 192 KiB per 4 KiB ROM page, plus label fixups and guard sites.
It publishes an immutable, cache-line-aligned copy in PSRAM, then drops
the temporary buffer. Published code is capped at 1,020 KiB per region.
Snapshots share the image and a saved copy of the translated guest text.
The last owner releases them. The protected build has no PSRAM publisher.

The 1.Na3 games in esp-emu gave the following sizes before rounding.
V7 reached four ROM pages during the complete game. The shorter Linux
measurement used only three.

| Machine | Main image (bytes) | ROM page images (bytes) | Saved text |
| --- | ---: | ---: | ---: |
| V7 | 646,544 | 87,484 + 124,508 + 139,168 + 143,472 | 32 KiB |
| V10, V11 | 647,396 | 0 | 16 KiB |
| Lyon Tournament 8 MiB | 970,712 | 0 | 32 KiB |

### Validation

In the CoreP4X release ELF with ESP-IDF 6.1.1 the SRAM arena occupies
`0x4ff39fc0..0x4ff41fc0`. The start of the heap moves by exactly 32 KiB.
With linked regions the application image is 15,564,976 bytes out of
16,646,144 available. The protected `m68k-jit` image is 15,468,240 bytes.
On the emulated P4 the Genius game returned from four native calls at
offsets 0, 252, 504 and 756, then saved the expected game. This workload
uses only 1,008 bytes and cannot establish a speedup from the larger cache.

With the C6 and `--pie-check`, esp-emu 1.6.0 also completed Wi-Fi,
SNTP, HTTPS, the mDNS query and the BLE board read. The internal heap
reached a low of 101 KiB free. At 55 seconds it had 121 KiB free with
a largest block of 66 KiB. That leaves little room for fragmentation
if another 64 KiB stack is needed.

A separate RV32 QEMU test used the board's call gate with synthetic
programs and a stub for `esp_cache_msync`. It rejected a failed writeback,
ran 130 programs of 252 bytes, rejected a 12-byte entry with 8 bytes left,
ran an 8-byte entry to fill the arena exactly, rejected another entry
and reused all 130 earlier programs. Physical cache coherence on the two
P4 cores still needs a hardware test.

## What the firmware can execute

The normal release ELF places the end of executable internal SRAM at
`_iram_text_end = 0x4ff35580` and starts the heap at `0x4ff3fe60`. On our
P4 revision 3 build, ESP-IDF locks the instruction region read/execute and
the data region read/write, including the uncached mappings. A linker
reservation in the data region cannot run machine code. A function linked
into IRAM can run there but the translator cannot rewrite it.

The [ESP-IDF memory protection option](https://docs.espressif.com/projects/esp-idf/en/stable/esp32p4/api-reference/kconfig-reference.html#config-esp-system-memprot)
also determines whether the heap offers `MALLOC_CAP_EXEC`. Running the
project's Kconfig generator on a separate configuration with
`CONFIG_ESP_SYSTEM_MEMPROT` off produced `CONFIG_HEAP_HAS_EXEC_HEAP=y`.
This is a build-time choice. ESP-IDF still programs and locks PMP entries.
The alternate configuration gives read/write/execute permission to the
whole internal SRAM region and the PSRAM mappings, including ordinary
data and stacks. It creates no extra RAM.

The 8 KiB SPM is separate. Its first 5,640 bytes include the current
2,048-byte JIT arena. Doubling that arena would leave 504 bytes for the SPM
heap, given the same linked code and alignment. The 128 KiB configured by
`CONFIG_SPIRAM_MALLOC_RESERVE_INTERNAL` serves internal and DMA allocations
and is already part of the internal heap budget.

For version-specific details see the installed SDK's
`components/esp_hw_support/port/esp32p4/cpu_region_protect.c`,
`components/heap/port/esp32p4/memory_layout.c` and `components/heap/Kconfig`.

## Baseline study with memory protection enabled

These measurements use `2eeece9`, ESP-IDF 6.1.1 and esp-emu 1.6.0 with
the P4, 32 MiB of PSRAM and the C6. The game used four 252-byte entries
in the existing 2 KiB scratchpad arena.

Each test image adds a 64-byte-aligned, uninitialized data section before
the heap. The heap start moved by exactly the requested amount. The JIT
kept its original SPM arena. All four runs played the Genius game including
takeback, with replies e5, exd4 and Nc6. All saved the game to the card
and returned the board position over BLE. The 128 KiB run lost the Wi-Fi
service during startup.

The table uses the first `running` sample after the game, about 29 seconds
of simulated time from boot. The low watermark covers startup through that
sample. The largest block is a snapshot. All sizes are in KiB.

| Reserved | Emulator ELF heap start | Free | Low watermark | Largest block | Wi-Fi thread |
| ---: | --- | ---: | ---: | ---: | --- |
| 0 | `0x4ff3f790` | 136 | 135 | 102 | Started |
| 32 | `0x4ff47790` | 104 | 103 | 70 | Started |
| 64 | `0x4ff4f790` | 72 | 71 | 39 | Started |
| 128 | `0x4ff5f790` | 26 | 25 | 14 | Failed with ENOMEM |

The 128 KiB row reflects fewer running services. In the 64 KiB run the
largest free block was smaller than the 64 KiB internal stack of a new
engine thread. Starting the engine again could depend on which allocations
are released first. The reports use `MALLOC_CAP_INTERNAL`, which includes
several memory types. They give no guarantee of a contiguous executable
allocation. The test only checks Wi-Fi thread creation and association.
Even the control run timed out waiting for a DHCP address without
`pie-check`. Test with full networking, engine changes and physical
hardware before committing to a permanent reservation.

### Reproduce the baseline study

Use the [board emulator setup](../../../boards/corep4x/README.md) with
the C6, board parts and e-board already built. Run from the repository root.
The commands link a temporary object for each size and restore the usual
release build at the end. Use the same Genius ZIP for each run.

```bash
set -eu
work=$(mktemp -d)
board=boards/corep4x
gcc=$(echo "$board"/.embuild/espressif/tools/riscv32-esp-elf/*/*/bin/riscv32-esp-elf-gcc)
for k in 0 32 64 128; do
    if [ "$k" = 0 ]; then
        (cd "$board" && cargo build --release --features emu,m68k-jit)
    else
        printf '.section .noinit.sramstudy,"aw",@nobits\n.balign 64\n.global sram_study\nsram_study:\n.space %s\n.size sram_study, .-sram_study\n' "$((k*1024))" |
            "$gcc" -march=rv32imafc -mabi=ilp32f -x assembler -c -o "$work/$k.o" -
        (cd "$board" && cargo rustc --release --features emu,m68k-jit --bin femtochess -- \
            -C link-arg=-Wl,-u,sram_study -C link-arg="$work/$k.o")
    fi
    nm -S "$board/target/riscv32imafc-esp-espidf/release/femtochess" |
        grep -E ' (sram_study|_heap_start|_iram_text_end)$'
    python3 tools/esp-emu/run.py --scenario game --no-build --m68k-jit --seconds 350 \
        --genius "$FEMTOCHESS_ROMS/gen32.zip" --out "$work/run-$k"
    grep -a -m1 'running: internal RAM' "$work/run-$k/p4.log"
done
(cd "$board" && cargo build --release --features m68k-jit)
```
