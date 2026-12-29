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

struct Cutoff {
    uint8_t level;
    bool readable = true;
    bool writable = true;
    unsigned writes = 0;
};

using i2c_master_dev_handle_t = Cutoff *;
constexpr uint8_t M5PM1_REG_BATT_LVP = 8;
constexpr int M5PM1_OK = 0;
constexpr int M5PM1_ERR_I2C_CONFIG = -2;
constexpr int M5PM1_ERR_I2C_COMM = -7;

static int fc_i2c_read_byte(Cutoff *dev, uint8_t reg, uint8_t *value)
{
    assert(reg == M5PM1_REG_BATT_LVP);
    if (!dev->readable) return -1;
    *value = dev->level;
    return ESP_OK;
}

static int fc_i2c_write_byte(Cutoff *dev, uint8_t reg, uint8_t value)
{
    assert(reg == M5PM1_REG_BATT_LVP);
    dev->writes++;
    // A successful transfer alone does not establish that the setting took.
    if (dev->writable) dev->level = value;
    return ESP_OK;
}

#include "../components/m5stack_chips/battery.h"

static void check_cutoff()
{
    uint8_t value = 0;
    Cutoff factory{0x40};
    assert(ensure_battery_cutoff(&factory, &value) == M5PM1_OK);
    assert(value == 0x80 && factory.writes == 1);
    assert(ensure_battery_cutoff(&factory, &value) == M5PM1_OK && factory.writes == 1);
    Cutoff higher{0x94};
    assert(ensure_battery_cutoff(&higher, &value) == M5PM1_OK);
    assert(value == 0x94 && higher.writes == 0);
    Cutoff unavailable{0x40, false};
    assert(ensure_battery_cutoff(&unavailable, &value) == M5PM1_ERR_I2C_COMM);
    assert(unavailable.writes == 0);
    Cutoff unchanged{0x40, true, false};
    assert(ensure_battery_cutoff(&unchanged, &value) == M5PM1_ERR_I2C_COMM);
}

int main()
{
    check_cutoff();
    uint8_t ptr = 0, bytes[2] = {};
    assert(read_word(&ptr, 0xfe, bytes) == ESP_OK && bytes[0] == 0x54 && bytes[1] == 0x49);
    assert(read_word(&ptr, 0xff, bytes) == ESP_OK && bytes[0] == 0x22 && bytes[1] == 0x60);
    fail_write = true;
    assert(read_word(&ptr, 0xff, bytes) == -1);
}
