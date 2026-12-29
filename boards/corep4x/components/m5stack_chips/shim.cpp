/*
 * FemtoChess's thin C interface to M5Stack's M5PM1 and M5IOE1 drivers (C++ classes), for the
 * firmware's Rust (boards/corep4x/src/ffi/chips.rs declares these functions). One instance of each
 * driver, created by its `begin`; each function calls one method of the driver and returns the
 * driver's error code (0: done; the driver not begun: its "not initialised" code). The Rust side
 * holds a lock around every call: the drivers are not thread-safe.
 */
#include "M5IOE1.h"
#include "M5PM1.h"
#include "battery.h"

static M5PM1 *s_pm1 = nullptr;
static i2c_master_dev_handle_t s_supply = nullptr;
static M5IOE1 *s_ioe1 = nullptr;

extern "C" {

/* ---- M5PM1, the power management chip ---- */

int fc_pm1_begin(i2c_master_bus_handle_t bus, uint8_t addr, uint32_t speed)
{
    if (s_pm1 == nullptr) {
        s_pm1 = new M5PM1();
    }
    m5pm1_err_t err = s_pm1->begin(bus, addr, speed);
    // PWR_SRC is a bit mask. The driver's getter casts it to an enum that
    // cannot represent USB + BAT. Use the same speed as the driver, since
    // the 400 kHz scan handle can fail on this chip. Failure to allocate
    // this optional reader must not prevent power management from starting.
    if (err == M5PM1_OK && s_supply == nullptr) {
        i2c_device_config_t cfg = {};
        cfg.dev_addr_length = I2C_ADDR_BIT_LEN_7;
        cfg.device_address = addr;
        cfg.scl_speed_hz = speed;
        if (i2c_master_bus_add_device(bus, &cfg, &s_supply) != ESP_OK) {
            s_supply = nullptr;
        }
    }
    return err;
}

#define PM1_OR_FAIL()                \
    if (s_pm1 == nullptr) {          \
        return M5PM1_ERR_NOT_INIT;   \
    }

/* id, model, hardware and software versions */
int fc_pm1_info(uint8_t *out)
{
    PM1_OR_FAIL();
    m5pm1_err_t err = s_pm1->getDeviceId(&out[0]);
    if (err == M5PM1_OK) err = s_pm1->getDeviceModel(&out[1]);
    if (err == M5PM1_OK) err = s_pm1->getHwVersion(&out[2]);
    if (err == M5PM1_OK) err = s_pm1->getSwVersion(&out[3]);
    return err;
}

int fc_pm1_wdt_set(uint8_t seconds)
{
    PM1_OR_FAIL();
    return s_pm1->wdtSet(seconds);
}

int fc_pm1_set_power_config(uint8_t mask, uint8_t value)
{
    PM1_OR_FAIL();
    return s_pm1->setPowerConfig(mask, value);
}

int fc_pm1_set_charge_enable(bool enable)
{
    PM1_OR_FAIL();
    return s_pm1->setChargeEnable(enable);
}

int fc_pm1_set_single_reset_disable(bool disable)
{
    PM1_OR_FAIL();
    return s_pm1->setSingleResetDisable(disable);
}

int fc_pm1_irq_set_gpio_mask_all(bool masked)
{
    PM1_OR_FAIL();
    return s_pm1->irqSetGpioMaskAll(masked ? M5PM1_IRQ_MASK_ENABLE : M5PM1_IRQ_MASK_DISABLE);
}

int fc_pm1_irq_set_gpio_mask(uint8_t gpio, bool masked)
{
    PM1_OR_FAIL();
    return s_pm1->irqSetGpioMask((m5pm1_irq_gpio_t)(1u << gpio),
                                 masked ? M5PM1_IRQ_MASK_ENABLE : M5PM1_IRQ_MASK_DISABLE);
}

int fc_pm1_irq_set_sys_mask_all(bool masked)
{
    PM1_OR_FAIL();
    return s_pm1->irqSetSysMaskAll(masked ? M5PM1_IRQ_MASK_ENABLE : M5PM1_IRQ_MASK_DISABLE);
}

int fc_pm1_irq_clear_all(void)
{
    PM1_OR_FAIL();
    m5pm1_err_t err = s_pm1->irqClearGpioAll();
    if (err == M5PM1_OK) err = s_pm1->irqClearSysAll();
    return err;
}

int fc_pm1_gpio_set_func(uint8_t pin, uint8_t func)
{
    PM1_OR_FAIL();
    return s_pm1->gpioSetFunc((m5pm1_gpio_num_t)pin, (m5pm1_gpio_func_t)func);
}

int fc_pm1_gpio_set_pull(uint8_t pin, uint8_t pull)
{
    PM1_OR_FAIL();
    return s_pm1->gpioSetPull((m5pm1_gpio_num_t)pin, (m5pm1_gpio_pull_t)pull);
}

int fc_pm1_gpio_set_drive(uint8_t pin, uint8_t drive)
{
    PM1_OR_FAIL();
    return s_pm1->gpioSetDrive((m5pm1_gpio_num_t)pin, (m5pm1_gpio_drive_t)drive);
}

int fc_pm1_gpio_set_mode(uint8_t pin, uint8_t mode)
{
    PM1_OR_FAIL();
    return s_pm1->gpioSetMode((m5pm1_gpio_num_t)pin, (m5pm1_gpio_mode_t)mode);
}

/* what woke it, then cleared */
int fc_pm1_take_wake_source(uint8_t *sources)
{
    PM1_OR_FAIL();
    return s_pm1->getWakeSource(sources, M5PM1_CLEAN_ALL);
}

int fc_pm1_ensure_battery_cutoff(uint8_t *level)
{
    return ensure_battery_cutoff(s_supply, level);
}

int fc_pm1_get_power_source(uint8_t *source)
{
    if (s_supply == nullptr) return M5PM1_ERR_I2C_CONFIG;
    return fc_i2c_read_byte(s_supply, M5PM1_REG_PWR_SRC, source) == ESP_OK
        ? M5PM1_OK : M5PM1_ERR_I2C_COMM;
}

/* battery, 5 V input and 5 V port, in millivolts */
int fc_pm1_read_voltages(uint16_t *out)
{
    PM1_OR_FAIL();
    m5pm1_err_t err = s_pm1->readVbat(&out[0]);
    if (err == M5PM1_OK) err = s_pm1->readVin(&out[1]);
    if (err == M5PM1_OK) err = s_pm1->read5VInOut(&out[2]);
    return err;
}

int fc_pm1_shutdown(void)
{
    PM1_OR_FAIL();
    return s_pm1->shutdown();
}

/* ---- M5IOE1, the I/O expander ---- */

int fc_ioe1_begin(i2c_master_bus_handle_t bus, uint8_t addr, uint32_t speed)
{
    if (s_ioe1 == nullptr) {
        s_ioe1 = new M5IOE1();
    }
    /* No interrupt handling (the factory firmware polls for the card detect's interrupt). */
    return s_ioe1->begin(bus, addr, speed, M5IOE1_INT_MODE_DISABLED);
}

#define IOE1_OR_FAIL()               \
    if (s_ioe1 == nullptr) {         \
        return M5IOE1_ERR_NOT_INIT;  \
    }

int fc_ioe1_info(uint16_t *uid, uint8_t *version)
{
    IOE1_OR_FAIL();
    m5ioe1_err_t err = s_ioe1->getUID(uid);
    if (err == M5IOE1_OK) err = s_ioe1->getVersion(version);
    return err;
}

int fc_ioe1_pin_mode(uint8_t pin, uint8_t mode)
{
    IOE1_OR_FAIL();
    m5ioe1_err_t err = M5IOE1_OK;
    s_ioe1->pinModeWithRes(pin, mode, &err);
    return err;
}

int fc_ioe1_set_drive_mode(uint8_t pin, uint8_t mode)
{
    IOE1_OR_FAIL();
    return s_ioe1->setDriveMode(pin, mode);
}

int fc_ioe1_digital_write(uint8_t pin, uint8_t value)
{
    IOE1_OR_FAIL();
    m5ioe1_err_t err = M5IOE1_OK;
    s_ioe1->digitalWriteWithRes(pin, value, &err);
    return err;
}

int fc_ioe1_digital_read(uint8_t pin, int *value)
{
    IOE1_OR_FAIL();
    m5ioe1_err_t err = M5IOE1_OK;
    *value = s_ioe1->digitalReadWithRes(pin, &err);
    return err;
}

int fc_ioe1_set_pwm_frequency(uint16_t frequency)
{
    IOE1_OR_FAIL();
    return s_ioe1->setPwmFrequency(frequency);
}

int fc_ioe1_set_pwm_duty(uint8_t channel, uint8_t duty, bool polarity, bool enable)
{
    IOE1_OR_FAIL();
    return s_ioe1->setPwmDuty(channel, duty, polarity, enable);
}

}  // extern "C"
