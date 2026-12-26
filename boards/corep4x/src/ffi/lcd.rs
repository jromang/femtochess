//! The LCD: a 480 × 480 IPS panel with a Sitronix ST7102 controller, on the ESP32-P4's MIPI-DSI
//! (2 lanes), set up as M5Stack's factory firmware sets it up, with M5Stack's ST7102 driver and
//! initialisation sequence (`components/m5stack_display`, Apache-2.0; our C interface to them is
//! `femtochess_display/shim.c`).
//!
//! ESP-IDF's DPI panel driver keeps two frame buffers in PSRAM and streams one of them to the
//! panel continuously, about 62 times a second (a 24 MHz pixel clock, 562 × 692 pixels a frame
//! with the blanking). [`Lcd::show`] switches it to the other at the end of the frame being sent:
//! the screen ([`crate::display`]) draws into the buffer not shown, shows it, and draws into the
//! other only once the switch has happened ([`Lcd::wait_frames`]), so no frame is ever sent half
//! drawn.

use std::ffi::c_int;
use std::time::Duration;

use esp_idf_svc::sys::EspError;
use femtochess_ui::platform::Rgb565Pixel;

mod raw {
    use std::ffi::{c_int, c_void};

    use esp_idf_svc::sys::esp_err_t;

    /// `fc_lcd_info_t`.
    #[repr(C)]
    #[derive(Debug)]
    pub(super) struct Info {
        pub width: u32,
        pub height: u32,
        pub lanes: u32,
        pub lane_mbps: u32,
        pub pixel_clock_mhz: u32,
        pub h_total: u32,
        pub v_total: u32,
        pub ldo_channel: u32,
        pub ldo_mv: u32,
        pub frame_buffers: [*mut c_void; 2],
    }

    // `components/m5stack_display/femtochess_display/shim.c`.
    unsafe extern "C" {
        pub(super) fn fc_lcd_start(step: *mut c_int, info: *mut Info) -> esp_err_t;
        pub(super) fn fc_lcd_show(frame_buffer: *const c_void, frames: *mut u32) -> esp_err_t;
        pub(super) fn fc_lcd_frames() -> u32;
        pub(super) fn fc_lcd_wait_frames(frames: u32, timeout_ms: u32) -> bool;
    }
}

/// A step of the set-up: what it does, and what to suspect when it fails (`shim.c`'s order).
const STEPS: [(&str, &str); 9] = [
    (
        "the DSI PHY's LDO",
        "LDO channel 3 at 2500 mV: taken by another driver, or not this chip revision",
    ),
    (
        "the DSI bus",
        "2 lanes at 700 Mbps: the PHY's PLL, the lane rate",
    ),
    ("the DBI command interface", "out of memory"),
    (
        "the DPI panel",
        "its two frame buffers (900 KB of PSRAM, DMA-capable), the DMA channel or the interrupt; \
         the timings or the 24 MHz pixel clock",
    ),
    (
        "the ST7102's software reset",
        "the DSI link: the LCD's power and reset (step 9), the lanes",
    ),
    (
        "the ST7102's initialisation sequence",
        "the DSI link: the LCD's power and reset (step 9), the lanes",
    ),
    ("the display on", "the DSI link"),
    ("the frame callback", "the DPI driver's state"),
    ("the frame buffers", "the DPI driver's state"),
];

/// Why the LCD did not start.
#[derive(Debug)]
pub(crate) struct LcdError {
    /// The step that failed (1 to 9, `shim.c`'s order).
    pub step: usize,
    pub error: EspError,
}

impl std::fmt::Display for LcdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match STEPS.get(self.step.wrapping_sub(1)) {
            Some((what, suspect)) => write!(f, "{what}: {} (suspect {suspect})", self.error),
            None => write!(f, "step {}: {}", self.step, self.error),
        }
    }
}

impl std::error::Error for LcdError {}

/// One of the frame buffers, which the driver never frees.
#[derive(Debug)]
pub(crate) struct Frame(*mut Rgb565Pixel);

impl Frame {
    pub(super) fn pixels(&self) -> *mut Rgb565Pixel {
        self.0
    }
}

/// The LCD, set up, and its two frame buffers.
#[derive(Debug)]
pub(crate) struct Lcd {
    info: raw::Info,
}

impl Lcd {
    /// Sets the LCD up (`lcd_init()` of the factory firmware): the DSI PHY's LDO, the bus, the
    /// command interface, the DPI panel and its two frame buffers, the ST7102's reset,
    /// initialisation sequence and display on. The first frame buffer is shown from then on,
    /// black. The LCD's power and reset are done before (`board.rs`, step 9), its backlight
    /// after (`display.rs`). Call it once.
    pub(crate) fn start() -> Result<Lcd, LcdError> {
        let mut step: c_int = 0;
        let mut info = raw::Info {
            width: 0,
            height: 0,
            lanes: 0,
            lane_mbps: 0,
            pixel_clock_mhz: 0,
            h_total: 0,
            v_total: 0,
            ldo_channel: 0,
            ldo_mv: 0,
            frame_buffers: [std::ptr::null_mut(); 2],
        };
        // SAFETY: the shim writes `step` and `info`, both valid for the call; it is called once
        // (a second call returns ESP_ERR_INVALID_STATE).
        let code = unsafe { raw::fc_lcd_start(&raw mut step, &raw mut info) };
        let failed = |error| LcdError {
            step: usize::try_from(step).unwrap_or(0),
            error,
        };
        EspError::convert(code).map_err(failed)?;
        let size = info.width as usize * info.height as usize;
        if info.frame_buffers.iter().any(|fb| fb.is_null()) || size == 0 {
            return Err(failed(EspError::from_infallible::<
                { esp_idf_svc::sys::ESP_ERR_INVALID_STATE },
            >()));
        }
        Ok(Lcd { info })
    }

    /// The set-up, for the log.
    pub(crate) fn describe(&self) -> String {
        let i = &self.info;
        let refresh =
            f64::from(i.pixel_clock_mhz) * 1e6 / (f64::from(i.h_total) * f64::from(i.v_total));
        format!(
            "{}×{} RGB565, {} lanes at {} Mbps, pixel clock {} MHz ({:.1} frames a second), LDO \
             {} at {} mV; two frame buffers of {} KB in PSRAM at {:?} and {:?}",
            i.width,
            i.height,
            i.lanes,
            i.lane_mbps,
            i.pixel_clock_mhz,
            refresh,
            i.ldo_channel,
            i.ldo_mv,
            self.frame_bytes() / 1024,
            i.frame_buffers[0],
            i.frame_buffers[1]
        )
    }

    /// A frame buffer's size in bytes.
    pub(crate) fn frame_bytes(&self) -> usize {
        self.pixels() * size_of::<Rgb565Pixel>()
    }

    fn pixels(&self) -> usize {
        self.info.width as usize * self.info.height as usize
    }

    /// Frame buffer `n` (0 or 1), to draw into while the other is shown: its rows one after the
    /// other, as the panel takes them.
    pub(crate) fn frame_buffer(&mut self, n: usize) -> &mut [Rgb565Pixel] {
        let pixels = self.pixels();
        let fb = self.info.frame_buffers[n % 2];
        // SAFETY: the DPI driver allocated each frame buffer with `width × height × 2` bytes,
        // aligned to the cache line, for the panel's life (it is never deleted once started);
        // `Rgb565Pixel` is a `u16` (`repr(transparent)`). The `&mut self` borrow keeps this the
        // only reference to it; the DMA only reads the buffer shown, which the screen does not
        // draw into ([`Lcd::wait_frames`]).
        unsafe { std::slice::from_raw_parts_mut(fb.cast::<Rgb565Pixel>(), pixels) }
    }

    /// Frame buffer `n`, for what draws on it once the rest of the firmware has stopped.
    pub(crate) fn frame(&self, n: usize) -> Frame {
        Frame(self.info.frame_buffers[n % 2].cast())
    }

    /// Shows frame buffer `n` from the end of the frame being sent: the CPU's cache written back
    /// to it, the DMA pointed at it. The frames sent so far: the other buffer is free once two
    /// more are ([`Lcd::wait_frames`]).
    pub(crate) fn show(&mut self, n: usize) -> Result<u32, EspError> {
        let mut frames = 0;
        let fb = self.info.frame_buffers[n % 2];
        // SAFETY: `fb` is one of the driver's own frame buffers (so nothing is copied), and
        // `frames` is valid for the call.
        EspError::convert(unsafe { raw::fc_lcd_show(fb.cast_const(), &raw mut frames) })?;
        Ok(frames)
    }

    /// The frames sent to the panel so far.
    pub(crate) fn frames(&self) -> u32 {
        // SAFETY: an atomic read of the shim's counter.
        unsafe { raw::fc_lcd_frames() }
    }

    /// Waits until more than `frames` frames have been sent, `timeout` at most: whether they
    /// have. After [`Lcd::show`] returned `n`, the buffer shown before is free once more than
    /// `n + 1` have (`wait_frames(n + 1, …)`): the end of each frame (the driver's
    /// `on_frame_buf_complete`) restarts the DMA on the buffer to show, so the second end after
    /// the switch restarted it on the new buffer for certain, even if the DMA's interrupt ran on
    /// the other core and read the buffer to show just before it was switched.
    pub(crate) fn wait_frames(&self, frames: u32, timeout: Duration) -> bool {
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: waits on the shim's semaphore, from a task.
        unsafe { raw::fc_lcd_wait_frames(frames, ms) }
    }
}
