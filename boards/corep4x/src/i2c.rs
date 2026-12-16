//! The internal I2C bus (SDA GPIO 11, SCL GPIO 9, I2C port 0, as in M5Stack's factory firmware's
//! pin map): the power management chip and the I/O expander now; the clock, the touch panel, the
//! audio codec and ADC and the IMU later, all through C drivers.
//!
//! The bus is ESP-IDF's I2C master driver (ESP-IDF v6 has no other), created once and never
//! deleted. [`Bus::handle`] lends its `i2c_master_bus_handle_t` to the C drivers: M5Stack's
//! (`chips.rs`) and ESP-IDF's components to come (`esp_lcd_touch`, `esp_codec_dev`) each add their
//! own devices to it (`i2c_master_bus_add_device`), each at its own clock. The driver takes the
//! bus's lock for each transaction, so they may be used from different tasks. Our transactions
//! (and M5Stack's, `components/m5stack_chips/i2c_timeouts.h`) give up after [`TIMEOUT_MS`].

use std::ptr;
use std::sync::OnceLock;

use esp_idf_svc::sys::{
    ESP_ERR_NOT_FOUND, EspError, esp, gpio_num_t, i2c_master_bus_config_t, i2c_master_bus_handle_t,
    i2c_master_probe, i2c_new_master_bus, soc_periph_i2c_clk_src_t_I2C_CLK_SRC_DEFAULT,
};

/// The bus's pins and port.
pub const SDA: gpio_num_t = 11;
pub const SCL: gpio_num_t = 9;
const PORT: i32 = 0;
/// How long a transaction may take before it is given up.
pub const TIMEOUT_MS: i32 = 100;

/// The bus, once created.
static BUS: OnceLock<Bus> = OnceLock::new();

/// The internal I2C bus.
#[derive(Debug)]
pub struct Bus(i2c_master_bus_handle_t);

// SAFETY: the handle is ESP-IDF's master bus, never deleted; the driver serialises the
// transactions of its devices under the bus's lock, from any task.
unsafe impl Send for Bus {}
// SAFETY: as above: the handle is only passed to the driver's thread-safe functions.
unsafe impl Sync for Bus {}

impl Bus {
    /// The bus, created on the first call; ESP-IDF's error if it could not be created.
    pub fn get() -> Result<&'static Bus, EspError> {
        if let Some(bus) = BUS.get() {
            return Ok(bus);
        }
        let mut config = i2c_master_bus_config_t {
            i2c_port: PORT,
            sda_io_num: SDA,
            scl_io_num: SCL,
            glitch_ignore_cnt: 7,
            intr_priority: 0,
            trans_queue_depth: 0,
            ..Default::default()
        };
        config.__bindgen_anon_1.clk_source = soc_periph_i2c_clk_src_t_I2C_CLK_SRC_DEFAULT;
        config.flags.set_enable_internal_pullup(1);
        let mut handle = ptr::null_mut();
        // SAFETY: `config` is a complete configuration, read during the call; `handle` receives
        // the new bus.
        esp!(unsafe { i2c_new_master_bus(&config, &mut handle) })?;
        Ok(BUS.get_or_init(|| Bus(handle)))
    }

    /// The bus's handle, for the C drivers: it stays valid for the program's life.
    pub fn handle(&self) -> i2c_master_bus_handle_t {
        self.0
    }

    /// Whether a chip acknowledges `address` (a start, the address, a stop, at 100 kHz); an
    /// error when the bus itself fails (no pull-ups, a chip holding a line low).
    pub fn probe(&self, address: u8) -> Result<bool, EspError> {
        // SAFETY: a transaction on the live bus.
        match esp!(unsafe { i2c_master_probe(self.0, address.into(), TIMEOUT_MS) }) {
            Ok(()) => Ok(true),
            Err(e) if e.code() == ESP_ERR_NOT_FOUND => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// The addresses that answer, from 0x08 to 0x77; stops at the first failure of the bus.
    pub fn scan(&self) -> Result<Vec<u8>, EspError> {
        let mut found = Vec::new();
        for address in 0x08..=0x77 {
            if self.probe(address)? {
                found.push(address);
            }
        }
        Ok(found)
    }
}
