// The INA226 register pointer survives a STOP. Model Espressif's reserved
// address so that the die ID cannot accidentally repeat the manufacturer ID.
#include <cassert>
#include <cstddef>
#include <cstdint>

using esp_err_t = int;
using i2c_bus_device_handle_t = uint8_t *;
constexpr int ESP_OK = 0;
constexpr uint8_t NULL_I2C_MEM_ADDR = 0xff;
static bool fail_write = false;

static int i2c_bus_write_bytes(uint8_t *ptr, uint8_t addr, size_t count, const uint8_t *data)
{
    assert(addr == NULL_I2C_MEM_ADDR && count == 1);
    if (fail_write) return -1;
    *ptr = *data;
    return ESP_OK;
}

static int i2c_bus_read_bytes(uint8_t *ptr, uint8_t addr, size_t count, uint8_t *data)
{
    assert(count == 2);
    if (addr != NULL_I2C_MEM_ADDR) *ptr = addr;
    data[0] = *ptr == 0xfe ? 0x54 : 0x22;
    data[1] = *ptr == 0xfe ? 0x49 : 0x60;
    return ESP_OK;
}

#include "../components/m5stack_tools/word.h"

int main()
{
    uint8_t ptr = 0, bytes[2] = {};
    assert(read_word(&ptr, 0xfe, bytes) == ESP_OK && bytes[0] == 0x54 && bytes[1] == 0x49);
    assert(read_word(&ptr, 0xff, bytes) == ESP_OK && bytes[0] == 0x22 && bytes[1] == 0x60);
    fail_write = true;
    assert(read_word(&ptr, 0xff, bytes) == -1);
}
