//! The board's way of drawing, for the scripted runs (`--snapshots`, `--lichess-demo`): Slint's
//! software renderer into an RGB565 buffer at scale 1, as on the CoreP4X, with no window on the
//! desktop. A snapshot is then the board's pixels exactly: its fonts, anti-aliasing and 16-bit
//! colours.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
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

/// Slint's platform for the scripted runs.
pub struct Headless {
    wake: Sender<Wake>,
    woken: Receiver<Wake>,
}

impl Headless {
    /// Makes Slint draw headless from now on; before any window is created.
    pub fn install() -> Result<(), PlatformError> {
        let (wake, woken) = mpsc::channel();
        slint::platform::set_platform(Box::new(Headless { wake, woken }))
            .map_err(|e| PlatformError::Other(e.to_string()))
    }
}

impl Platform for Headless {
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

/// Gives a headless window its size: the board has no window manager to do it.
pub fn set_size(window: &slint::Window, width: u32, height: u32) {
    window.set_size(PhysicalSize::new(width, height));
}

/// The window's pixels as the board draws them: RGB565, widened back to 8 bits a channel.
/// `None` when the window is not drawn headless.
pub fn render(window: &slint::Window) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let adapter = WINDOWS.with(|w| {
        w.borrow()
            .iter()
            .find(|candidate| std::ptr::eq(candidate.window(), window))
            .cloned()
    })?;
    let size = adapter.size();
    let (width, height) = (size.width as usize, size.height as usize);
    let mut buffer = vec![Rgb565Pixel::default(); width * height];
    adapter.request_redraw();
    adapter.draw_if_needed(|renderer| {
        renderer.render(&mut buffer, width);
    });
    let widen = |value: u16, bits: u32| {
        let v = value as u32;
        ((v << (8 - bits)) | (v >> (2 * bits - 8))) as u8
    };
    let pixels = buffer
        .iter()
        .map(|p| {
            [
                widen(p.0 >> 11, 5),
                widen((p.0 >> 5) & 0x3f, 6),
                widen(p.0 & 0x1f, 5),
            ]
        })
        .collect();
    Some((size.width, size.height, pixels))
}
