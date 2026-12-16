//! The screen: the device's UI (`femtochess-ui`) drawn by Slint's software renderer into a frame
//! of RGB565 pixels in PSRAM, as the simulator draws its scripted runs. The LCD (ST7102 over
//! MIPI-DSI) and the touch panel (CST3530) are not driven yet (#46): [`Lcd::flush`] is where the
//! LCD's driver goes; the touches go to the window from the application's loop (`main.rs`).

use std::time::{Duration, Instant};

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::slint::{ComponentHandle, PlatformError};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH, sample};
use log::info;

/// The LCD: a whole frame at a time, its rows one after the other.
struct Lcd;

impl Lcd {
    /// Shows `frame`. Nothing yet: the driver comes with the board (#46).
    fn flush(&mut self, _frame: &[Rgb565Pixel]) {}
}

/// The frame the window is drawn into, and the LCD that shows it.
pub struct Display {
    frame: Vec<Rgb565Pixel>,
    lcd: Lcd,
}

impl Display {
    /// Makes Slint draw into memory, opens the device's window and checks the drawing: draws the
    /// screen of a game about to start (the pieces on their squares) and logs the time it took, a
    /// checksum of the frame (`cargo run --release -p femtochess-ui --example start_screen`
    /// prints the PC's: they should match) and the memory taken.
    pub fn start() -> Result<(Display, DeviceWindow), PlatformError> {
        let free = free_heap();
        SoftwarePlatform::install()?;
        let window = DeviceWindow::new()?;
        platform::set_size(window.window(), WIDTH, HEIGHT);
        window.show()?;
        let check = Screen::new(window.clone_strong(), |_| {});
        check.show(sample::start_of_game());

        // Allocations over 1 KB go to PSRAM (sdkconfig.defaults).
        let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
        let start = Instant::now();
        let drawn = platform::render(window.window(), &mut frame);
        let took = start.elapsed();
        info!(
            "the start screen {drawn:?} drawn in {took:?}, checksum {:08x}",
            platform::checksum(&frame)
        );
        let used = free.saturating_sub(free_heap());
        info!(
            "the screen takes {} KB of heap, of which {} KB of frame",
            used / 1024,
            frame.len() * 2 / 1024
        );
        let mut display = Display { frame, lcd: Lcd };
        display.lcd.flush(&display.frame);
        Ok((display, window))
    }

    /// Draws `window` if anything on it changed, and shows it: the time it took then.
    pub fn refresh(&mut self, window: &femtochess_ui::slint::Window) -> Option<Duration> {
        let start = Instant::now();
        platform::render_if_needed(window, &mut self.frame)?;
        self.lcd.flush(&self.frame);
        Some(start.elapsed())
    }
}

/// The heap's free bytes, internal RAM and PSRAM together.
fn free_heap() -> usize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task at any time.
    unsafe {
        esp_idf_svc::sys::heap_caps_get_free_size(esp_idf_svc::sys::MALLOC_CAP_DEFAULT) as usize
    }
}
