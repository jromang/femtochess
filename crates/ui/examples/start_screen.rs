//! Draws the boards' boot screen (`BootStage::Hardware`) as the CoreP4X does, and prints the
//! time a frame takes on this PC, the frame's checksum (the board logs its own) and the memory
//! the screen takes. With `--turned`, drawn turned by 180° as the CoreP4X sends it to its panel
//! (the frame `tools/esp-emu/` captures from the emulated panel, for `compare.py`).
//!
//! `cargo run --release -p femtochess-ui --example start_screen [FILE.ppm] [--turned]`

use std::time::Instant;

use femtochess_ui::platform::{
    self, RenderingRotation, RepaintBufferType, Rgb565Pixel, SoftwarePlatform,
};
use femtochess_ui::slint::ComponentHandle;
use femtochess_ui::{BootStage, DeviceWindow, HEIGHT, WIDTH};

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
    // After the platform: on the PC, Slint's std reads the system's fonts then (about 2 MB),
    // which the boards' Slint, without std, does not.
    SoftwarePlatform::install()?;
    let before = anonymous_kb();
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--turned") {
        platform::set_frames(
            window.window(),
            RepaintBufferType::NewBuffer,
            RenderingRotation::Rotate180,
        );
    }
    // The board's firmware has the workspace's version.
    window.set_boot_version(env!("CARGO_PKG_VERSION").into());
    window.show_boot(
        BootStage::Hardware,
        femtochess_ui_model::Language::default(),
    );
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];

    let start = Instant::now();
    platform::render(window.window(), &mut frame).ok_or("not drawn")?;
    let first = start.elapsed();
    let runs = 50;
    let start = Instant::now();
    for _ in 0..runs {
        platform::render(window.window(), &mut frame);
    }
    let each = start.elapsed() / runs;
    println!(
        "start screen: first frame {first:?}, then {each:?} a frame; checksum {:08x}",
        platform::checksum(&frame)
    );
    println!(
        "heap: +{} KB with the window, the view and the frame ({} KB)",
        anonymous_kb().saturating_sub(before),
        frame.len() * 2 / 1024
    );
    if let Some(path) = args.iter().find(|a| !a.starts_with("--")) {
        let mut ppm = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        ppm.extend(frame.iter().flat_map(|&p| platform::rgb888(p)));
        std::fs::write(path, ppm)?;
        println!("saved {path}");
    }
    Ok(())
}
