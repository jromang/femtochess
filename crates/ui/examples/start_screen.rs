//! Draws the boards' boot screen (`sample::start_of_game`) as the CoreP4X does, and prints the
//! time a frame takes on this PC, the first (cold: its glyphs rasterised from the fonts into
//! Slint's glyph cache) and the next ones (warm: from the cache), the frame's checksum (the board
//! logs its own) and the memory the screen takes.
//!
//! `cargo run --release -p femtochess-ui --example start_screen [FILE.ppm]`

use std::time::Instant;

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::slint::ComponentHandle;
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH, sample};

/// Anonymous resident memory (the heap and the stacks), from /proc/self/status, in KB.
fn anonymous_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find(|l| l.starts_with("RssAnon:"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|kb| kb.parse().ok())
        .unwrap_or(0)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    SoftwarePlatform::install()?;
    let before = anonymous_kb();
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let screen = Screen::new(window, |_| {});
    screen.show(sample::start_of_game());
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];

    let start = Instant::now();
    platform::render(screen.window().window(), &mut frame).ok_or("not drawn")?;
    let first = start.elapsed();
    let runs = 50;
    let start = Instant::now();
    for _ in 0..runs {
        platform::render(screen.window().window(), &mut frame);
    }
    let each = start.elapsed() / runs;
    println!(
        "start screen: first frame {first:?} (cold), then {each:?} a frame (warm); checksum {:08x}",
        platform::checksum(&frame)
    );
    println!(
        "heap: +{} KB with the window, the view, the frame ({} KB) and the glyphs drawn",
        anonymous_kb().saturating_sub(before),
        frame.len() * 2 / 1024
    );
    if let Some(path) = std::env::args().nth(1) {
        let mut ppm = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        ppm.extend(frame.iter().flat_map(|&p| platform::rgb888(p)));
        std::fs::write(&path, ppm)?;
        println!("saved {path}");
    }
    Ok(())
}
