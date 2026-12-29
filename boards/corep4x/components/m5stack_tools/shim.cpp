/*
 * FemtoChess's thin C interface to two of the tools of M5Stack's factory firmware for the
 * CoreP4X (otool_esp_component), for the firmware's Rust (boards/corep4x/src/ffi/i2c.rs, rtc.rs):
 * - i2c_bus_tools: the internal I2C bus, created as the factory firmware does (espressif/i2c_bus,
 *   400 kHz, internal pull-ups), scanned, each chip found registered at 400 kHz; its ESP-IDF
 *   master bus handle is the one the other drivers share;
 * - rx8130_tools: the RX8130CE clock, on the bus tools' device at 0x32, as the factory firmware
 *   starts it (`init(bus, &device, GPIO_NUM_NC)`).
 * One instance of each, created on first use. The Rust side holds a lock around every call.
 *
 * Where these functions differ from calling the tools directly, it is said at the function.
 */
#include <string.h>
#include <time.h>

#include "i2c_bus_tools.h"
#include "ic_rx8130.h"
#include "word.h"

/* The RX8130CE's flags (`RX8130_REG_FLAG`, 0x1D) and their lost-time bit (`RX8130_BIT_FLAG_VLF`),
 * and its control registers (0x1E, 0x1F), as `rx8130_tools.cpp` defines them. */
#define FC_RX8130_ADDR 0x32
#define FC_RX8130_REG_FLAG 0x1D
#define FC_RX8130_REG_CTRL0 0x1E
#define FC_RX8130_REG_CTRL1 0x1F
#define FC_RX8130_FLAG_VLF (1 << 1)

/* The clock's driver, its protected register access opened to this shim (the driver itself is
 * unchanged). */
class fc_rx8130 : public rx8130_tools {
public:
    using rx8130_tools::readRegister8;
    using rx8130_tools::writeRegister8;
};

static i2c_bus_tools *s_bus = nullptr;
static fc_rx8130 *s_rtc = nullptr;

extern "C" {

/* ---- i2c_bus_tools ---- */

/* `set_i2c_config(sda, scl, hz, port)` then `init()`, as the factory firmware's `init()`. */
int fc_i2c_tools_init(int sda, int scl, uint32_t hz, int port)
{
    // i2c_bus 1.5.2 looks up an existing master before creating one. ESP-IDF
    // logs that first lookup as an error on an unused port. Create the master
    // with the same settings here so the tools find it on their first lookup.
    // Like s_bus it lives for the whole boot, including retries of init().
    static i2c_master_bus_handle_t master = nullptr;
    if (master == nullptr) {
        i2c_master_bus_config_t config = {};
        config.i2c_port = port;
        config.sda_io_num = (gpio_num_t)sda;
        config.scl_io_num = (gpio_num_t)scl;
        config.clk_source = I2C_CLK_SRC_DEFAULT;
        config.glitch_ignore_cnt = 7;
        config.flags.enable_internal_pullup = true;
        esp_err_t err = i2c_new_master_bus(&config, &master);
        if (err != ESP_OK) {
            return err;
        }
    }
    if (s_bus == nullptr) {
        s_bus = new i2c_bus_tools();
    }
    s_bus->set_i2c_config((gpio_num_t)sda, (gpio_num_t)scl, hz, (i2c_port_t)port);
    return s_bus->init();
}

/* `scan_and_add_i2c_bus_devices()`: each chip that answers gets a device at the bus's clock. */
int fc_i2c_tools_scan(void)
{
    if (s_bus == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    return s_bus->scan_and_add_i2c_bus_devices();
}

/* Whether the scans found a chip at `addr`. */
bool fc_i2c_tools_found(uint8_t addr)
{
    return s_bus != nullptr && s_bus->get_i2c_device_handle(addr) != NULL;
}

int fc_i2c_read_word(uint8_t addr, uint8_t reg, uint8_t *bytes)
{
    if (!fc_i2c_tools_found(addr)) return ESP_ERR_NOT_FOUND;
    return read_word(s_bus->get_i2c_device_handle(addr), reg, bytes);
}

/* The ESP-IDF master bus under the tools' bus, for the other drivers. */
i2c_master_bus_handle_t fc_i2c_tools_master(void)
{
    return s_bus == nullptr ? NULL : s_bus->get_i2c_master_bus_handle();
}

/* ---- rx8130_tools ---- */

/* `init(bus, &device, GPIO_NUM_NC)` with the bus tools' device at 0x32, as `app_main()` does;
 * ESP_ERR_NOT_FOUND when the scans did not find the chip. */
int fc_rtc_begin(void)
{
    if (s_bus == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    i2c_bus_device_handle_t device = s_bus->get_i2c_device_handle(FC_RX8130_ADDR);
    if (device == NULL) {
        return ESP_ERR_NOT_FOUND;
    }
    if (s_rtc == nullptr) {
        s_rtc = new fc_rx8130();
    }
    return s_rtc->init(s_bus->get_i2c_bus_handle(), &device, GPIO_NUM_NC) ? ESP_OK : ESP_FAIL;
}

/* The flags and both control registers, read before anything is written. */
int fc_rtc_registers(uint8_t *flags, uint8_t *control0, uint8_t *control1)
{
    if (s_rtc == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    *flags = s_rtc->readRegister8(FC_RX8130_REG_FLAG);
    *control0 = s_rtc->readRegister8(FC_RX8130_REG_CTRL0);
    *control1 = s_rtc->readRegister8(FC_RX8130_REG_CTRL1);
    return ESP_OK;
}

/* The time (UTC), `getTime()`'s: the year in full, the month 1–12.
 *
 * `rx8130_tools` stores `tm_mon` (0–11) in the month register as it is, where the chip counts
 * months 1–12 (Epson's RX8130CE manual; the Linux driver `rx8130_tools` cites adds 1 when it
 * writes and subtracts 1 when it reads). This shim keeps to the chip's: the register's value is
 * the month. */
int fc_rtc_get_time(int *year, int *month, int *day, int *hour, int *minute, int *second)
{
    if (s_rtc == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    struct tm time;
    memset(&time, 0, sizeof(time));
    s_rtc->getTime(&time);
    *year = time.tm_year + 1900;
    *month = time.tm_mon;
    *day = time.tm_mday;
    *hour = time.tm_hour;
    *minute = time.tm_min;
    *second = time.tm_sec;
    return ESP_OK;
}

/* `initBat()`: the backup supply's switch and its charging on (control register 1, bits 4 and
 * 5); control register 1 as it is then. */
int fc_rtc_init_backup(uint8_t *control1)
{
    if (s_rtc == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    s_rtc->initBat();
    *control1 = s_rtc->readRegister8(FC_RX8130_REG_CTRL1);
    return ESP_OK;
}

/* The interrupt flags cleared, as `clearIrqFlags()`, but for the lost-time flag (VLF), kept until
 * the clock is set: `clearIrqFlags()` writes 0 to them all. */
int fc_rtc_clear_interrupt_flags(void)
{
    if (s_rtc == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    uint8_t flags = s_rtc->readRegister8(FC_RX8130_REG_FLAG);
    s_rtc->writeRegister8(FC_RX8130_REG_FLAG, flags & FC_RX8130_FLAG_VLF);
    return ESP_OK;
}

/* Sets the clock (UTC) with `setTime()`, then clears its flags, the lost-time flag among them
 * (`clearIrqFlags()`). `month` is 1–12, `weekday` 0–6 (Sunday 0).
 *
 * `setTime()` writes `tm_mon` and `tm_wday` in BCD as they are: `month` is given in `tm_mon`
 * (the chip counts 1–12, see `fc_rtc_get_time`), and the weekday as the decimal number whose BCD
 * is the chip's one bit a day (1, 2, 4, 8, 10, 20, 40). */
int fc_rtc_set_time(int year, int month, int day, int hour, int minute, int second, int weekday)
{
    if (s_rtc == nullptr) {
        return ESP_ERR_INVALID_STATE;
    }
    static const int ONE_BIT_BCD[7] = {1, 2, 4, 8, 10, 20, 40};
    if (weekday < 0 || weekday > 6 || year < 2000 || year > 2099) {
        return ESP_ERR_INVALID_ARG;
    }
    struct tm time;
    memset(&time, 0, sizeof(time));
    time.tm_year = year - 1900;
    time.tm_mon = month;
    time.tm_mday = day;
    time.tm_hour = hour;
    time.tm_min = minute;
    time.tm_sec = second;
    time.tm_wday = ONE_BIT_BCD[weekday];
    s_rtc->setTime(&time);
    s_rtc->clearIrqFlags();
    return ESP_OK;
}

}  // extern "C"
