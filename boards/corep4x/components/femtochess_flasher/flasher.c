/*
 * FemtoChess's flasher (#58): writes a new firmware image over the application's only partition,
 * `factory`, from the PSRAM where it was read and checked, then restarts the chip. FemtoChess's
 * own code (GPL-3.0-or-later, as the firmware); it calls ESP-IDF v6.1.1's flash driver, HAL and
 * ROM (Apache-2.0). The firmware's Rust (boards/corep4x/src/install.rs) reads the image from the
 * card, checks its signed manifest, its SHA-256 and its header, draws the screen, and calls
 * `fc_flasher_install` (prepare.c), which checks what it is given and calls `fc_flasher_run`
 * here: from then on there is no way back, and a power cut leaves a half-written partition that
 * only a reflash over USB repairs (the developer's choice: one application slot, #148).
 *
 * How it writes, and why so (ESP-IDF v6.1.1, the ESP32-P4 at chip revision v3):
 *
 * - **Not the ROM's legacy functions.** `esp_rom_spiflash_erase_block`/`_write` take their chip's
 *   description from `rom_spiflash_legacy_data`, a pointer at 0x4ffbffe8, in the region ESP-IDF
 *   gives the heap once the scheduler runs (heap/port/esp32p4/memory_layout.c: the region from
 *   APP_USABLE_DIRAM_END to SOC_DRAM_HIGH, `startup_stack` true); the ROM's header says not to call
 *   them from an application ("Please do not call this function in SDK"), and they program 32
 *   bytes a command. Instead, ESP-IDF's own driver, the one the NVS writes with: `esp_flash_*` on
 *   `esp_flash_default_chip`. With SPI_FLASH_PLACE_FUNCTIONS_IN_IRAM (the default, which only the
 *   flash's auto-suspend makes optional) its API, its chip drivers, its SPI1 host and the HAL are
 *   in IRAM (spi_flash/linker.lf), as they must be for the NVS. Its OS hooks are this file's (as
 *   `esp_flash_app_disable_os_functions` gives the panic handler its no-OS ones,
 *   spi_flash_os_func_noos.c). Two functions of its SPI1 host's driver are the exception:
 *   `supports_direct_read` and `supports_direct_write` (esp_hal_mspi/spi_flash_hal.c, which
 *   spi_flash/linker.lf does not place in IRAM), which `esp_flash_read`/`_write` call before
 *   their `start` hook, the cache still on. Once the block that holds them is rewritten, the new
 *   image's bytes run in their place (under esp-emu, an illegal instruction after the 211th of
 *   218 blocks, when the two images' layouts differed). The flasher therefore works with a copy
 *   of that driver in internal RAM, those two replaced by `fc_flasher_direct`, and prepare.c
 *   checks that every other function of that driver, and every one of the chip's driver, runs
 *   from IRAM or ROM. Nothing else changes: the driver uses a buffer in internal RAM directly
 *   whatever those two answer (`direct |= esp_ptr_in_dram(buffer)`), and the flasher's is one.
 *   After each write the driver invalidates the cache's copy of the pages it changed
 *   (`spi_flash_check_and_flush_cache`), which reads `g_rom_flashchip.chip_size` through that
 *   same ROM pointer: prepare.c checks that it still holds the flash's size before the point of
 *   no return.
 *
 * - **The caches and the PSRAM.** The P4's flash and PSRAM have their own MSPI controllers
 *   (soc_caps.h: SOC_PSRAM_MEMSPI_IS_INDEPENDENT), behind one cache: L1 and L2 for the external
 *   memory, and L1 for the internal memory too (SOC_CACHE_INTERNAL_MEM_VIA_L1CACHE). ESP-IDF itself
 *   keeps that cache on during an erase or a write when no flash page is mapped (a firmware that
 *   runs from PSRAM, spi_flash_os_func_app.c `spi1_start`: "cache accesses go to PSRAM/RAM, not
 *   flash"): reading the PSRAM does not touch the flash. This firmware runs from the flash, so
 *   ESP-IDF suspends the external memory's cache around each operation (cache_utils.c,
 *   `esp_cache_suspend_ext_mem_cache`, which first writes the internal memory's lines back), and
 *   so does the flasher: its `start` hook suspends that cache, its `end` hook resumes it. Each 64 KB
 *   block is therefore copied from the PSRAM into an internal buffer while the cache runs and the
 *   flash is idle, then erased and written from that buffer with the cache suspended. Nothing
 *   relies on reading the PSRAM during a write.
 *
 * - **Nothing else runs.** All interrupts off on this core (not only those outside IRAM, as for
 *   ESP-IDF's own writes: nothing is to run again); the other core stalled (`esp_cpu_stall`, as the
 *   panic handler and `esp_restart_noos` stall it); the branch predictor off (its speculative
 *   fetches would reach the flash through a suspended cache, cache_utils.c). No instruction is
 *   fetched from the flash again: this file is placed in IRAM and its data in DRAM (linker.lf),
 *   built without jump tables nor hidden calls to memcpy (CMakeLists.txt), and calls only the ROM
 *   (`esp_rom_delay_us`, `esp_rom_software_reset_system`) and functions ESP-IDF places in IRAM:
 *   the flash driver above, `esp_cache_suspend/resume_ext_mem_cache` and `cache_hal_*`
 *   (esp_mm/linker.lf, hal/linker.lf), `esp_cpu_stall` (esp_hw_support/linker.lf), `wdt_hal_*`
 *   (the ROM's, or esp_hal_wdt/linker.lf), `esp_timer_get_time` (ESP_TIMER_IN_IRAM). Its stack is the calling
 *   task's, in internal RAM (checked by prepare.c), and its strings are in DRAM.
 *
 * - **The watchdogs.** The task watchdog and the interrupt watchdog are the timer groups' MWDT0
 *   and MWDT1, fed by tasks and interrupts that no longer run: both are disabled, as
 *   `esp_restart_noos` disables them. The RTC watchdog, which the application keeps off
 *   (esp_system/startup_funcs.c, `init_disable_rtc_wdt`), is disabled too, whatever set it since.
 *   Not armed as a safety net: a reset in the middle of the write leaves the same half-written
 *   partition as a hang. (An earlier esp-emu run with it armed for 20 s and fed after each block
 *   reset the chip after 208 of 218 blocks. That was the crash in the host driver's functions left
 *   in the flash, above, which the panic handler ends with an RTC watchdog of its own,
 *   panic.c `esp_panic_handler_enable_rtc_wdt`, not the feed failing.) Nothing can then stop
 *   the write; the flash driver's own timeouts end a wait the flash never ends (an erase that
 *   fails is tried twice more, then the check finds it).
 * - **The screen.** ESP-IDF's DPI driver (esp_lcd/dsi/esp_lcd_panel_dpi.c) feeds the panel from
 *   its frame buffer in PSRAM with the DW-GDMA, one block a frame, which its interrupt starts again
 *   at each frame's end (`mipi_dsi_dma_trans_done_cb`). With the interrupts off, the panel would
 *   get no frame after the one under way. So the flasher restarts that channel itself, as the
 *   interrupt would, on the frame buffer shown, with a link list item of its own, whenever it finds
 *   it idle. It must look often: past the 5 ms of a frame's vertical blanking the DSI bridge has
 *   nothing to send, and the panel turns blue. Most of the time goes in the flash's erases and
 *   writes, where the SPI1 controller itself waits for the chip: the command ends once the chip is
 *   idle, 90 ms later for a block's erase, and the driver's `delay_us` hook is not called (esp-emu
 *   does call it). So the wait for a command, the host driver's `poll_cmd_done`, is the
 *   flasher's, and looks at the DMA at each turn. The console's wait and the hash do too. The DMA reads the PSRAM over AXI, not through the CPU's cache. The
 *   progress bar is copied into that frame buffer from the same screen drawn with a full bar,
 *   between blocks (the cache on), and written back from the cache for the DMA to see.
 *
 * - **The end.** The partition is read back (`esp_flash_read`) and hashed here, in software, in
 *   IRAM (the ROM's `ets_sha_*` would drive the SHA accelerator, whose clock and lock are ESP-IDF's
 *   driver's). The same SHA-256 as the image's: the chip reset (`esp_rom_software_reset_system`,
 *   as the brownout handler resets it). Another: the image is
 *   written once more, checked, and the chip reset whatever the second check says.
 *
 * Never an eFuse, never the bootloader, the partition table or the NVS: only the blocks of the
 * `factory` partition the image covers ([offset, offset + its size rounded up to 64 KB)), within
 * the partition prepare.c checked against the partition table.
 */
#include <stdbool.h>
#include <stdint.h>

#include "esp_attr.h"
#include "esp_cpu.h"
#include "esp_flash.h"
#include "esp_flash_chips/esp_flash_types.h"
#include "esp_private/esp_cache_private.h"
#include "esp_private/systimer.h"
#include "esp_rom_sys.h"
#include "esp_timer.h"
#include "hal/cache_hal.h"
#include "hal/dw_gdma_ll.h"
#include "hal/spi_flash_hal.h"
#include "hal/spimem_flash_ll.h"
#include "hal/systimer_ll.h"
#include "hal/usb_serial_jtag_ll.h"
#include "hal/wdt_hal.h"
#include "riscv/rv_utils.h"
#include "soc/timer_group_struct.h"

#include "flasher.h"

/* The progress bar's line on the console: at most so many lines while writing. */
#define FC_LOG_EVERY 16

/* What is hashed between two looks at the panel's DMA. */
#define FC_HASH_PART 1024

/* The flasher at work, for the functions that are not given it: from the point of no return. */
static DRAM_ATTR fc_flasher_t *s_running;

static IRAM_ATTR void keep_panel(fc_flasher_t *f);

/* ------------------------------------------------------------------------------------------- */
/* The console: the USB-Serial/JTAG port's FIFO, written directly (its driver's interrupt no
 * longer runs). A host that does not read it loses the lines, after a bounded wait, the panel kept
 * meanwhile. */

static DRAM_ATTR char s_line[120];

static IRAM_ATTR void console_write(const char *text, uint32_t len)
{
    uint32_t idle = 0;
    while (len > 0 && idle < 20000) {
        if (usb_serial_jtag_ll_txfifo_writable()) {
            int written = usb_serial_jtag_ll_write_txfifo((const uint8_t *)text, len);
            if (written > 0) {
                text += written;
                len -= (uint32_t)written;
                usb_serial_jtag_ll_txfifo_flush();
                continue;
            }
        }
        esp_rom_delay_us(5);
        keep_panel(s_running);
        idle++;
    }
    usb_serial_jtag_ll_txfifo_flush();
}

/* A line: `text` (in DRAM) with up to three numbers, each where a '#' is, in decimal. */
static IRAM_ATTR void say(const char *text, uint32_t a, uint32_t b, uint32_t c)
{
    uint32_t numbers[3] = {a, b, c};
    uint32_t next = 0;
    uint32_t at = 0;
    const char *prefix = DRAM_STR("flasher: ");
    while (*prefix && at < sizeof(s_line) - 2) {
        s_line[at++] = *prefix++;
    }
    for (; *text && at < sizeof(s_line) - 12; text++) {
        if (*text != '#' || next >= 3) {
            s_line[at++] = *text;
            continue;
        }
        char digits[10];
        uint32_t n = numbers[next++];
        uint32_t count = 0;
        do {
            digits[count++] = (char)('0' + n % 10);
            n /= 10;
        } while (n > 0 && count < sizeof(digits));
        while (count > 0) {
            s_line[at++] = digits[--count];
        }
    }
    s_line[at++] = '\r';
    s_line[at++] = '\n';
    console_write(s_line, at);
}

/* ------------------------------------------------------------------------------------------- */
/* SHA-256 (FIPS 180-4), small, in IRAM. */

static const DRAM_ATTR uint32_t K[64] = {
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
};

typedef struct {
    uint32_t h[8];
    uint8_t block[64];
    uint32_t used;
    uint32_t bytes;
} sha256_t;

static DRAM_ATTR sha256_t s_sha;
static DRAM_ATTR uint32_t s_w[64];

static inline uint32_t ror(uint32_t x, uint32_t n)
{
    return (x >> n) | (x << (32 - n));
}

static IRAM_ATTR void sha256_block(sha256_t *s, const uint8_t *p)
{
    for (int i = 0; i < 16; i++) {
        s_w[i] = ((uint32_t)p[4 * i] << 24) | ((uint32_t)p[4 * i + 1] << 16) | ((uint32_t)p[4 * i + 2] << 8)
                 | (uint32_t)p[4 * i + 3];
    }
    for (int i = 16; i < 64; i++) {
        uint32_t s0 = ror(s_w[i - 15], 7) ^ ror(s_w[i - 15], 18) ^ (s_w[i - 15] >> 3);
        uint32_t s1 = ror(s_w[i - 2], 17) ^ ror(s_w[i - 2], 19) ^ (s_w[i - 2] >> 10);
        s_w[i] = s_w[i - 16] + s0 + s_w[i - 7] + s1;
    }
    uint32_t a = s->h[0], b = s->h[1], c = s->h[2], d = s->h[3];
    uint32_t e = s->h[4], f = s->h[5], g = s->h[6], h = s->h[7];
    for (int i = 0; i < 64; i++) {
        uint32_t t1 = h + (ror(e, 6) ^ ror(e, 11) ^ ror(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + s_w[i];
        uint32_t t2 = (ror(a, 2) ^ ror(a, 13) ^ ror(a, 22)) + ((a & b) ^ (a & c) ^ (b & c));
        h = g;
        g = f;
        f = e;
        e = d + t1;
        d = c;
        c = b;
        b = a;
        a = t1 + t2;
    }
    s->h[0] += a;
    s->h[1] += b;
    s->h[2] += c;
    s->h[3] += d;
    s->h[4] += e;
    s->h[5] += f;
    s->h[6] += g;
    s->h[7] += h;
}

static IRAM_ATTR void sha256_start(sha256_t *s)
{
    s->h[0] = 0x6a09e667;
    s->h[1] = 0xbb67ae85;
    s->h[2] = 0x3c6ef372;
    s->h[3] = 0xa54ff53a;
    s->h[4] = 0x510e527f;
    s->h[5] = 0x9b05688c;
    s->h[6] = 0x1f83d9ab;
    s->h[7] = 0x5be0cd19;
    s->used = 0;
    s->bytes = 0;
}

static IRAM_ATTR void sha256_add(sha256_t *s, const uint8_t *data, uint32_t len)
{
    s->bytes += len;
    while (len > 0) {
        if (s->used == 0 && len >= 64) {
            sha256_block(s, data);
            data += 64;
            len -= 64;
            continue;
        }
        s->block[s->used++] = *data++;
        len--;
        if (s->used == 64) {
            sha256_block(s, s->block);
            s->used = 0;
        }
    }
}

/* Ends the hash; whether it is `expected`. Images under 512 MB: the length in bits fits 32 bits. */
static IRAM_ATTR bool sha256_is(sha256_t *s, const uint8_t expected[32])
{
    uint32_t bits_hi = s->bytes >> 29;
    uint32_t bits_lo = s->bytes << 3;
    s->block[s->used++] = 0x80;
    if (s->used > 56) {
        while (s->used < 64) {
            s->block[s->used++] = 0;
        }
        sha256_block(s, s->block);
        s->used = 0;
    }
    while (s->used < 56) {
        s->block[s->used++] = 0;
    }
    for (int i = 0; i < 4; i++) {
        s->block[56 + i] = (uint8_t)(bits_hi >> (24 - 8 * i));
        s->block[60 + i] = (uint8_t)(bits_lo >> (24 - 8 * i));
    }
    sha256_block(s, s->block);
    bool same = true;
    for (int i = 0; i < 32; i++) {
        same &= (uint8_t)(s->h[i / 4] >> (24 - 8 * (i % 4))) == expected[i];
    }
    return same;
}

/* ------------------------------------------------------------------------------------------- */
/* The panel: its DMA kept going on the frame shown, and the progress bar. */

/* Starts the panel's DMA again on the frame shown when it ended a frame, as the DPI driver's
 * interrupt would (`mipi_dsi_dma_trans_done_cb`): the link list item valid and last, the channel
 * pointed at it, enabled. Registers and the item's uncached alias only: safe with the cache
 * suspended. */
static IRAM_ATTR void keep_panel(fc_flasher_t *f)
{
    if (f->dma == NULL || (f->dma->chen0.val & (1u << f->channel)) != 0) {
        return;
    }
    dw_gdma_ll_channel_clear_intr(f->dma, f->channel, UINT32_MAX);
    dw_gdma_ll_lli_set_block_markers(f->lli_nc, false, true, true);
    dw_gdma_ll_channel_set_link_list_master_port(f->dma, f->channel, DW_GDMA_LL_MASTER_PORT_MEMORY);
    dw_gdma_ll_channel_set_link_list_head_addr(f->dma, f->channel, (uint32_t)(uintptr_t)f->lli);
    dw_gdma_ll_channel_enable(f->dma, f->channel, true);
    f->frames_kept++;
}

/* The bar filled `done` blocks of `total`: copied from the full screen into the frame shown, then
 * written back from the cache. The cache must be on. */
static IRAM_ATTR void draw_progress(fc_flasher_t *f, uint32_t done, uint32_t total)
{
    const fc_flasher_job_t *job = &f->job;
    uint32_t span = job->bar_x1 - job->bar_x0;
    if (job->frame == NULL || total == 0 || span == 0) {
        return;
    }
    uint32_t filled = span * (done > total ? total : done) / total;
    uint32_t from = job->bar_reversed ? job->bar_x1 - filled : job->bar_x0;
    uint32_t to = job->bar_reversed ? job->bar_x1 : job->bar_x0 + filled;
    for (uint32_t y = job->bar_y0; y < job->bar_y1; y++) {
        volatile uint16_t *row = job->frame + y * job->width;
        const volatile uint16_t *full = job->full + y * job->width;
        for (uint32_t x = from; x < to; x++) {
            row[x] = full[x];
        }
        keep_panel(f);
    }
    uint32_t first = (uint32_t)(uintptr_t)(job->frame + job->bar_y0 * job->width);
    cache_hal_writeback_addr(first, (job->bar_y1 - job->bar_y0) * job->width * 2);
}

/* ------------------------------------------------------------------------------------------- */
/* The watchdogs. */

/* The task, interrupt and RTC watchdogs off (MWDT0 and MWDT1 as `esp_restart_noos`; the RTC
 * watchdog as the application's start). */
static IRAM_ATTR void take_watchdogs(void)
{
    wdt_hal_context_t mwdt0 = {.inst = WDT_MWDT0, .mwdt_dev = &TIMERG0};
    wdt_hal_write_protect_disable(&mwdt0);
    wdt_hal_disable(&mwdt0);
    wdt_hal_write_protect_enable(&mwdt0);
    wdt_hal_context_t mwdt1 = {.inst = WDT_MWDT1, .mwdt_dev = &TIMERG1};
    wdt_hal_write_protect_disable(&mwdt1);
    wdt_hal_disable(&mwdt1);
    wdt_hal_write_protect_enable(&mwdt1);
    wdt_hal_context_t rwdt = RWDT_HAL_CONTEXT_DEFAULT();
    wdt_hal_write_protect_disable(&rwdt);
    wdt_hal_disable(&rwdt);
    wdt_hal_write_protect_enable(&rwdt);
}

/* ------------------------------------------------------------------------------------------- */
/* The flash driver's OS hooks. */

static IRAM_ATTR esp_err_t os_start(void *arg, uint32_t flags)
{
    (void)arg;
    (void)flags;
    esp_cache_suspend_ext_mem_cache();
    return ESP_OK;
}

static IRAM_ATTR esp_err_t os_end(void *arg)
{
    (void)arg;
    esp_cache_resume_ext_mem_cache();
    return ESP_OK;
}

static IRAM_ATTR esp_err_t os_delay_us(void *arg, uint32_t us)
{
    fc_flasher_t *f = (fc_flasher_t *)arg;
    esp_rom_delay_us(us);
    keep_panel(f);
    return ESP_OK;
}

/* No region refused (`region_protected` NULL: prepare.c checked the range against the partition
 * table), no temporary buffer (the internal buffer is written and read directly), no yield. */
static const DRAM_ATTR esp_flash_os_functions_t s_os = {
    .start = os_start,
    .end = os_end,
    .region_protected = NULL,
    .delay_us = os_delay_us,
    .get_temp_buffer = NULL,
    .release_temp_buffer = NULL,
    .check_yield = NULL,
    .yield = NULL,
    .get_system_time = NULL,
    .set_flash_op_status = NULL,
};

/* ------------------------------------------------------------------------------------------- */
/* The write and the check. */

/* Block `n`'s bytes of the image: the whole block, or what is left of the image. */
static IRAM_ATTR uint32_t block_len(const fc_flasher_job_t *job, uint32_t n)
{
    uint32_t start = n * FC_FLASHER_BLOCK;
    uint32_t left = job->size - start;
    return left < FC_FLASHER_BLOCK ? left : FC_FLASHER_BLOCK;
}

/* Writes the image, block by block: copied into the internal buffer (the cache on), erased and
 * written (the cache suspended by the hooks). An operation that fails is tried twice more. The
 * blocks that still failed. */
static IRAM_ATTR uint32_t write_image(fc_flasher_t *f)
{
    const fc_flasher_job_t *job = &f->job;
    uint32_t blocks = (job->size + FC_FLASHER_BLOCK - 1) / FC_FLASHER_BLOCK;
    uint32_t failed = 0;
    for (uint32_t n = 0; n < blocks; n++) {
        uint32_t len = block_len(job, n);
        const volatile uint32_t *from = (const volatile uint32_t *)(job->image + n * FC_FLASHER_BLOCK);
        uint32_t *to = (uint32_t *)f->buffer;
        for (uint32_t i = 0; i < (len + 3) / 4; i++) {
            to[i] = from[i];
        }
        keep_panel(f);
        uint32_t address = job->offset + n * FC_FLASHER_BLOCK;
        esp_err_t err = ESP_FAIL;
        for (int attempt = 0; attempt < 3 && err != ESP_OK; attempt++) {
            err = esp_flash_erase_region(f->chip, address, FC_FLASHER_BLOCK);
            if (err == ESP_OK) {
                err = esp_flash_write(f->chip, f->buffer, address, len);
            }
        }
        if (err != ESP_OK) {
            failed++;
            say(DRAM_STR("block # NOT written (error #)"), n, (uint32_t)err, 0);
        }
        draw_progress(f, n + 1, blocks);
        if ((n + 1) % FC_LOG_EVERY == 0 || n + 1 == blocks) {
            say(DRAM_STR("# of # blocks written, # frames sent"), n + 1, blocks, f->frames_kept);
        }
    }
    return failed;
}

/* Reads the partition back over the image's length and hashes it: whether it is the image. */
static IRAM_ATTR bool check_image(fc_flasher_t *f)
{
    const fc_flasher_job_t *job = &f->job;
    uint32_t blocks = (job->size + FC_FLASHER_BLOCK - 1) / FC_FLASHER_BLOCK;
    sha256_start(&s_sha);
    for (uint32_t n = 0; n < blocks; n++) {
        uint32_t len = block_len(job, n);
        esp_err_t err = esp_flash_read(f->chip, f->buffer, job->offset + n * FC_FLASHER_BLOCK, len);
        if (err != ESP_OK) {
            say(DRAM_STR("block # NOT read back (error #)"), n, (uint32_t)err, 0);
            return false;
        }
        for (uint32_t at = 0; at < len; at += FC_HASH_PART) {
            sha256_add(&s_sha, f->buffer + at, len - at < FC_HASH_PART ? len - at : FC_HASH_PART);
            keep_panel(f);
        }
    }
    return sha256_is(&s_sha, job->sha256);
}

/* Milliseconds since `since` (esp_timer's microseconds). */
static IRAM_ATTR uint32_t ms_since(int64_t since)
{
    return (uint32_t)(esp_timer_get_time() - since) / 1000;
}

bool IRAM_ATTR fc_flasher_direct(spi_flash_host_inst_t *host, const void *p)
{
    (void)host;
    (void)p;
    return true;
}

void IRAM_ATTR fc_flasher_poll_cmd_done(spi_flash_host_inst_t *host)
{
    const spi_mem_dev_t *dev = (const spi_mem_dev_t *)((const spi_flash_hal_context_t *)host)->spi;
    while (!spimem_flash_ll_cmd_is_done(dev)) {
        keep_panel(s_running);
    }
}

void IRAM_ATTR fc_flasher_run(fc_flasher_t *f)
{
    /* The point of no return. */
    rv_utils_intr_global_disable();
    s_running = f;
    /* esp_timer's counter stops with either core: not with the one stalled below. */
    for (uint32_t cpu = 0; cpu < 2; cpu++) {
        systimer_ll_counter_can_stall_by_cpu(&SYSTIMER, SYSTIMER_COUNTER_ESPTIMER, cpu, false);
    }
    esp_cpu_stall(esp_cpu_get_core_id() == 0 ? 1 : 0);
    esp_cpu_branch_prediction_disable();
    take_watchdogs();
    int64_t start = esp_timer_get_time();
    f->chip->os_func = &s_os;
    f->chip->os_func_data = f;
    f->chip->host->driver = &f->host_driver;
    keep_panel(f);
    say(DRAM_STR("interrupts off, the other core stalled; writing # bytes at offset #"), f->job.size,
        f->job.offset, 0);

    bool good = false;
    for (int pass = 1; pass <= 2 && !good; pass++) {
        int64_t began = esp_timer_get_time();
        uint32_t failed = write_image(f);
        uint32_t wrote = ms_since(began);
        int64_t checking = esp_timer_get_time();
        good = failed == 0 && check_image(f);
        say(good ? DRAM_STR("pass #: written in # ms, read back and checked in # ms: SHA-256 equal")
                 : DRAM_STR("pass #: written in # ms, read back in # ms: SHA-256 DIFFERENT"),
            (uint32_t)pass, wrote, ms_since(checking));
    }
    say(good ? DRAM_STR("installed in # ms (# frames sent to the panel); restarting")
             : DRAM_STR("NOT installed after a second pass, # ms (# frames); restarting all the same"),
        ms_since(start), f->frames_kept, 0);
    /* The console's last line out. */
    for (int ms = 0; ms < 20; ms++) {
        esp_rom_delay_us(1000);
        keep_panel(f);
    }
    esp_rom_software_reset_system();
    while (true) {
    }
}
