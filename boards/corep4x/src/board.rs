//! The board's bring-up, in the order of M5Stack's factory firmware for the CoreP4X
//! (github.com/m5stack/M5CoreP4X-UserDemo, MIT: `m5_corep4_component.cpp`'s `init()`,
//! `p4_pm1_irq_init()` and setters, `main/main.cpp`'s `app_main()`, the pins of
//! `m5_corep4_pinmap.h`), with its delays. Each step logs what it found, numbered: the bring-up
//! checklist (`README.md`). A step that fails logs its error and the steps that need it are
//! skipped; the boot goes on, and the application does without what is missing.
//!
//! Left to other drivers: the audio codec (the amplifier is kept off, as the factory firmware
//! does until its DAC is set up, #49), the LCD's and touch panel's own set-up and the backlight
//! (#46; their power and reset lines are done here), the C6 module's reset (ESP-Hosted's, #50),
//! the clock (#160: M5Stack's RX8130CE driver is not among the sources used yet), Ethernet, the
//! IMU, the power button's interrupt task.

use std::time::Duration;

use log::{info, warn};

use crate::chips::{ChipError, Expander, Pmic, ioe1, pm1};
use crate::i2c::Bus;
use crate::sdcard::{self, Card};

/// The expander's pins (IO1–IO14 as 0–13, the factory firmware's `M5IOE1_PIN_n` being n − 1).
mod pin {
    /// The audio chips' power (ES8311, ES7210): `Pin_PYB_AU_PWR_EN`, IO1.
    pub const AUDIO_POWER: u8 = 0;
    /// The USB-A host port's 5 V output: `Pin_PYB_USBA_OUT_EN`, IO2.
    pub const USB_A_POWER: u8 = 1;
    /// The loudspeaker's amplifier (AW8737A): `Pin_PYB_SPK_PWR_EN`, IO3.
    pub const AMPLIFIER: u8 = 2;
    /// The USB-C host port's 5 V output: `Pin_PYB_P4USBC_OUT_EN`, IO4.
    pub const USB_C_POWER: u8 = 3;
    /// The Grove port's power: `Pin_PYB_GROVE_PWR_EN`, IO5.
    pub const GROVE_POWER: u8 = 4;
    /// The charger's status: `Pin_PY_CHG_STAT`, IO6 (the factory firmware never reads it).
    pub const CHARGE_STATUS: u8 = 5;
    /// The touch panel's reset (open drain, low: reset): `Pin_PYB_TP_RST`, IO8.
    pub const TOUCH_RESET: u8 = 7;
    /// The LCD's backlight, PWM channel 0: `Pin_PYB_LCD_BL_PWM`, IO9.
    pub const BACKLIGHT: u8 = 8;
    /// The LCD's power: `Pin_PYB_LCD_PWR_EN`, IO10.
    pub const LCD_POWER: u8 = 9;
    /// The LCD's reset (open drain, low: reset): `Pin_PYB_LCD_RST`, IO11.
    pub const LCD_RESET: u8 = 10;
    /// The peripherals' 3.3 V rail, L3B (the SD card among them): `Pin_PYB_L3B_EN`, IO12.
    pub const L3B_POWER: u8 = 11;
    /// The SD card's detect switch (low: a card): `Pin_PYB_SD_DECT`, IO13.
    pub const SD_DETECT: u8 = 12;
}

/// The power management chip's GPIOs (`PYG0_IMU_INT`, `PYG1_CHG_PROG`, `PYG2_IRQ`).
mod pmic_pin {
    pub const IMU_INTERRUPT: u8 = 0;
    /// The charger's current: driven low 650 mA, high impedance 180 mA.
    pub const CHARGE_CURRENT: u8 = 1;
    /// The chip's interrupt output, to the ESP32-P4's GPIO 0.
    pub const INTERRUPT: u8 = 2;
}

/// The backlight's PWM channel and frequency (`set_lcd_brightness()`).
const BACKLIGHT_PWM: u8 = 0;
const BACKLIGHT_HZ: u16 = 50_000;

/// The steps of the bring-up, for the log.
const STEPS: u8 = 11;

/// What the bring-up found.
#[derive(Debug, Default)]
pub struct Board {
    pmic: Option<Pmic>,
    expander: Option<Expander>,
    card: Option<Card>,
}

/// A setting of a sequence: its name, and what does it.
type Step<'a> = (&'static str, &'a dyn Fn() -> Result<(), ChipError>);

/// Logs step `n`.
fn step(n: u8, what: &str, found: impl std::fmt::Display) {
    info!("bring-up {n}/{STEPS} {what}: {found}");
}

/// Logs step `n`'s failure.
fn failed(n: u8, what: &str, error: impl std::fmt::Display) {
    warn!("bring-up {n}/{STEPS} {what}: FAILED: {error}");
}

/// Logs step `n`, skipped.
fn skipped(n: u8, what: &str, why: &str) {
    warn!("bring-up {n}/{STEPS} {what}: skipped ({why})");
}

/// The steps of a sequence that failed, as a list for the log.
fn report(failures: &[(&str, ChipError)]) -> String {
    failures
        .iter()
        .map(|(name, e)| format!("{name} ({e})"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// An output at `high`, as the factory firmware's setters (`set_lcd_power()`…): the pin made a
/// push-pull output, then its level written.
fn set_output(expander: &Expander, pin: u8, high: bool) -> Result<(), ChipError> {
    expander.pin_mode(pin, ioe1::OUTPUT)?;
    expander.write(pin, high)
}

/// A 5 V output off, 200 ms, on (`app_main()`'s USB-A and USB-C outputs).
fn cycle(expander: &Expander, pin: u8) -> Result<(), ChipError> {
    set_output(expander, pin, false)?;
    std::thread::sleep(Duration::from_millis(200));
    set_output(expander, pin, true)
}

/// A reset line made an open-drain output, low for `low`, released, then `after`
/// (`reset_lcd()`, `reset_touch()`).
fn pulse(expander: &Expander, pin: u8, low: Duration, after: Duration) -> Result<(), ChipError> {
    expander.pin_mode(pin, ioe1::OUTPUT)?;
    expander.set_drive_mode(pin, ioe1::DRIVE_OPEN_DRAIN)?;
    expander.write(pin, false)?;
    std::thread::sleep(low);
    expander.write(pin, true)?;
    std::thread::sleep(after);
    Ok(())
}

/// Runs the bring-up, logging each step.
pub fn bring_up() -> Board {
    let mut board = Board::default();

    // 1. The I2C bus (`init()`: the bus, then a scan of it).
    let bus = match Bus::get() {
        Ok(bus) => {
            match bus.scan() {
                Ok(found) => step(
                    1,
                    "I2C bus (SDA 11, SCL 9)",
                    format!("answering {}", addresses(&found)),
                ),
                Err(e) => failed(1, "I2C bus (SDA 11, SCL 9) scan", e),
            }
            Some(bus)
        }
        Err(e) => {
            failed(1, "I2C bus (SDA 11, SCL 9)", e);
            None
        }
    };

    // 2. The I/O expander (`pyb.begin(bus, 0xFF, 400 kHz)`).
    board.expander = bus.and_then(|bus| match Expander::begin(bus) {
        Ok(expander) => {
            match expander.identity() {
                Ok((uid, version)) => step(
                    2,
                    "I/O expander M5IOE1",
                    format!("UID 0x{uid:04X}, firmware {}", letter(version)),
                ),
                Err(e) => step(2, "I/O expander M5IOE1", format!("begun, identity: {e}")),
            }
            Some(expander)
        }
        Err(e) => {
            failed(2, "I/O expander M5IOE1", e);
            None
        }
    });

    // 3. Its first settings (`init()`): both resets released, the L3B rail on and 50 ms for it,
    // the card detect pulled up.
    if let Some(expander) = &board.expander {
        let mut failures = Vec::new();
        for (name, reset) in [
            ("touch reset", pin::TOUCH_RESET),
            ("LCD reset", pin::LCD_RESET),
        ] {
            let done = expander
                .pin_mode(reset, ioe1::OUTPUT)
                .and_then(|()| expander.set_drive_mode(reset, ioe1::DRIVE_OPEN_DRAIN))
                .and_then(|()| expander.write(reset, true));
            if let Err(e) = done {
                failures.push((name, e));
            }
        }
        if let Err(e) = set_output(expander, pin::L3B_POWER, true) {
            failures.push(("L3B rail", e));
        }
        std::thread::sleep(Duration::from_millis(50));
        if let Err(e) = expander.pin_mode(pin::SD_DETECT, ioe1::INPUT_PULLUP) {
            failures.push(("card detect", e));
        }
        if failures.is_empty() {
            step(
                3,
                "expander's first settings",
                "resets released, L3B rail on, card detect pulled up",
            );
        } else {
            failed(3, "expander's first settings", report(&failures));
        }
    } else {
        skipped(3, "expander's first settings", "no expander");
    }

    // 4. The power management chip (`pm1.begin(bus, 0x6E, 100 kHz)`).
    board.pmic = bus.and_then(|bus| match Pmic::begin(bus) {
        Ok(pmic) => {
            match pmic.identity() {
                Ok([id, model, hardware, software]) => step(
                    4,
                    "power management M5PM1",
                    format!(
                        "id 0x{id:02X}, model 0x{model:02X}, hardware 0x{hardware:02X}, \
                         firmware {}",
                        letter(software)
                    ),
                ),
                Err(e) => step(4, "power management M5PM1", format!("begun, identity: {e}")),
            }
            Some(pmic)
        }
        Err(e) => {
            failed(4, "power management M5PM1", e);
            None
        }
    });

    // 5. Its settings (`init()`, `p4_pm1_irq_init()`): watchdog off, LED off, a single click of
    // the power button no longer restarting the board, the interrupts of its GPIOs masked but the
    // IMU's and those of the system all masked, their flags cleared, GPIO 2 its interrupt output
    // (pulled up, push-pull), GPIO 0 an input; then what woke it.
    if let Some(pmic) = &board.pmic {
        let mut failures = Vec::new();
        let settings: [Step; 5] = [
            ("watchdog off", &|| pmic.set_watchdog(0)),
            ("LED off", &|| pmic.set_power_config(pm1::LED_CTRL, 0)),
            ("single click", &|| pmic.set_single_reset_disabled(true)),
            ("interrupts", &|| {
                pmic.mask_gpio_interrupts(true)?;
                pmic.mask_gpio_interrupt(pmic_pin::IMU_INTERRUPT, false)?;
                pmic.mask_system_interrupts(true)?;
                pmic.clear_interrupts()
            }),
            ("interrupt pins", &|| {
                pmic.gpio_set_function(pmic_pin::INTERRUPT, pm1::FUNC_IRQ)?;
                pmic.gpio_set_pull(pmic_pin::INTERRUPT, pm1::PULL_UP)?;
                pmic.gpio_set_drive(pmic_pin::INTERRUPT, pm1::DRIVE_PUSH_PULL)?;
                pmic.gpio_set_function(pmic_pin::IMU_INTERRUPT, pm1::FUNC_GPIO)?;
                pmic.gpio_set_mode(pmic_pin::IMU_INTERRUPT, pm1::MODE_INPUT)
            }),
        ];
        for (name, setting) in settings {
            if let Err(e) = setting() {
                failures.push((name, e));
            }
        }
        let woken = match pmic.take_wake_sources() {
            Ok(0) => "first power-on or unknown".to_string(),
            Ok(sources) => pm1::WAKE_SOURCES
                .iter()
                .enumerate()
                .filter(|&(bit, _)| sources & (1 << bit) != 0)
                .map(|(_, name)| *name)
                .collect::<Vec<_>>()
                .join(", "),
            Err(e) => format!("unknown ({e})"),
        };
        if failures.is_empty() {
            step(
                5,
                "M5PM1 settings",
                format!("watchdog and LED off, interrupts set; woken by: {woken}"),
            );
        } else {
            failed(
                5,
                "M5PM1 settings",
                format!("{}; woken by: {woken}", report(&failures)),
            );
        }
    } else {
        skipped(5, "M5PM1 settings", "no power management chip");
    }

    // 6. The rails (`app_main()`): L3B on; USB-A 5 V off, 200 ms, on; the audio chips' power on;
    // the amplifier off; the LCD's power on; the Grove port's on; USB-C 5 V off, 200 ms, on; the
    // charger on at 180 mA.
    if let Some(expander) = &board.expander {
        let mut failures = Vec::new();
        let rails: [Step; 7] = [
            ("L3B", &|| set_output(expander, pin::L3B_POWER, true)),
            ("USB-A 5 V", &|| cycle(expander, pin::USB_A_POWER)),
            ("audio power", &|| {
                set_output(expander, pin::AUDIO_POWER, true)
            }),
            ("amplifier off", &|| {
                set_output(expander, pin::AMPLIFIER, false)
            }),
            ("LCD power", &|| set_output(expander, pin::LCD_POWER, true)),
            ("Grove power", &|| {
                set_output(expander, pin::GROVE_POWER, true)
            }),
            ("USB-C 5 V", &|| cycle(expander, pin::USB_C_POWER)),
        ];
        for (name, rail) in rails {
            if let Err(e) = rail() {
                failures.push((name, e));
            }
        }
        if let Some(pmic) = &board.pmic {
            // `set_charge_current(CHARGE_CURRENT_180MA)`: charging on, its current pin an
            // open-drain input (high impedance).
            let charger = pmic
                .set_charging(true)
                .and_then(|()| pmic.gpio_set_mode(pmic_pin::CHARGE_CURRENT, pm1::MODE_INPUT))
                .and_then(|()| {
                    pmic.gpio_set_drive(pmic_pin::CHARGE_CURRENT, pm1::DRIVE_OPEN_DRAIN)
                });
            if let Err(e) = charger {
                failures.push(("charger", e));
            }
        }
        if failures.is_empty() {
            step(
                6,
                "rails",
                "L3B, USB-A 5 V, audio, LCD, Grove, USB-C 5 V on; amplifier off; charging at \
                 180 mA",
            );
        } else {
            failed(6, "rails", report(&failures));
        }
    } else {
        skipped(6, "rails", "no expander");
    }

    // 7. The supply, as the power management chip measures it.
    if let Some(pmic) = &board.pmic {
        let source = match pmic.power_source() {
            Ok(0) => "the 5 V input (USB-C)".to_string(),
            Ok(1) => "the 5 V port".to_string(),
            Ok(2) => "the battery".to_string(),
            Ok(other) => format!("unknown ({other})"),
            Err(e) => format!("unknown ({e})"),
        };
        let voltages = match pmic.voltages() {
            Ok([battery, input, port]) => {
                format!("battery {battery} mV, 5 V input {input} mV, 5 V port {port} mV")
            }
            Err(e) => format!("voltages unknown ({e})"),
        };
        let charge = match board.expander.as_ref().map(|e| e.read(pin::CHARGE_STATUS)) {
            Some(Ok(high)) => format!("charge status pin {}", if high { "high" } else { "low" }),
            Some(Err(e)) => format!("charge status pin unknown ({e})"),
            None => "charge status pin unknown (no expander)".to_string(),
        };
        step(7, "supply", format!("from {source}; {voltages}; {charge}"));
    } else {
        skipped(7, "supply", "no power management chip");
    }

    // 8. The LCD's and touch panel's power and resets (`app_main()` before their set-up): the
    // LCD's power on; its reset low 100 ms, then 120 ms for it to start; the touch panel's reset
    // low 100 ms. The backlight stays off until the LCD's driver (#46).
    if let Some(expander) = &board.expander {
        let done = set_output(expander, pin::LCD_POWER, true)
            .and_then(|()| {
                pulse(
                    expander,
                    pin::LCD_RESET,
                    Duration::from_millis(100),
                    Duration::from_millis(120),
                )
            })
            .and_then(|()| {
                pulse(
                    expander,
                    pin::TOUCH_RESET,
                    Duration::from_millis(100),
                    Duration::ZERO,
                )
            });
        match done {
            Ok(()) => step(
                8,
                "LCD and touch panel",
                "powered, reset pulses done; backlight off until the LCD's driver (#46)",
            ),
            Err(e) => failed(8, "LCD and touch panel", e),
        }
    } else {
        skipped(8, "LCD and touch panel", "no expander");
    }

    // 9. The bus again, the rails up (`init()` scans it again after the power chip).
    if let Some(bus) = bus {
        match bus.scan() {
            Ok(found) => step(
                9,
                "I2C bus, rails up",
                format!("answering {}", addresses(&found)),
            ),
            Err(e) => failed(9, "I2C bus, rails up", e),
        }
    }

    // 10. The SD card (`app_main()`): its detect switch read, then mounted in SPI mode. Without
    // the expander, mounted all the same.
    let detected = board
        .expander
        .as_ref()
        .map(|expander| expander.read(pin::SD_DETECT).map(|high| !high));
    match detected {
        Some(Ok(false)) => step(10, "SD card", "none in the slot (detect switch open)"),
        _ => {
            let detect = match detected {
                Some(Ok(_)) => "detected",
                Some(Err(_)) | None => "detect switch unread",
            };
            match sdcard::mount() {
                Ok(card) => {
                    step(
                        10,
                        "SD card",
                        format!(
                            "{detect}, \"{}\" {:.1} GB at {} kHz, mounted at {}: {:.1} GB free \
                             of {:.1} GB",
                            card.name,
                            gigabytes(card.capacity),
                            card.khz,
                            sdcard::MOUNT.to_string_lossy(),
                            gigabytes(card.free),
                            gigabytes(card.total),
                        ),
                    );
                    board.card = Some(card);
                }
                Err(e) => failed(10, &format!("SD card ({detect})"), e),
            }
        }
    }

    // 11. The clock (#160).
    step(
        11,
        "clock RX8130CE",
        "no driver yet (#160): the date is unknown, saved games are numbered",
    );
    board
}

impl Board {
    /// The card is mounted.
    pub fn card(&self) -> bool {
        self.card.is_some()
    }

    /// Cuts the power through the power management chip; false without it.
    pub fn power_off(&self) -> bool {
        match &self.pmic {
            Some(pmic) => match pmic.shutdown() {
                Ok(()) => true,
                Err(e) => {
                    warn!("power off: {e}");
                    false
                }
            },
            None => false,
        }
    }

    /// The backlight in percent, as the factory firmware's `set_lcd_brightness()`: the PWM at
    /// 50 kHz, channel 0's duty (off at 0 %), its pin push-pull.
    #[allow(dead_code, reason = "for the LCD's driver, after its set-up (#46)")]
    pub fn set_backlight(&self, percent: u8) -> Result<(), ChipError> {
        let expander = self.expander.as_ref().ok_or(NO_EXPANDER)?;
        let percent = percent.min(100);
        expander.set_pwm_frequency(BACKLIGHT_HZ)?;
        expander.set_pwm_duty(BACKLIGHT_PWM, percent, false, percent > 0)?;
        expander.set_drive_mode(pin::BACKLIGHT, ioe1::DRIVE_PUSH_PULL)
    }

    /// The loudspeaker's amplifier (the factory firmware turns it on 500 ms after the codec's DAC
    /// is set up, against a noise).
    #[allow(dead_code, reason = "for the sound's driver (#49)")]
    pub fn set_amplifier(&self, on: bool) -> Result<(), ChipError> {
        let expander = self.expander.as_ref().ok_or(NO_EXPANDER)?;
        set_output(expander, pin::AMPLIFIER, on)
    }

    /// The I2C bus's handle, for the C drivers to come (touch #46, codec #49, clock #160).
    #[allow(
        dead_code,
        reason = "for the touch panel (#46), the codec (#49), the clock (#160)"
    )]
    pub fn i2c(&self) -> Option<&'static Bus> {
        Bus::get().ok()
    }
}

/// The error when the expander did not start.
const NO_EXPANDER: ChipError = ChipError {
    chip: "M5IOE1",
    code: -8,
};

fn addresses(found: &[u8]) -> String {
    if found.is_empty() {
        return "nothing".into();
    }
    found
        .iter()
        .map(|a| format!("0x{a:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// A version byte: a letter when it is one.
fn letter(version: u8) -> String {
    if version.is_ascii_alphabetic() {
        format!("'{}'", version as char)
    } else {
        format!("0x{version:02X}")
    }
}

fn gigabytes(bytes: u64) -> f64 {
    bytes as f64 / 1e9
}
