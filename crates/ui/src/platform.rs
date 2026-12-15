//! The board's way of drawing: Slint's software renderer into memory, at scale 1, in the 16-bit
//! RGB565 of the CoreP4X's LCD, with no window system. The boards draw with it, and so do the
//! simulator's scripted runs (`--snapshots`, `--lichess-demo`, `--vintage-demo`): a frame drawn
//! here is the board's pixels exactly, its pre-rendered glyphs, anti-aliasing and 16-bit colours.
//!
//! A window is drawn when asked ([`render`]); a board then hands the frame to its LCD. The event
//! loop runs Slint's timers and what other threads send to it.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub use slint::platform::software_renderer::Rgb565Pixel;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use slint::{EventLoopError, PhysicalSize, PlatformError};

thread_local! {
    /// The windows drawn so far, to render them on request.
    static WINDOWS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(Vec::new()) };
}

enum Wake {
    Run(Box<dyn FnOnce() + Send>),
    Quit,
}

/// Slint's platform for drawing into memory.
pub struct SoftwarePlatform {
    wake: Sender<Wake>,
    woken: Receiver<Wake>,
    /// Slint's clock (its timers and animations); a board's Slint, without std, has none.
    started: Instant,
}

impl std::fmt::Debug for SoftwarePlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftwarePlatform").finish_non_exhaustive()
    }
}

impl SoftwarePlatform {
    /// Makes Slint draw into memory from now on; before any window is created.
    pub fn install() -> Result<(), PlatformError> {
        let (wake, woken) = mpsc::channel();
        let started = Instant::now();
        slint::platform::set_platform(Box::new(SoftwarePlatform {
            wake,
            woken,
            started,
        }))
        .map_err(|e| PlatformError::Other(e.to_string()))
    }
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOWS.with(|w| w.borrow_mut().push(window.clone()));
        Ok(window)
    }

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        loop {
            slint::platform::update_timers_and_animations();
            let wait = slint::platform::duration_until_next_timer_update()
                .unwrap_or(Duration::from_millis(100));
            match self.woken.recv_timeout(wait) {
                Ok(Wake::Run(f)) => f(),
                Ok(Wake::Quit) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(Mutex::new(self.wake.clone()))))
    }

    fn duration_since_start(&self) -> Duration {
        self.started.elapsed()
    }
}

struct Proxy(Mutex<Sender<Wake>>);

impl Proxy {
    fn send(&self, wake: Wake) -> Result<(), EventLoopError> {
        self.0
            .lock()
            .map_err(|_| EventLoopError::EventLoopTerminated)?
            .send(wake)
            .map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        self.send(Wake::Quit)
    }

    fn invoke_from_event_loop(
        &self,
        event: Box<dyn FnOnce() + Send>,
    ) -> Result<(), EventLoopError> {
        self.send(Wake::Run(event))
    }
}

/// Gives a window its size: there is no window manager to do it.
pub fn set_size(window: &slint::Window, width: u32, height: u32) {
    window.set_size(PhysicalSize::new(width, height));
}

/// Draws `window` whole into `frame`, its rows one after the other, as the board's LCD takes
/// them. Its size, or `None` when the window is not drawn by this platform or `frame` is smaller
/// than it.
pub fn render(window: &slint::Window, frame: &mut [Rgb565Pixel]) -> Option<PhysicalSize> {
    let adapter = WINDOWS.with(|w| {
        w.borrow()
            .iter()
            .find(|candidate| std::ptr::eq(candidate.window(), window))
            .cloned()
    })?;
    let size = adapter.size();
    let width = size.width as usize;
    if frame.len() < width * size.height as usize {
        return None;
    }
    adapter.request_redraw();
    adapter.draw_if_needed(|renderer| {
        renderer.render(frame, width);
    });
    Some(size)
}

/// A pixel widened back to 8 bits a channel, as an image file has it.
pub fn rgb888(pixel: Rgb565Pixel) -> [u8; 3] {
    let widen = |value: u16, bits: u32| {
        let v = u32::from(value);
        ((v << (8 - bits)) | (v >> (2 * bits - 8))) as u8
    };
    [
        widen(pixel.0 >> 11, 5),
        widen((pixel.0 >> 5) & 0x3f, 6),
        widen(pixel.0 & 0x1f, 5),
    ]
}

/// A frame's FNV-1a hash, to compare the board's frames with the PC's.
pub fn checksum(frame: &[Rgb565Pixel]) -> u32 {
    frame.iter().fold(0x811c_9dc5, |hash, pixel| {
        pixel
            .0
            .to_le_bytes()
            .iter()
            .fold(hash, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
    })
}
