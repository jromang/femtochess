//! The touch panel: a Hynitron CST3530 on the internal I2C bus at 0x58, its interrupt on GPIO 1
//! (LP GPIO 1, active low: a report ready), set up as M5Stack's factory firmware sets it up, with
//! M5Stack's driver (`components/m5stack_display/esp_lcd_touch_cst3xx`, Apache-2.0) over
//! Espressif's `esp_lcd_touch`; our C interface to them is `femtochess_display/shim.c`.
//!
//! The application's loop asks for the touches at each tick ([`Touch::events`]): the panel is read
//! when its interrupt said it has a report, and at every tick while a finger is down (so that its
//! moves and its lifting are seen even if an interrupt were missed). Until its interrupt has
//! announced a finger put down, it is read at every tick, so that the touches work even if the
//! interrupt never comes (the log says which). Only the first finger counts, as in the factory
//! firmware's LVGL port.
//!
//! # Orientation
//!
//! As in the factory firmware: the driver mirrors the chip's coordinates in x and y
//! (`x_max − x` on 480), then the UI turns them by 180° as LVGL turns its pointer for a display
//! rotated by 180° (`479 − x`), the screen's frames being turned the same way
//! ([`crate::display::UPSIDE_DOWN`]). Together: the chip's own coordinates less one.

use esp_idf_svc::sys::EspError;
use femtochess_ui::slint::LogicalPosition;
use femtochess_ui::slint::platform::{PointerEventButton, WindowEvent};
use log::{info, warn};

use crate::display::UPSIDE_DOWN;
use crate::i2c::Bus;

/// The panel's size, in the window's pixels.
const SIZE: i32 = 480;
/// How long an I2C transaction with the chip may take before it is given up, in ms.
const TIMEOUT_MS: u32 = 100;

mod ffi {
    use std::ffi::c_int;

    use esp_idf_svc::sys::{esp_err_t, i2c_master_bus_handle_t};

    // `components/m5stack_display/femtochess_display/shim.c`.
    unsafe extern "C" {
        pub fn fc_touch_start(
            bus: i2c_master_bus_handle_t,
            timeout_ms: u32,
            step: *mut c_int,
        ) -> esp_err_t;
        pub fn fc_touch_interrupts() -> u32;
        pub fn fc_touch_interrupt_level() -> c_int;
        pub fn fc_touch_read(count: *mut u8, x: *mut u16, y: *mut u16) -> esp_err_t;
    }
}

/// Why the touch panel did not start, at which step (`shim.c`'s order).
#[derive(Debug)]
pub struct TouchError {
    pub step: usize,
    pub error: EspError,
}

impl std::fmt::Display for TouchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.step {
            1 => "its I2C device at 0x58 (suspect the bus)",
            2 => {
                "its driver, which writes the chip's mode and reads its information (suspect the \
                 chip at 0x58: its power, the L3B rail, its reset on the expander, step 9)"
            }
            3 => "its interrupt on GPIO 1 (the GPIO interrupt service)",
            _ => "its set-up",
        };
        write!(f, "{what}: {}", self.error)
    }
}

impl std::error::Error for TouchError {}

/// The touch panel, and the finger down.
#[derive(Debug)]
pub struct Touch {
    /// Where the finger down was last reported, in the window's coordinates.
    down: Option<LogicalPosition>,
    /// The interrupts counted when the panel was last read.
    interrupts: u32,
    /// Whether the interrupt works: false until it announces a finger put down, the panel read
    /// at every tick until then.
    interrupt_seen: bool,
    /// Whether the interrupt can be had at all (its set-up did not fail).
    interrupt: bool,
    /// Whether a touch found without its interrupt was logged.
    polled_logged: bool,
    /// The read errors, logged now and then.
    errors: u32,
}

impl Touch {
    /// Sets the touch panel up on the I2C bus (`touch_init()` of the factory firmware): its
    /// device, its driver (which logs the chip's channels, resolution, ids and firmware as
    /// "CST3XX"), its interrupt. A failure of the interrupt alone leaves the panel read at every
    /// tick.
    pub fn start(bus: &Bus) -> Result<Touch, TouchError> {
        let mut step = 0;
        // SAFETY: the bus handle is ESP-IDF's master bus, valid for the program's life; the shim
        // writes `step`; it is called once (again: ESP_ERR_INVALID_STATE).
        let code = unsafe { ffi::fc_touch_start(bus.handle(), TIMEOUT_MS, &mut step) };
        let interrupt = match EspError::convert(code) {
            Ok(()) => true,
            Err(error) if step == 3 => {
                warn!(
                    "touch: its interrupt on GPIO 1 could not be had ({error}): read at every tick"
                );
                false
            }
            Err(error) => {
                return Err(TouchError {
                    step: usize::try_from(step).unwrap_or(0),
                    error,
                });
            }
        };
        Ok(Touch {
            down: None,
            interrupts: Touch::interrupt_count(),
            interrupt_seen: false,
            interrupt,
            polled_logged: false,
            errors: 0,
        })
    }

    /// Its interrupt line's level, for the log: high when idle.
    pub fn interrupt_level(&self) -> bool {
        // SAFETY: reads a GPIO's level.
        unsafe { ffi::fc_touch_interrupt_level() != 0 }
    }

    fn interrupt_count() -> u32 {
        // SAFETY: an atomic read of the shim's counter.
        unsafe { ffi::fc_touch_interrupts() }
    }

    /// What the panel reported since the last call, as the window's pointer events: a finger
    /// put down (pressed), moved, lifted (released, then the pointer gone, as on a touch
    /// screen). Called at each tick of the application's loop.
    pub fn events(&mut self) -> Vec<WindowEvent> {
        let interrupts = Touch::interrupt_count();
        let announced = interrupts != self.interrupts;
        let poll = !self.interrupt || !self.interrupt_seen;
        if !announced && self.down.is_none() && !poll {
            return Vec::new();
        }
        self.interrupts = interrupts;
        let (mut count, mut x, mut y) = (0u8, 0u16, 0u16);
        // SAFETY: the shim writes the three values, valid for the call; the panel was set up.
        let read = EspError::convert(unsafe { ffi::fc_touch_read(&mut count, &mut x, &mut y) });
        if let Err(e) = read {
            self.errors += 1;
            if self.errors.is_power_of_two() {
                warn!(
                    "touch: reading the panel failed ({e}), {} times so far",
                    self.errors
                );
            }
            return Vec::new();
        }
        let finger = (count > 0).then(|| position(x, y));
        // A finger put down tells whether the interrupt works: announced by it, the panel is read
        // on its interrupts from then on; found by reading at every tick, it still is.
        if finger.is_some() && self.down.is_none() {
            if announced && !self.interrupt_seen {
                self.interrupt_seen = true;
                info!("touch: its interrupt works (GPIO 1)");
            } else if !announced && !self.polled_logged {
                self.polled_logged = true;
                warn!(
                    "touch: a finger found without the interrupt (GPIO 1 {}): the panel is read \
                     at every tick",
                    if self.interrupt_level() {
                        "high"
                    } else {
                        "low"
                    }
                );
            }
        }
        let events = transitions(self.down, finger);
        self.down = finger;
        events
    }
}

/// The window's position of the driver's coordinates (already mirrored in x and y), turned by
/// 180° as the screen's frames are, as LVGL does for a display rotated by 180°.
fn position(x: u16, y: u16) -> LogicalPosition {
    let turn = |v: u16| {
        let v = i32::from(v);
        let v = if UPSIDE_DOWN { SIZE - 1 - v } else { v };
        v.clamp(0, SIZE - 1) as f32
    };
    LogicalPosition::new(turn(x), turn(y))
}

/// The pointer events from the finger `before` to the finger `now`.
fn transitions(before: Option<LogicalPosition>, now: Option<LogicalPosition>) -> Vec<WindowEvent> {
    let button = PointerEventButton::Left;
    match (before, now) {
        (None, Some(position)) => vec![WindowEvent::PointerPressed { position, button }],
        (Some(was), Some(position)) if was != position => {
            vec![WindowEvent::PointerMoved { position }]
        }
        (Some(position), None) => vec![
            WindowEvent::PointerReleased { position, button },
            WindowEvent::PointerExited,
        ],
        _ => Vec::new(),
    }
}
