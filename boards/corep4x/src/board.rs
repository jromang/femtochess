//! The board's bring-up, in the order of M5Stack's factory firmware for the CoreP4X
//! (github.com/m5stack/M5CoreP4X-UserDemo, MIT: `m5_corep4_component.cpp`'s `init()`,
//! `p4_pm1_irq_init()` and setters, `main/main.cpp`'s `app_main()`, the pins of
//! `m5_corep4_pinmap.h`), with its delays. Each step logs what it found, numbered: the bring-up
//! checklist (`docs/book/board/bring-up.md`). A step that fails logs its error and the steps that
//! need it are skipped; the boot goes on, and the application does without what is missing.
//!
//! Then the LCD and the touch panel (steps 13 and 14, `ffi/lcd.rs` and `touch.rs`, as the factory
//! firmware's `lcd_init()` and `touch_init()`); the backlight is turned on by the screen once its
//! first frame is shown (step 15, `display.rs`); then the USB host for the e-board (step 16,
//! `usb.rs`); then the sound (step 17, `audio.rs`: the codec, its I2S; the amplifier, kept off
//! here, is switched by the sound's thread); then the C6 module and Wi-Fi (step 18, `net.rs`),
//! brought up on a thread of their own from step 3 on, as the factory firmware resets the module
//! in a task of its own once the L3B rail is on.
//!
//! Left to other drivers: the IMU, the microphones' ADC (#104), the power button's
//! interrupt task.

use std::time::Duration;

use log::{info, warn};

use crate::clock::{Clock, Reading};
use crate::ffi::chips::{ChipError, Expander, Output, Pmic, Voltmeter, ioe1, pm1};
use crate::ffi::i2c::Bus;
use crate::ffi::lcd::Lcd;
use crate::sdcard::{self, Card};
use crate::touch::Touch;

/// The expander's pins (IO1–IO14 as 0–13, the factory firmware's `M5IOE1_PIN_n` being n − 1).
mod pin {
    /// The audio chips' power (ES8311, ES7210): `Pin_PYB_AU_PWR_EN`, IO1.
    pub(super) const AUDIO_POWER: u8 = 0;
    /// The USB-A host port's 5 V output: `Pin_PYB_USBA_OUT_EN`, IO2.
    pub(super) const USB_A_POWER: u8 = 1;
    /// The loudspeaker's amplifier (AW8737A): `Pin_PYB_SPK_PWR_EN`, IO3.
    pub(super) const AMPLIFIER: u8 = 2;
    /// The USB-C host port's 5 V output: `Pin_PYB_P4USBC_OUT_EN`, IO4.
    pub(super) const USB_C_POWER: u8 = 3;
    /// The Grove port's power: `Pin_PYB_GROVE_PWR_EN`, IO5.
    pub(super) const GROVE_POWER: u8 = 4;
    /// The charger's status: `Pin_PY_CHG_STAT`, IO6 (the factory firmware never reads it).
    pub(super) const CHARGE_STATUS: u8 = 5;
    /// The touch panel's reset (open drain, low: reset): `Pin_PYB_TP_RST`, IO8.
    pub(super) const TOUCH_RESET: u8 = 7;
    /// The LCD's backlight, PWM channel 0: `Pin_PYB_LCD_BL_PWM`, IO9.
    pub(super) const BACKLIGHT: u8 = 8;
    /// The LCD's power: `Pin_PYB_LCD_PWR_EN`, IO10.
    pub(super) const LCD_POWER: u8 = 9;
    /// The LCD's reset (open drain, low: reset): `Pin_PYB_LCD_RST`, IO11.
    pub(super) const LCD_RESET: u8 = 10;
    /// The peripherals' 3.3 V rail, L3B (the SD card among them): `Pin_PYB_L3B_EN`, IO12.
    pub(super) const L3B_POWER: u8 = 11;
    /// The SD card's detect switch (low: a card): `Pin_PYB_SD_DECT`, IO13.
    pub(super) const SD_DETECT: u8 = 12;
}

/// The power management chip's GPIOs (`PYG0_IMU_INT`, `PYG1_CHG_PROG`, `PYG2_IRQ`).
mod pmic_pin {
    pub(super) const IMU_INTERRUPT: u8 = 0;
    /// The charger's current: driven low 650 mA, high impedance 180 mA.
    pub(super) const CHARGE_CURRENT: u8 = 1;
    /// The chip's interrupt output, to the ESP32-P4's GPIO 0.
    pub(super) const INTERRUPT: u8 = 2;
}

/// The backlight's PWM channel and frequency (`set_lcd_brightness()`).
const BACKLIGHT_PWM: u8 = 0;
const BACKLIGHT_HZ: u16 = 50_000;

/// The steps of the bring-up, for the log (the backlight's is the screen's, the USB host's
/// `usb.rs`'s, the sound's `audio.rs`'s, the C6 module's `net.rs`'s).
const STEPS: u8 = 19;

/// The touch panel's I2C address (`ESP_LCD_TOUCH_IO_I2C_CST3XX_ADDRESS`).
const TOUCH_ADDRESS: u8 = 0x58;

/// What the bring-up found.
#[derive(Debug, Default)]
pub(crate) struct Board {
    pmic: Option<Pmic>,
    expander: Option<Expander>,
    card: Option<Card>,
    clock: Option<Clock>,
    lcd: Option<Lcd>,
    touch: Option<Touch>,
    /// Whether the USB-A port's 5 V output was switched on (step 7): the e-board's power.
    usb_a_power: bool,
    /// The addresses that answered the scan with every rail up (step 10).
    answering: Option<Vec<u8>>,
}

/// A setting of a sequence: its name, and what does it.
type Step<'a> = (&'static str, &'a dyn Fn() -> Result<(), ChipError>);

/// Logs step `n`.
pub(crate) fn step(n: u8, what: &str, found: impl std::fmt::Display) {
    info!("bring-up {n}/{STEPS} {what}: {found}");
}

/// Logs step `n`'s failure.
pub(crate) fn failed(n: u8, what: &str, error: impl std::fmt::Display) {
    warn!("bring-up {n}/{STEPS} {what}: FAILED: {error}");
}

/// Logs step `n`, skipped.
pub(crate) fn skipped(n: u8, what: &str, why: &str) {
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

/// A power rail off for 200 ms, then on (as for USB-A and USB-C in `app_main()`).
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

/// Runs the bring-up, logging each step; `rails_up` is called once the L3B rail is on (step 3),
/// for what starts in the background from there (the C6 module, step 18).
#[expect(
    clippy::too_many_lines,
    reason = "one step after the other, each checked: the factory firmware's order"
)]
pub(crate) fn bring_up(rails_up: impl FnOnce()) -> Board {
    let mut board = Board::default();

    // 1. The I2C bus (`init()`: the bus tools at 400 kHz, then a scan, each chip found
    // registered).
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
        // A USB reset can leave the SD card powered in the middle of an SPI
        // transaction. Reset its supply before any consumers of this shared
        // rail start, especially the C6 radio started by rails_up().
        if let Err(e) = cycle(expander, pin::L3B_POWER) {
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
                "resets released, L3B rail cycled, card detect pulled up",
            );
        } else {
            failed(3, "expander's first settings", report(&failures));
        }
    } else {
        skipped(3, "expander's first settings", "no expander");
    }
    rails_up();

    // 4. The power management chip (`init()`: `pm1.begin(bus, 0x6E, 100 kHz)`, its watchdog
    // off, its LED off).
    board.pmic = bus.and_then(|bus| match Pmic::begin(bus) {
        Ok(pmic) => {
            let identity = match pmic.identity() {
                Ok([id, model, hardware, software]) => format!(
                    "id 0x{id:02X}, model 0x{model:02X}, hardware 0x{hardware:02X}, firmware {}",
                    letter(software)
                ),
                Err(e) => format!("identity unknown ({e})"),
            };
            let mut failures = Vec::new();
            if let Err(e) = pmic.set_watchdog(0) {
                failures.push(("watchdog off", e));
            }
            if let Err(e) = pmic.set_power_config(pm1::LED_CTRL, 0) {
                failures.push(("LED off", e));
            }
            if failures.is_empty() {
                step(
                    4,
                    "power management M5PM1",
                    format!("{identity}; watchdog and LED off"),
                );
            } else {
                failed(
                    4,
                    "power management M5PM1",
                    format!("{identity}; {}", report(&failures)),
                );
            }
            Some(pmic)
        }
        Err(e) => {
            failed(4, "power management M5PM1", e);
            None
        }
    });

    // 5. The bus scanned again (`init()`, after the power management chip).
    if let Some(bus) = bus {
        match bus.scan() {
            Ok(found) => step(5, "I2C bus scanned again", addresses(&found)),
            Err(e) => failed(5, "I2C bus scanned again", e),
        }
    } else {
        skipped(5, "I2C bus scanned again", "no bus");
    }

    // 6. The power management chip's interrupts (`p4_pm1_irq_init()`): a single click of the
    // power button no longer restarting the board, the interrupts of its GPIOs masked but the
    // IMU's and those of the system all masked, their flags cleared, GPIO 2 its interrupt output
    // (pulled up, push-pull), GPIO 0 an input; then what woke it.
    if let Some(pmic) = &board.pmic {
        let mut failures = Vec::new();
        let settings: [Step; 3] = [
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
                6,
                "M5PM1 interrupts",
                format!("single click off, interrupts set; woken by: {woken}"),
            );
        } else {
            failed(
                6,
                "M5PM1 interrupts",
                format!("{}; woken by: {woken}", report(&failures)),
            );
        }
    } else {
        skipped(6, "M5PM1 interrupts", "no power management chip");
    }

    // 7. The rails (`app_main()`): L3B on; USB-A 5 V off, 200 ms, on; the audio chips' power on;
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
        board.usb_a_power = !failures.iter().any(|(name, _)| *name == "USB-A 5 V");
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
                7,
                "rails",
                "L3B, USB-A 5 V, audio, LCD, Grove, USB-C 5 V on; amplifier off; charging at \
                 180 mA",
            );
        } else {
            failed(7, "rails", report(&failures));
        }
    } else {
        skipped(7, "rails", "no expander");
    }

    // 8. The supply, as the power management chip measures it (not in the factory firmware's boot).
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
        step(8, "supply", format!("from {source}; {voltages}; {charge}"));
    } else {
        skipped(8, "supply", "no power management chip");
    }

    // 9. The LCD's and touch panel's power and resets (`app_main()` before their set-up): the
    // LCD's power on; its reset low 100 ms, then 120 ms for it to start; the touch panel's reset
    // low 100 ms. The backlight stays off until the first frame is shown (step 15).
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
                9,
                "LCD and touch panel",
                "powered, reset pulses done; backlight off until the first frame (step 15)",
            ),
            Err(e) => failed(9, "LCD and touch panel", e),
        }
    } else {
        skipped(9, "LCD and touch panel", "no expander");
    }

    // 10. The bus scanned once more, everything powered (not in the factory firmware's boot):
    // the codec, the ADC, the touch panel and the IMU should answer now.
    if let Some(bus) = bus {
        match bus.scan() {
            Ok(found) => {
                step(10, "I2C bus, rails up", addresses(&found));
                board.answering = Some(found);
            }
            Err(e) => failed(10, "I2C bus, rails up", e),
        }
    } else {
        skipped(10, "I2C bus, rails up", "no bus");
    }

    // 11. The SD card (`app_main()`): its detect switch read, then mounted in SPI mode. Without
    // the expander, mounted all the same.
    let detected = board
        .expander
        .as_ref()
        .map(|expander| expander.read(pin::SD_DETECT).map(|high| !high));
    match detected {
        Some(Ok(false)) => step(11, "SD card", "none in the slot (detect switch open)"),
        _ => {
            let detect = match detected {
                Some(Ok(_)) => "detected",
                Some(Err(_)) | None => "detect switch unread",
            };
            match sdcard::mount() {
                Ok(card) => {
                    let identity = &card.identity;
                    step(
                        11,
                        "SD card",
                        format!(
                            "{detect}, \"{}\" {:.1} GB at {} kHz{}, {} mounted at \
                             {}: {:.1} GB free of {:.1} GB",
                            identity.name,
                            gigabytes(identity.capacity),
                            identity.khz,
                            card.read_kbs
                                .map_or_default(|kbs| format!(", read at {kbs} KB/s")),
                            identity.filesystem,
                            sdcard::MOUNT.to_string_lossy(),
                            gigabytes(identity.space.free),
                            gigabytes(identity.space.total),
                        ),
                    );
                    board.card = Some(card);
                }
                Err(e) => failed(11, &format!("SD card ({detect})"), e),
            }
        }
    }

    // 12. The clock (`app_main()`): started on the bus tools' device, read before anything is
    // written, the system's time set from it when it holds one; then its backup supply (switch
    // and charging on) and its interrupt flags cleared, as the factory firmware does, but for the
    // lost-time flag, kept until the clock is set.
    if bus.is_some() {
        match Clock::start() {
            Ok((clock, reading)) => {
                step(12, "clock RX8130CE", describe(&reading));
                board.clock = Some(clock);
            }
            Err(e) => failed(12, "clock RX8130CE", e),
        }
    } else {
        skipped(12, "clock RX8130CE", "no bus");
    }

    // 13. The LCD (`app_main()`: `lcd_init()`, after its power and reset of step 9): the DSI
    // PHY's LDO, the bus, the panel and its two frame buffers, the ST7102's initialisation. The
    // first frame buffer is sent to the panel from then on, black; the backlight is still off.
    const LCD: &str = "LCD ST7102 (MIPI-DSI)";
    if board.expander.is_some() {
        match Lcd::start() {
            Ok(lcd) => {
                step(13, LCD, lcd.describe());
                board.lcd = Some(lcd);
            }
            Err(e) => failed(13, LCD, e),
        }
    } else {
        skipped(13, LCD, "no expander: the LCD has neither power nor reset");
    }

    // 14. The touch panel (`app_main()`: `touch_init()`, after the LCD's): its device on the
    // shared bus at 0x58, its driver, its interrupt on GPIO 1.
    const TOUCH: &str = "touch panel CST3530";
    if let Some(bus) = bus {
        match Touch::start(bus) {
            Ok(touch) => {
                step(
                    14,
                    TOUCH,
                    format!(
                        "at 0x{TOUCH_ADDRESS:02X}, its interrupt line (GPIO 1) {}",
                        if touch.interrupt_level() {
                            "high (idle)"
                        } else {
                            "LOW (a report waiting, or held low)"
                        }
                    ),
                );
                board.touch = Some(touch);
            }
            Err(e) => {
                let scanned = match board.answered(TOUCH_ADDRESS) {
                    Some(false) => {
                        format!("; 0x{TOUCH_ADDRESS:02X} did not answer step 10's scan")
                    }
                    _ => String::new(),
                };
                failed(14, TOUCH, format!("{e}{scanned}"));
            }
        }
    } else {
        skipped(14, TOUCH, "no bus");
    }
    board
}

impl Board {
    /// The card is mounted.
    pub(crate) fn card(&self) -> bool {
        self.card.is_some()
    }

    /// The LCD, for the screen, when it started (step 13).
    pub(crate) fn take_lcd(&mut self) -> Option<Lcd> {
        self.lcd.take()
    }

    /// The touch panel, for the application's loop, when it started (step 14).
    pub(crate) fn take_touch(&mut self) -> Option<Touch> {
        self.touch.take()
    }

    /// Whether the USB-A port has its 5 V (step 7).
    pub(crate) fn usb_a_power(&self) -> bool {
        self.usb_a_power
    }

    /// The power management chip's voltage readings, when it started (step 4).
    pub(crate) fn voltmeter(&self) -> Option<Voltmeter> {
        self.pmic.as_ref().map(Pmic::voltmeter)
    }

    /// Cuts the power through the power management chip; false without it.
    pub(crate) fn power_off(&self) -> bool {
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
    pub(crate) fn set_backlight(&self, percent: u8) -> Result<(), ChipError> {
        let expander = self.expander.as_ref().ok_or(NO_EXPANDER)?;
        let percent = percent.min(100);
        expander.set_pwm_frequency(BACKLIGHT_HZ)?;
        expander.set_pwm_duty(BACKLIGHT_PWM, percent, false, percent > 0)?;
        expander.set_drive_mode(pin::BACKLIGHT, ioe1::DRIVE_PUSH_PULL)
    }

    /// The loudspeaker's amplifier (AW8737A), its enable on the expander, when the expander
    /// started: for the sound's thread (`audio.rs`), which switches it on before a sound and off
    /// after a silence (the factory firmware turns it on 500 ms after the codec's DAC is set up,
    /// against a noise, and leaves it on).
    pub(crate) fn amplifier(&self) -> Option<Output> {
        self.expander
            .as_ref()
            .map(|expander| expander.output(pin::AMPLIFIER))
    }

    /// The I2C bus's handle, for the C drivers (the codec's).
    pub(crate) fn i2c(&self) -> Option<&'static Bus> {
        Bus::get().ok()
    }

    /// Whether `address` answered the scan with every rail up (step 10); `None` without it.
    pub(crate) fn answered(&self, address: u8) -> Option<bool> {
        self.answering
            .as_ref()
            .map(|found| found.contains(&address))
    }

    /// The clock, when it started: for the wall clock (`clock::BoardClock`), which sets it from
    /// the network's time (SNTP, `net.rs`) and by hand.
    pub(crate) fn clock(&self) -> Option<Clock> {
        self.clock
    }
}

/// The error when the expander did not start.
const NO_EXPANDER: ChipError = ChipError {
    chip: "M5IOE1",
    code: -8,
};

/// What the clock said, for the log.
fn describe(reading: &Reading) -> String {
    let time = match reading.time {
        Some(t) => format!(
            "{}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            t.year, t.month, t.day, t.hour, t.minute, t.second
        ),
        None => "no date in its registers".into(),
    };
    let state = if reading.applied {
        "the system's time set from it".to_string()
    } else if reading.lost() {
        "it LOST its time (VLF set): the date is unknown until it is set".to_string()
    } else if reading.stopped() {
        "it is STOPPED: the date is unknown until it is set".to_string()
    } else {
        "never set (before 2026): the date is unknown until it is set".to_string()
    };
    format!(
        "{time}; {state}; flags 0x{:02X}, control 0x{:02X}, backup control 0x{:02X} → 0x{:02X}",
        reading.flags, reading.control0, reading.control1, reading.control1_after
    )
}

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
