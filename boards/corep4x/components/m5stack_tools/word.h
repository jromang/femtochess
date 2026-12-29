#pragma once

// Espressif uses 0xff to mean an unaddressed transfer. The INA226 has a
// real register there (die ID), so send the pointer as data before reading.
// The tools lock covers both transfers.
static inline esp_err_t read_word(i2c_bus_device_handle_t device, uint8_t reg, uint8_t *bytes)
{
#if !CONFIG_I2C_BUS_REMOVE_NULL_MEM_ADDR
    if (reg == NULL_I2C_MEM_ADDR) {
        esp_err_t err = i2c_bus_write_bytes(device, NULL_I2C_MEM_ADDR, 1, &reg);
        if (err != ESP_OK) return err;
    }
#endif
    return i2c_bus_read_bytes(device, reg, 2, bytes);
}
