/*
 * FemtoChess's flasher (#58), shared by its two halves: prepare.c, which checks the job and makes
 * ready what the write needs while the system runs, and flasher.c, which writes from internal RAM
 * once nothing else runs. The design and its reasons are in flasher.c's header.
 */
#pragma once

#include <stdbool.h>
#include <stdint.h>

#include "esp_err.h"
#include "esp_flash.h"
#include "esp_flash_chips/esp_flash_types.h"
#include "hal/dw_gdma_ll.h"

/* What to write, and where; the screen to keep on the panel. Given by the firmware's Rust
 * (boards/corep4x/src/ffi/flash.rs), which must keep the image and the frames alive: they are never
 * freed, the chip restarting at the end. */
typedef struct {
    /* The image, whole, in PSRAM, checked by the caller (its signature, its SHA-256 `sha256`). */
    const uint8_t *image;
    uint32_t size;
    uint8_t sha256[32];
    /* The application partition `factory`: where the image goes, and how far the write may go. */
    uint32_t offset;
    uint32_t partition_size;
    /* The frame buffer the panel shows (PSRAM, RGB565, `width` × `height`), or NULL without a
     * screen; the same screen with its progress bar full (PSRAM); the bar's pixels in the frame's
     * memory order, rows [bar_y0, bar_y1) and columns [bar_x0, bar_x1), filled from bar_x1 down to
     * bar_x0 when `bar_reversed` (a panel mounted upside down, whose frames are drawn turned). */
    uint16_t *frame;
    const uint16_t *full;
    uint32_t width;
    uint32_t height;
    uint32_t bar_x0;
    uint32_t bar_x1;
    uint32_t bar_y0;
    uint32_t bar_y1;
    bool bar_reversed;
} fc_flasher_job_t;

/* The size of a block: written whole from internal RAM (the flash's 64 KB erase block). */
#define FC_FLASHER_BLOCK (64 * 1024)

/* What flasher.c works with, made ready by prepare.c: the job, copied; the internal buffer; the
 * flash chip; the panel's DMA channel, if found. In internal RAM (.bss). */
typedef struct {
    fc_flasher_job_t job;
    uint8_t *buffer;
    esp_flash_t *chip;
    /* The SPI1 host's driver, copied, its functions that ESP-IDF leaves in the flash replaced
     * (`fc_flasher_direct`), and its wait for a command (`fc_flasher_poll_cmd_done`): the chip's host
     * follows it from the point of no return. */
    spi_flash_host_driver_t host_driver;
    /* The panel's DMA (the DW-GDMA channel that feeds the DSI bridge), restarted on `frame` at the
     * end of each of its frames; `lli` and `lli_nc` the one link list item it then follows (its
     * address for the DMA, and the CPU's uncached alias of it). Off when `dma` is NULL. */
    dw_gdma_dev_t *dma;
    int channel;
    dw_gdma_link_list_item_t *lli;
    dw_gdma_link_list_item_t *lli_nc;
    uint32_t frames_kept;
} fc_flasher_t;

/* The flasher itself, in IRAM: never returns (flasher.c). */
void fc_flasher_run(fc_flasher_t *flasher) __attribute__((noreturn));

/* In IRAM, in place of the SPI1 host driver's `supports_direct_read` and `supports_direct_write`,
 * which ESP-IDF leaves in the flash (flasher.c's header). True: the flasher's buffer is internal
 * RAM, which the driver reads and writes directly whatever they answer. */
bool fc_flasher_direct(spi_flash_host_inst_t *host, const void *p);

/* In IRAM, in place of the SPI1 host driver's `poll_cmd_done`: waits for the command under way,
 * the panel's DMA kept going meanwhile (flasher.c's header). */
void fc_flasher_poll_cmd_done(spi_flash_host_inst_t *host);

/* Whether the bootloader would start the application image `image` on this chip: ESP-IDF's own
 * checks (`bootloader_common_check_chip_validity`: its chip id, the chip revisions it accepts;
 * `bootloader_common_check_efuse_blk_validity`: the eFuse block revisions its description
 * accepts), which the bootloader makes before it loads an application (prepare.c). */
esp_err_t fc_flasher_check_image(const uint8_t *image, uint32_t size);

/* Checks `job` and writes it (prepare.c, then flasher.c): returns only when it refused the job,
 * before anything was written; otherwise the chip restarts once the image is written. */
esp_err_t fc_flasher_install(const fc_flasher_job_t *job);
