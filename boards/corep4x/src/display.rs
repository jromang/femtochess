//! The screen: the device's UI (`femtochess-ui`) drawn by Slint's software renderer into a frame
//! of RGB565 pixels in PSRAM, as the simulator draws its scripted runs. The LCD (ST7102 over
//! MIPI-DSI, #46) is not driven yet: [`Lcd::flush`] is where its driver goes.

use std::time::Instant;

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

/// Draws the screen of a game about to start (the pieces on their squares) and hands it to the
/// LCD; logs the time the drawing took, a checksum of the frame (`cargo run --release -p
/// femtochess-ui --example start_screen` prints the PC's) and the memory taken.
pub fn show_start_screen() -> Result<(), PlatformError> {
    let free = free_heap();
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let screen = Screen::new(window, |command| info!("touched: {command:?}"));
    screen.show(sample::start_of_game());

    // Allocations over 1 KB go to PSRAM (sdkconfig.defaults).
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
    let start = Instant::now();
    let drawn = platform::render(screen.window().window(), &mut frame);
    let took = start.elapsed();
    info!(
        "screen {drawn:?} drawn in {took:?}, checksum {:08x}",
        platform::checksum(&frame)
    );
    let used = free.saturating_sub(free_heap());
    info!(
        "the screen takes {} KB of heap, of which {} KB of frame",
        used / 1024,
        frame.len() * 2 / 1024
    );
    Lcd.flush(&frame);
    Ok(())
}

/// The heap's free bytes, internal RAM and PSRAM together.
fn free_heap() -> usize {
    // SAFETY: a read-only query of ESP-IDF's heap, callable from any task at any time.
    unsafe {
        esp_idf_svc::sys::heap_caps_get_free_size(esp_idf_svc::sys::MALLOC_CAP_DEFAULT) as usize
    }
}
