/*
 * Included before each of M5Stack's M5PM1 and M5IOE1 sources (CMakeLists.txt, `-include`), whose
 * files stay as published.
 *
 * Their I2C transactions on ESP-IDF's master driver (`M5PM1_I2C_MASTER_*`, `M5IOE1_I2C_MASTER_*`
 * in their `*_i2c_compat.h`) wait for ever (`xfer_timeout_ms` -1). Their compat headers define
 * each of these functions only `#ifndef` its name: these definitions take their place, the same
 * transactions and the same pauses after them (500 microseconds), but each transaction gives up
 * after FC_I2C_TIMEOUT_MS. Their wake-up probes already have a timeout and are kept.
 */
#pragma once

#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <driver/i2c_master.h>
#include <esp_err.h>
#include <esp_rom_sys.h>

#define FC_I2C_TIMEOUT_MS 100
#define FC_I2C_PAUSE_US 500

static inline esp_err_t fc_i2c_read_bytes(i2c_master_dev_handle_t dev, uint8_t reg, size_t len,
                                          uint8_t *data)
{
    esp_err_t ret = i2c_master_transmit_receive(dev, &reg, 1, data, len, FC_I2C_TIMEOUT_MS);
    esp_rom_delay_us(FC_I2C_PAUSE_US);
    return ret;
}

static inline esp_err_t fc_i2c_read_byte(i2c_master_dev_handle_t dev, uint8_t reg, uint8_t *data)
{
    return fc_i2c_read_bytes(dev, reg, 1, data);
}

static inline esp_err_t fc_i2c_read_reg16(i2c_master_dev_handle_t dev, uint8_t reg, uint16_t *data)
{
    uint8_t buf[2];
    esp_err_t ret = fc_i2c_read_bytes(dev, reg, 2, buf);
    if (ret == ESP_OK) {
        /* Little-endian: low byte first. */
        *data = (uint16_t)buf[0] | ((uint16_t)buf[1] << 8);
    }
    return ret;
}

static inline esp_err_t fc_i2c_write_bytes(i2c_master_dev_handle_t dev, uint8_t reg, size_t len,
                                           const uint8_t *data)
{
    uint8_t *buf = (uint8_t *)malloc(len + 1);
    if (buf == NULL) {
        return ESP_ERR_NO_MEM;
    }
    buf[0] = reg;
    memcpy(buf + 1, data, len);
    esp_err_t ret = i2c_master_transmit(dev, buf, len + 1, FC_I2C_TIMEOUT_MS);
    free(buf);
    esp_rom_delay_us(FC_I2C_PAUSE_US);
    return ret;
}

static inline esp_err_t fc_i2c_write_byte(i2c_master_dev_handle_t dev, uint8_t reg, uint8_t data)
{
    uint8_t buf[2] = {reg, data};
    esp_err_t ret = i2c_master_transmit(dev, buf, 2, FC_I2C_TIMEOUT_MS);
    esp_rom_delay_us(FC_I2C_PAUSE_US);
    return ret;
}

static inline esp_err_t fc_i2c_write_reg16(i2c_master_dev_handle_t dev, uint8_t reg, uint16_t data)
{
    /* Little-endian: low byte first. */
    uint8_t buf[3] = {reg, (uint8_t)(data & 0xFF), (uint8_t)(data >> 8)};
    esp_err_t ret = i2c_master_transmit(dev, buf, 3, FC_I2C_TIMEOUT_MS);
    esp_rom_delay_us(FC_I2C_PAUSE_US);
    return ret;
}

#define M5PM1_I2C_MASTER_READ_BYTE fc_i2c_read_byte
#define M5PM1_I2C_MASTER_READ_BYTES fc_i2c_read_bytes
#define M5PM1_I2C_MASTER_READ_REG16 fc_i2c_read_reg16
#define M5PM1_I2C_MASTER_WRITE_BYTE fc_i2c_write_byte
#define M5PM1_I2C_MASTER_WRITE_BYTES fc_i2c_write_bytes
#define M5PM1_I2C_MASTER_WRITE_REG16 fc_i2c_write_reg16

#define M5IOE1_I2C_MASTER_READ_BYTE fc_i2c_read_byte
#define M5IOE1_I2C_MASTER_READ_BYTES fc_i2c_read_bytes
#define M5IOE1_I2C_MASTER_READ_REG16 fc_i2c_read_reg16
#define M5IOE1_I2C_MASTER_WRITE_BYTE fc_i2c_write_byte
#define M5IOE1_I2C_MASTER_WRITE_BYTES fc_i2c_write_bytes
#define M5IOE1_I2C_MASTER_WRITE_REG16 fc_i2c_write_reg16
