/*
 * FemtoChess's flasher (#58), its first half, while the system still runs: checks what it is asked
 * to write and where, makes ready the internal buffer, the flash chip and the panel's DMA, then
 * hands over to flasher.c, from which nothing comes back. A refusal here
 * changes nothing: the caller boots as usual. The design is in flasher.c's header.
 */
#include <stdbool.h>
#include <stdint.h>
#include <string.h>

#include "bootloader_common.h"
#include "esp_app_desc.h"
#include "esp_app_format.h"
#include "esp_cache.h"
#include "esp_cpu.h"
#include "esp_err.h"
#include "esp_flash.h"
#include "esp_flash_chips/spi_flash_chip_driver.h"
#include "esp_heap_caps.h"
#include "esp_log.h"
#include "esp_memory_utils.h"
#include "esp_partition.h"
#include "esp_rom_spiflash.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "hal/cache_ll.h"
#include "hal/dw_gdma_ll.h"
#include "soc/reg_base.h"

#include "flasher.h"

static const char *TAG = "flasher";

/* The DPI driver's transfer of a frame to the DSI bridge (esp_lcd_panel_dpi.c,
 * `dpi_panel_init`): from the frame buffer in 64-bit items, bursts of 512 items of 16 beats, to
 * the bridge's FIFO, bursts of 256 items of 16 beats. */
#define FC_DPI_SRC_ITEMS DW_GDMA_BURST_ITEMS_512
#define FC_DPI_DST_ITEMS DW_GDMA_BURST_ITEMS_256
#define FC_DPI_BURST_LEN 16

/* All that flasher.c works with, in internal RAM. */
static fc_flasher_t s_flasher;

/* The DW-GDMA channel that feeds the DSI bridge (the DPI driver's: its destination handshake is
 * the DSI's, its transfers link lists), and a link list item of ours for it: the same transfer
 * as the driver's, from the frame buffer shown. False when there is none (no panel, the DMA's
 * clock off). */
static bool find_panel_dma(fc_flasher_t *f)
{
    const fc_flasher_job_t *job = &f->job;
    if (job->frame == NULL || !dw_gdma_ll_is_bus_clock_enabled(0)) {
        return false;
    }
    dw_gdma_dev_t *dev = DW_GDMA_LL_GET_HW(0);
    int channel = -1;
    for (int ch = 0; ch < DW_GDMA_LL_CHANNELS_PER_GROUP; ch++) {
        if (dev->ch[ch].cfg1.hs_sel_dst == 0 && dev->ch[ch].cfg1.dst_per == DW_GDMA_LL_HW_HANDSHAKE_PERIPH_DSI
            && dev->ch[ch].cfg0.dst_multblk_type == DW_GDMA_BLOCK_TRANSFER_LIST) {
            channel = ch;
            break;
        }
    }
    if (channel < 0) {
        return false;
    }
    /* As the DW-GDMA driver makes its items (`dw_gdma_new_link_list`): internal, DMA-capable,
     * aligned, its cache lines written back and dropped, then only written through the uncached
     * alias. */
    dw_gdma_link_list_item_t *lli = heap_caps_aligned_calloc(DW_GDMA_LL_LINK_LIST_ALIGNMENT, 1,
                                                             sizeof(dw_gdma_link_list_item_t),
                                                             MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA);
    if (lli == NULL) {
        return false;
    }
    if (esp_cache_msync(lli, sizeof(*lli), ESP_CACHE_MSYNC_FLAG_DIR_C2M | ESP_CACHE_MSYNC_FLAG_INVALIDATE
                                              | ESP_CACHE_MSYNC_FLAG_UNALIGNED)
        != ESP_OK) {
        heap_caps_free(lli);
        return false;
    }
    dw_gdma_link_list_item_t *nc = (dw_gdma_link_list_item_t *)CACHE_LL_L2MEM_NON_CACHE_ADDR(lli);
    uint32_t bytes = job->width * job->height * 2;
    dw_gdma_ll_lli_set_src_addr(nc, (uint32_t)(uintptr_t)job->frame);
    dw_gdma_ll_lli_set_dst_addr(nc, MIPI_DSI_BRG_MEM_BASE);
    dw_gdma_ll_lli_set_trans_block_size(nc, bytes * 8 / 64);
    dw_gdma_ll_lli_set_src_master_port(nc, (intptr_t)job->frame);
    dw_gdma_ll_lli_set_dst_master_port(nc, MIPI_DSI_BRG_MEM_BASE);
    dw_gdma_ll_lli_set_src_trans_width(nc, DW_GDMA_TRANS_WIDTH_64);
    dw_gdma_ll_lli_set_dst_trans_width(nc, DW_GDMA_TRANS_WIDTH_64);
    dw_gdma_ll_lli_set_src_burst_items(nc, FC_DPI_SRC_ITEMS);
    dw_gdma_ll_lli_set_dst_burst_items(nc, FC_DPI_DST_ITEMS);
    dw_gdma_ll_lli_set_src_burst_mode(nc, DW_GDMA_BURST_MODE_INCREMENT);
    dw_gdma_ll_lli_set_dst_burst_mode(nc, DW_GDMA_BURST_MODE_FIXED);
    dw_gdma_ll_lli_set_src_burst_len(nc, FC_DPI_BURST_LEN);
    dw_gdma_ll_lli_set_dst_burst_len(nc, FC_DPI_BURST_LEN);
    dw_gdma_ll_lli_enable_src_periph_status_write_back(nc, false);
    dw_gdma_ll_lli_enable_dst_periph_status_write_back(nc, false);
    dw_gdma_ll_lli_set_link_list_master_port(nc, DW_GDMA_LL_MASTER_PORT_MEMORY);
    dw_gdma_ll_lli_set_next_item_addr(nc, 0);
    dw_gdma_ll_lli_set_block_markers(nc, false, true, true);
    f->dma = dev;
    f->channel = channel;
    f->lli = lli;
    f->lli_nc = nc;
    return true;
}

/* Whether `fn` runs from IRAM or ROM, or is not there: not from the flash. */
static bool off_flash(const void *fn)
{
    return fn == NULL || esp_ptr_in_iram(fn) || esp_ptr_in_rom(fn);
}

/* The SPI1 host's driver copied for the flasher, its two functions that ESP-IDF leaves in the
 * flash replaced, and its wait for a command (flasher.c's header); then every function of that copy, and those of the chip's
 * driver, checked to run from IRAM or ROM, and their tables to be in internal RAM. False, said in
 * the log, when one does not. */
static bool flash_drivers_off_flash(fc_flasher_t *f)
{
    const esp_flash_t *chip = f->chip;
    if (chip->host == NULL || chip->host->driver == NULL || chip->chip_drv == NULL || !esp_ptr_in_dram(chip->host)
        || !esp_ptr_in_dram(chip->host->driver) || !esp_ptr_in_dram(chip->chip_drv)) {
        ESP_LOGE(TAG, "the flash's drivers are not in internal RAM");
        return false;
    }
    f->host_driver = *chip->host->driver;
    f->host_driver.supports_direct_read = fc_flasher_direct;
    f->host_driver.supports_direct_write = fc_flasher_direct;
    f->host_driver.poll_cmd_done = fc_flasher_poll_cmd_done;
    bool all = true;
    const void *const *host = (const void *const *)&f->host_driver;
    for (size_t i = 0; i < sizeof(f->host_driver) / sizeof(void *); i++) {
        if (!off_flash(host[i])) {
            ESP_LOGE(TAG, "the flash's host driver's function %u runs from the flash (%p)", (unsigned)i, host[i]);
            all = false;
        }
    }
    const spi_flash_chip_t *drv = chip->chip_drv;
    const void *const functions[] = {
        drv->probe,
        drv->reset,
        drv->detect_size,
        drv->erase_chip,
        drv->erase_sector,
        drv->erase_block,
        drv->get_chip_write_protect,
        drv->set_chip_write_protect,
        drv->get_protected_regions,
        drv->set_protected_regions,
        drv->read,
        drv->write,
        drv->program_page,
        drv->write_encrypted,
        drv->wait_idle,
        drv->set_io_mode,
        drv->get_io_mode,
        drv->read_id,
        drv->read_reg,
        drv->yield,
        drv->sus_setup,
        drv->read_unique_id,
        drv->get_chip_caps,
        drv->config_host_io_mode,
    };
    for (size_t i = 0; i < sizeof(functions) / sizeof(functions[0]); i++) {
        if (!off_flash(functions[i])) {
            ESP_LOGE(TAG, "the flash chip driver's function %u runs from the flash (%p)", (unsigned)i, functions[i]);
            all = false;
        }
    }
    if (drv->timeout != NULL && !esp_ptr_in_dram(drv->timeout)) {
        ESP_LOGE(TAG, "the flash chip driver's timeouts are in the flash");
        all = false;
    }
    return all;
}

/* Whether the job's screen holds together: both frames in PSRAM, the bar within them (or none:
 * all its bounds zero). */
static bool screen_holds(const fc_flasher_job_t *job)
{
    if (job->frame == NULL) {
        return true;
    }
    uint32_t bytes = job->width * job->height * 2;
    bool no_bar = job->bar_x0 == 0 && job->bar_x1 == 0 && job->bar_y0 == 0 && job->bar_y1 == 0;
    bool bar = job->bar_x0 < job->bar_x1 && job->bar_x1 <= job->width && job->bar_y0 < job->bar_y1
               && job->bar_y1 <= job->height;
    return job->full != NULL && job->width > 0 && job->height > 0 && esp_ptr_external_ram(job->frame)
           && esp_ptr_external_ram((const uint8_t *)job->frame + bytes - 1) && esp_ptr_external_ram(job->full)
           && esp_ptr_external_ram((const uint8_t *)job->full + bytes - 1) && (no_bar || bar);
}

esp_err_t fc_flasher_check_image(const uint8_t *image, uint32_t size)
{
    if (image == NULL || size < sizeof(esp_image_header_t) + sizeof(esp_image_segment_header_t) + sizeof(esp_app_desc_t)) {
        return ESP_ERR_INVALID_SIZE;
    }
    const esp_image_header_t *header = (const esp_image_header_t *)image;
    if (bootloader_common_check_chip_validity(header, ESP_IMAGE_APPLICATION) != ESP_OK) {
        return ESP_ERR_INVALID_VERSION;
    }
    const esp_app_desc_t *desc =
        (const esp_app_desc_t *)(image + sizeof(esp_image_header_t) + sizeof(esp_image_segment_header_t));
    if (desc->magic_word != ESP_APP_DESC_MAGIC_WORD) {
        return ESP_ERR_INVALID_ARG;
    }
    if (bootloader_common_check_efuse_blk_validity(desc->min_efuse_blk_rev_full, desc->max_efuse_blk_rev_full)
        != ESP_OK) {
        return ESP_ERR_INVALID_VERSION;
    }
    return ESP_OK;
}

esp_err_t fc_flasher_install(const fc_flasher_job_t *job)
{
    if (job == NULL || job->image == NULL || job->size == 0) {
        ESP_LOGE(TAG, "nothing to write");
        return ESP_ERR_INVALID_ARG;
    }
    /* The image, in PSRAM (read there by the caller), and the words read past its end too. */
    if (!esp_ptr_external_ram(job->image) || !esp_ptr_external_ram(job->image + ((job->size + 3) & ~3u) - 1)) {
        ESP_LOGE(TAG, "the image is not in PSRAM");
        return ESP_ERR_INVALID_ARG;
    }
    /* An image this chip's bootloader takes (else the board would be left without one). */
    esp_err_t fits = fc_flasher_check_image(job->image, job->size);
    if (fits != ESP_OK) {
        ESP_LOGE(TAG, "the bootloader would not start this image (%s)", esp_err_to_name(fits));
        return fits;
    }
    /* Only the application partition: the one the table names `factory`, which the image fits. */
    const esp_partition_t *factory =
        esp_partition_find_first(ESP_PARTITION_TYPE_APP, ESP_PARTITION_SUBTYPE_APP_FACTORY, NULL);
    if (factory == NULL || factory->address != job->offset || factory->size != job->partition_size) {
        ESP_LOGE(TAG, "0x%" PRIx32 " (0x%" PRIx32 " bytes) is not the factory partition", job->offset,
                 job->partition_size);
        return ESP_ERR_INVALID_ARG;
    }
    if (job->offset % FC_FLASHER_BLOCK != 0 || job->partition_size % FC_FLASHER_BLOCK != 0
        || job->size > job->partition_size || job->offset < FC_FLASHER_BLOCK) {
        ESP_LOGE(TAG, "%" PRIu32 " bytes do not fit the partition at 0x%" PRIx32, job->size, job->offset);
        return ESP_ERR_INVALID_SIZE;
    }
    esp_flash_t *chip = esp_flash_default_chip;
    if (chip == NULL || !esp_flash_chip_driver_initialized(chip) || chip->size < job->offset + job->partition_size) {
        ESP_LOGE(TAG, "no flash chip to write");
        return ESP_ERR_INVALID_STATE;
    }
    /* The ROM's description of the flash, which the driver reads after each write (flasher.c's
     * header): still where the bootloader left it, and right. */
    if (!esp_ptr_in_dram(rom_spiflash_legacy_data) || g_rom_flashchip.chip_size != chip->size) {
        ESP_LOGE(TAG, "the ROM's flash description is gone (at %p)", rom_spiflash_legacy_data);
        return ESP_ERR_INVALID_STATE;
    }
    /* The stack the flasher runs on: internal RAM, which stays readable with the cache suspended. */
    if (!esp_ptr_internal((const void *)esp_cpu_get_sp()) || esp_ptr_external_ram((const void *)esp_cpu_get_sp())) {
        ESP_LOGE(TAG, "the calling task's stack is not in internal RAM");
        return ESP_ERR_INVALID_STATE;
    }
    if (!screen_holds(job)) {
        ESP_LOGE(TAG, "the screen's frames or its bar do not hold together");
        return ESP_ERR_INVALID_ARG;
    }
    uint8_t *buffer = heap_caps_malloc(FC_FLASHER_BLOCK, MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT);
    if (buffer == NULL) {
        ESP_LOGE(TAG, "no %d bytes of internal RAM", FC_FLASHER_BLOCK);
        return ESP_ERR_NO_MEM;
    }

    memset(&s_flasher, 0, sizeof(s_flasher));
    s_flasher.job = *job;
    s_flasher.buffer = buffer;
    s_flasher.chip = chip;
    s_flasher.channel = -1;
    if (!flash_drivers_off_flash(&s_flasher)) {
        heap_caps_free(buffer);
        return ESP_ERR_NOT_SUPPORTED;
    }
    bool panel = find_panel_dma(&s_flasher);
    uint32_t blocks = (job->size + FC_FLASHER_BLOCK - 1) / FC_FLASHER_BLOCK;
    ESP_LOGW(TAG,
             "the point of no return: %" PRIu32 " bytes from PSRAM %p to flash 0x%" PRIx32 "-0x%" PRIx32
             " (%" PRIu32 " blocks of 64 KB) in the factory partition 0x%" PRIx32 "-0x%" PRIx32
             "; the panel's DMA %s; the watchdogs off",
             job->size, job->image, job->offset, job->offset + blocks * FC_FLASHER_BLOCK, blocks, job->offset,
             job->offset + job->partition_size, panel ? "kept going by the flasher" : "not found: no screen");
    /* The console's driver sends what it holds before the interrupts go. */
    vTaskDelay(pdMS_TO_TICKS(100));
    fc_flasher_run(&s_flasher);
}
