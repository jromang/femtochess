/*
 * SPDX-License-Identifier: Apache-2.0
 *
 * FemtoChess CoreP4X. Checked CST3530 transfers, shared with the host fault tests.
 */
#pragma once

#define CST3XX_REPORT 0xD0070000
#define CST3XX_END_REPORT 0xD00002AB

static uint8_t cst3xx_items(const uint8_t *data)
{
    uint8_t items = (data[3] >> 4) + (data[3] & 0x0F);
    return items > CST3XX_TOUCH_POINT_LIMIT ? CST3XX_TOUCH_POINT_LIMIT : items;
}

// A read starts by selecting a register. On a failed RX, select it again
// instead of continuing at an unknown offset. Only acknowledge complete reports.
static esp_err_t cst3xx_transfer(esp_lcd_panel_io_handle_t io, uint32_t reg,
                                 uint8_t *data, size_t len)
{
    const uint8_t params[] = {reg >> 16, reg >> 8, reg};
    for (unsigned attempt = 1; ; ++attempt) {
        const char *phase = "TX";
        esp_err_t err = esp_lcd_panel_io_tx_param(io, reg >> 24, params, sizeof(params));
        if (err == ESP_OK && len) {
            phase = "RX";
            err = esp_lcd_panel_io_rx_param(io, 0, data, len);
            if (err == ESP_OK && reg == CST3XX_REPORT) {
                uint8_t items = cst3xx_items(data);
                if (items > 1) {
                    phase = "RX continuation";
                    err = esp_lcd_panel_io_rx_param(io, 0, data + len, (items - 1) * 5);
                }
            }
        }
        if (err == ESP_OK) return ESP_OK;

        // A timeout already costs up to 100 ms. During play let the next
        // poll handle it. Setup has no polling loop so retry timeouts too.
        const bool setup = reg != CST3XX_REPORT && reg != CST3XX_END_REPORT;
        const bool retry = attempt == 1 && (err == ESP_ERR_INVALID_RESPONSE ||
                                            (setup && err == ESP_ERR_TIMEOUT));
        // GPIO levels are sampled after the transaction, once the bus lock is released.
        // One reader. Limit the extra diagnostics during a persistent outage.
        static TickType_t last_warning;
        TickType_t now = xTaskGetTickCount();
        if (setup || (attempt == 1 && now - last_warning >= pdMS_TO_TICKS(1000))) {
            last_warning = now;
            ESP_LOGW(TAG, "0x%02X %s reg=0x%08lX %s SDA=%d SCL=%d %s",
                     ESP_LCD_TOUCH_IO_I2C_CST3XX_ADDRESS, phase, (unsigned long)reg,
                     esp_err_to_name(err), gpio_get_level(11), gpio_get_level(9),
                     retry ? "retrying" : "failed");
        }
        if (!retry) return err;
        vTaskDelay(setup ? pdMS_TO_TICKS(20) : 1);
    }
}

static esp_err_t cst3xx_configure(esp_lcd_panel_io_handle_t io)
{
    // Keep both low-power scan writes and the factory's wake delays.
    const uint32_t regs[] = {0xD0000400, 0xD0000400, 0xD0000000, 0xD0000C00, 0xD0000100};
    for (size_t i = 0; i < sizeof(regs) / sizeof(regs[0]); ++i) {
        esp_err_t err = cst3xx_transfer(io, regs[i], NULL, 0);
        if (err != ESP_OK) return err;
        if (i < 2) vTaskDelay(pdMS_TO_TICKS(20));
    }
    return ESP_OK;
}

static esp_err_t cst3xx_report(esp_lcd_panel_io_handle_t io, uint8_t *data)
{
    esp_err_t err = cst3xx_transfer(io, CST3XX_REPORT, data, 9);
    if (err != ESP_OK) return err;
    return cst3xx_transfer(io, CST3XX_END_REPORT, NULL, 0);
}
