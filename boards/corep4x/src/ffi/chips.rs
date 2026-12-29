//! M5Stack's drivers for the power management chip (M5PM1) and the I/O expander (M5IOE1), built
//! from their C++ sources as published (`components/m5stack_chips`, MIT) and called through a
//! thin C interface of ours (`components/m5stack_chips/shim.cpp`). Each driver is one instance in
//! the C++ side; every call to it takes its lock, the drivers not being thread-safe.
//!
//! The constants below are the libraries' (`M5PM1.h`, `M5IOE1.h`), given here by value.

use std::ffi::c_int;
use std::fmt;
use std::sync::Mutex;

use super::i2c::Bus;

mod raw {
    use std::ffi::c_int;

    use esp_idf_svc::sys::i2c_master_bus_handle_t;

    // The shim's functions (`shim.cpp`): each returns the driver's error code, 0 when done.
    unsafe extern "C" {
        pub(super) fn fc_pm1_begin(bus: i2c_master_bus_handle_t, addr: u8, speed: u32) -> c_int;
        pub(super) fn fc_pm1_info(out: *mut u8) -> c_int;
        pub(super) fn fc_pm1_wdt_set(seconds: u8) -> c_int;
        pub(super) fn fc_pm1_set_power_config(mask: u8, value: u8) -> c_int;
        pub(super) fn fc_pm1_set_charge_enable(enable: bool) -> c_int;
        pub(super) fn fc_pm1_set_single_reset_disable(disable: bool) -> c_int;
        pub(super) fn fc_pm1_irq_set_gpio_mask_all(masked: bool) -> c_int;
        pub(super) fn fc_pm1_irq_set_gpio_mask(gpio: u8, masked: bool) -> c_int;
        pub(super) fn fc_pm1_irq_set_sys_mask_all(masked: bool) -> c_int;
        pub(super) fn fc_pm1_irq_clear_all() -> c_int;
        pub(super) fn fc_pm1_gpio_set_func(pin: u8, func: u8) -> c_int;
        pub(super) fn fc_pm1_gpio_set_pull(pin: u8, pull: u8) -> c_int;
        pub(super) fn fc_pm1_gpio_set_drive(pin: u8, drive: u8) -> c_int;
        pub(super) fn fc_pm1_gpio_set_mode(pin: u8, mode: u8) -> c_int;
        pub(super) fn fc_pm1_take_wake_source(sources: *mut u8) -> c_int;
        pub(super) fn fc_pm1_get_power_source(source: *mut u8) -> c_int;
        pub(super) fn fc_pm1_ensure_battery_cutoff(level: *mut u8) -> c_int;
        pub(super) fn fc_pm1_read_voltages(out: *mut u16) -> c_int;
        pub(super) fn fc_pm1_shutdown() -> c_int;

        pub(super) fn fc_ioe1_begin(bus: i2c_master_bus_handle_t, addr: u8, speed: u32) -> c_int;
        pub(super) fn fc_ioe1_info(uid: *mut u16, version: *mut u8) -> c_int;
        pub(super) fn fc_ioe1_pin_mode(pin: u8, mode: u8) -> c_int;
        pub(super) fn fc_ioe1_set_drive_mode(pin: u8, mode: u8) -> c_int;
        pub(super) fn fc_ioe1_digital_write(pin: u8, value: u8) -> c_int;
        pub(super) fn fc_ioe1_digital_read(pin: u8, value: *mut c_int) -> c_int;
        pub(super) fn fc_ioe1_set_pwm_frequency(frequency: u16) -> c_int;
        pub(super) fn fc_ioe1_set_pwm_duty(
            channel: u8,
            duty: u8,
            polarity: bool,
            enable: bool,
        ) -> c_int;
    }
}

/// A driver's error code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChipError {
    pub chip: &'static str,
    pub code: c_int,
}

impl fmt::Display for ChipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `m5pm1_err_t` and `m5ioe1_err_t` (the same codes).
        let name = match self.code {
            -1 => "failed",
            -2 => "I2C configuration",
            -3 => "rule violation",
            -4 => "invalid argument",
            -5 => "timeout",
            -6 => "not supported",
            -7 => "I2C communication",
            -8 => "not initialised",
            -9 => "internal error",
            -10 => "read back differs",
            _ => "error",
        };
        write!(f, "{}: {name} ({})", self.chip, self.code)
    }
}

impl std::error::Error for ChipError {}

fn check(chip: &'static str, code: c_int) -> Result<(), ChipError> {
    if code == 0 {
        Ok(())
    } else {
        Err(ChipError { chip, code })
    }
}

/// The M5PM1's identity: id, model, hardware and firmware versions.
pub(crate) type Identity = [u8; 4];

/// The power management chip's GPIO settings (`m5pm1_gpio_func_t`, `_pull_t`, `_drive_t`,
/// `_mode_t`).
pub(crate) mod pm1 {
    pub(crate) const ADDRESS: u8 = 0x6E;
    /// The clock the factory firmware asks (`pm1.begin(bus, I2C_ADDR_PM1, 100000)`).
    pub(crate) const HZ: u32 = 100_000;
    pub(crate) const FUNC_GPIO: u8 = 0b00;
    pub(crate) const FUNC_IRQ: u8 = 0b01;
    pub(crate) const PULL_UP: u8 = 0b01;
    pub(crate) const DRIVE_PUSH_PULL: u8 = 0;
    pub(crate) const DRIVE_OPEN_DRAIN: u8 = 1;
    pub(crate) const MODE_INPUT: u8 = 0;
    /// `M5PM1_PWR_CFG_LED_CTRL`.
    pub(crate) const LED_CTRL: u8 = 1 << 4;
    /// `M5PM1_WAKE_SRC_*`, bit by bit.
    pub(crate) const WAKE_SOURCES: [&str; 7] = [
        "timer",
        "5 V input plugged",
        "power button",
        "reset button",
        "restart command",
        "external GPIO",
        "5 V port plugged",
    ];
}

/// The I/O expander's pin settings (Arduino-like values of `M5IOE1.h`).
pub(crate) mod ioe1 {
    /// `M5IOE1_AUTODETECT_ADDR`: the driver looks at 0x4F, 0x6F, 0x70–0x76, 0x50.
    pub(crate) const AUTODETECT: u8 = 0xFF;
    /// The clock the factory firmware asks (`M5IOE1_I2C_FREQ_400K`).
    pub(crate) const HZ: u32 = 400_000;
    pub(crate) const INPUT_PULLUP: u8 = 0x05;
    pub(crate) const OUTPUT: u8 = 0x03;
    pub(crate) const DRIVE_PUSH_PULL: u8 = 0;
    pub(crate) const DRIVE_OPEN_DRAIN: u8 = 1;
}

/// The M5PM1 driver's lock.
static PM1: Mutex<()> = Mutex::new(());
/// The M5IOE1 driver's lock.
static IOE1: Mutex<()> = Mutex::new(());

/// Runs `call` under `lock` (a poisoned lock is taken all the same: the driver holds no Rust
/// state).
fn locked(lock: &Mutex<()>, call: impl FnOnce() -> c_int) -> c_int {
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    call()
}

/// The power management chip, its driver begun.
#[derive(Clone, Debug)]
pub(crate) struct Pmic(());

impl Pmic {
    /// The driver's `begin()` on the bus: the chip found, woken and identified (100 kHz, again
    /// after 800 ms, then 400 kHz), its I2C sleep turned off.
    pub(crate) fn begin(bus: &Bus) -> Result<Pmic, ChipError> {
        let handle = bus.handle();
        // SAFETY: the bus's handle is valid for the program's life.
        let code = locked(&PM1, || unsafe {
            raw::fc_pm1_begin(handle, pm1::ADDRESS, pm1::HZ)
        });
        check("M5PM1", code).map(|()| Pmic(()))
    }

    fn call(&self, call: impl FnOnce() -> c_int) -> Result<(), ChipError> {
        check("M5PM1", locked(&PM1, call))
    }

    pub(crate) fn identity(&self) -> Result<Identity, ChipError> {
        let mut out = [0; 4];
        // SAFETY: the shim writes the four bytes of `out`.
        self.call(|| unsafe { raw::fc_pm1_info(out.as_mut_ptr()) })?;
        Ok(out)
    }

    pub(crate) fn set_watchdog(&self, seconds: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_wdt_set(seconds) })
    }

    pub(crate) fn set_power_config(&self, mask: u8, value: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_set_power_config(mask, value) })
    }

    pub(crate) fn set_charging(&self, on: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_set_charge_enable(on) })
    }

    pub(crate) fn set_single_reset_disabled(&self, disabled: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_set_single_reset_disable(disabled) })
    }

    pub(crate) fn mask_gpio_interrupts(&self, masked: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_irq_set_gpio_mask_all(masked) })
    }

    pub(crate) fn mask_gpio_interrupt(&self, gpio: u8, masked: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_irq_set_gpio_mask(gpio, masked) })
    }

    pub(crate) fn mask_system_interrupts(&self, masked: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_irq_set_sys_mask_all(masked) })
    }

    /// Clears the GPIOs' and the system's interrupt flags.
    pub(crate) fn clear_interrupts(&self) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_irq_clear_all() })
    }

    pub(crate) fn gpio_set_function(&self, pin: u8, function: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_pm1_gpio_set_func(pin, function) })
    }

    pub(crate) fn gpio_set_pull(&self, pin: u8, pull: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_pm1_gpio_set_pull(pin, pull) })
    }

    pub(crate) fn gpio_set_drive(&self, pin: u8, drive: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_pm1_gpio_set_drive(pin, drive) })
    }

    pub(crate) fn gpio_set_mode(&self, pin: u8, mode: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_pm1_gpio_set_mode(pin, mode) })
    }

    /// What woke the chip ([`pm1::WAKE_SOURCES`], a bit each), its flags then cleared.
    pub(crate) fn take_wake_sources(&self) -> Result<u8, ChipError> {
        let mut sources = 0;
        // SAFETY: the shim writes `sources`.
        self.call(|| unsafe { raw::fc_pm1_take_wake_source(&raw mut sources) })?;
        Ok(sources)
    }

    pub(crate) fn ensure_battery_cutoff(&self) -> Result<u8, ChipError> {
        let mut level = 0;
        // SAFETY: the synchronous call writes one byte to the live local under the PM1 lock.
        self.call(|| unsafe { raw::fc_pm1_ensure_battery_cutoff(&raw mut level) })?;
        Ok(level)
    }

    pub(crate) fn power_source(
        &self,
    ) -> Result<femtochess_board_logic::battery::Sources, ChipError> {
        let mut source = 0;
        // SAFETY: the shim writes one byte to the live local before returning success.
        self.call(|| unsafe { raw::fc_pm1_get_power_source(&raw mut source) })?;
        Ok(femtochess_board_logic::battery::Sources::new(source))
    }

    /// The battery's, the 5 V input's and the 5 V port's voltages, in millivolts.
    pub(crate) fn voltages(&self) -> Result<[u16; 3], ChipError> {
        self.voltmeter().voltages()
    }

    /// Its voltage readings, for another thread (the e-board's, which logs the supply when a
    /// board is plugged).
    pub(crate) fn voltmeter(&self) -> Voltmeter {
        Voltmeter(())
    }

    /// Cuts the power (the driver's `shutdown()`: 120 ms, then the command).
    pub(crate) fn shutdown(&self) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_pm1_shutdown() })
    }
}

/// The power management chip's voltage readings, its driver begun ([`Pmic::voltmeter`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Voltmeter(());

impl Voltmeter {
    /// The battery's, the 5 V input's and the 5 V port's voltages, in millivolts.
    pub(crate) fn voltages(&self) -> Result<[u16; 3], ChipError> {
        let mut out = [0; 3];
        // SAFETY: the shim writes the three values of `out`; the driver was begun (a voltmeter
        // comes from a begun `Pmic`), and its lock is taken.
        let code = locked(&PM1, || unsafe {
            raw::fc_pm1_read_voltages(out.as_mut_ptr())
        });
        check("M5PM1", code)?;
        Ok(out)
    }
}

/// The I/O expander, its driver begun.
#[derive(Clone, Debug)]
pub(crate) struct Expander(());

impl Expander {
    /// The driver's `begin()` with the auto-detect address, as the factory firmware calls it:
    /// each candidate address's revision checked, the chip started (100 kHz, again after
    /// 800 ms, then 400 kHz), its I2C configuration set (no sleep, 400 kHz mode). No interrupt
    /// handling.
    pub(crate) fn begin(bus: &Bus) -> Result<Expander, ChipError> {
        let handle = bus.handle();
        // SAFETY: the bus's handle is valid for the program's life.
        let code = locked(&IOE1, || unsafe {
            raw::fc_ioe1_begin(handle, ioe1::AUTODETECT, ioe1::HZ)
        });
        check("M5IOE1", code).map(|()| Expander(()))
    }

    fn call(&self, call: impl FnOnce() -> c_int) -> Result<(), ChipError> {
        check("M5IOE1", locked(&IOE1, call))
    }

    /// Its UID and firmware version.
    pub(crate) fn identity(&self) -> Result<(u16, u8), ChipError> {
        let (mut uid, mut version) = (0, 0);
        // SAFETY: the shim writes `uid` and `version`.
        self.call(|| unsafe { raw::fc_ioe1_info(&raw mut uid, &raw mut version) })?;
        Ok((uid, version))
    }

    /// The driver's `pinMode()`, read back.
    pub(crate) fn pin_mode(&self, pin: u8, mode: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_ioe1_pin_mode(pin, mode) })
    }

    pub(crate) fn set_drive_mode(&self, pin: u8, mode: u8) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_ioe1_set_drive_mode(pin, mode) })
    }

    /// The driver's `digitalWrite()`, read back.
    pub(crate) fn write(&self, pin: u8, high: bool) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_ioe1_digital_write(pin, u8::from(high)) })
    }

    pub(crate) fn read(&self, pin: u8) -> Result<bool, ChipError> {
        let mut value = 0;
        // SAFETY: the shim writes `value`.
        self.call(|| unsafe { raw::fc_ioe1_digital_read(pin, &raw mut value) })?;
        Ok(value != 0)
    }

    /// One of its outputs, for another thread: the pin `pin` (0 to 13 for IO1 to IO14).
    pub(crate) fn output(&self, pin: u8) -> Output {
        Output(pin)
    }

    pub(crate) fn set_pwm_frequency(&self, hz: u16) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver.
        self.call(|| unsafe { raw::fc_ioe1_set_pwm_frequency(hz) })
    }

    pub(crate) fn set_pwm_duty(
        &self,
        channel: u8,
        percent: u8,
        inverted: bool,
        enabled: bool,
    ) -> Result<(), ChipError> {
        // SAFETY: a call to the begun driver, which checks its arguments.
        self.call(|| unsafe { raw::fc_ioe1_set_pwm_duty(channel, percent, inverted, enabled) })
    }
}

/// One of the expander's outputs, its driver begun ([`Expander::output`]): to switch it from
/// another thread (the loudspeaker's amplifier, from the sound's).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Output(u8);

impl Output {
    /// The pin made a push-pull output at `high`, as the factory firmware's setters do
    /// (`pinMode()`, then `digitalWrite()`, each read back).
    pub(crate) fn set(&self, high: bool) -> Result<(), ChipError> {
        let pin = self.0;
        check(
            "M5IOE1",
            // SAFETY: a call to the begun driver (an output comes from a begun `Expander`), which
            // checks its arguments, under its lock.
            locked(&IOE1, || unsafe {
                raw::fc_ioe1_pin_mode(pin, ioe1::OUTPUT)
            }),
        )?;
        check(
            "M5IOE1",
            // SAFETY: as above.
            locked(&IOE1, || unsafe {
                raw::fc_ioe1_digital_write(pin, u8::from(high))
            }),
        )
    }
}
