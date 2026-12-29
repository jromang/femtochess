#pragma once

// M5PM1 protocol §4.2.3. BATT_LVP is 2000 mV + 7.81 mV per step.
// Keep any stricter setting. Only the Base Dual 16340 selects this floor.
static inline int ensure_battery_cutoff(i2c_master_dev_handle_t dev, uint8_t *level)
{
    constexpr uint8_t floor = 128; // about 3.0 V, below the software countdown
    if (dev == nullptr) return M5PM1_ERR_I2C_CONFIG;
    if (fc_i2c_read_byte(dev, M5PM1_REG_BATT_LVP, level) != ESP_OK)
        return M5PM1_ERR_I2C_COMM;
    if (*level >= floor) return M5PM1_OK;
    if (fc_i2c_write_byte(dev, M5PM1_REG_BATT_LVP, floor) != ESP_OK ||
        fc_i2c_read_byte(dev, M5PM1_REG_BATT_LVP, level) != ESP_OK ||
        *level < floor)
        return M5PM1_ERR_I2C_COMM;
    return M5PM1_OK;
}
