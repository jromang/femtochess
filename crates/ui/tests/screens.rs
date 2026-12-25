//! Every screen drawn as the board draws it, compared pixel for pixel with a picture of
//! `tests/screens/`, in English and in German, whose words are the longest.
//!
//! A difference leaves the new picture, and one of what changed, in `target/screens/`. A change
//! meant to be seen: look at them, then draw the pictures again with
//! `FEMTOCHESS_BLESS=1 cargo test -p femtochess-ui --test screens`.

use std::error::Error;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::Language;
use femtochess_ui_model::samples;
use slint::ComponentHandle as _;

/// A picture: its pixels in reading order.
type Pixels = Vec<[u8; 3]>;

fn folder(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn save(path: &Path, pixels: &Pixels) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::High);
    encoder
        .write_header()?
        .write_image_data(pixels.as_flattened())?;
    Ok(())
}

fn load(path: &Path) -> Result<Pixels, Box<dyn Error>> {
    let mut reader = png::Decoder::new(BufReader::new(File::open(path)?)).read_info()?;
    let mut bytes = vec![0; reader.output_buffer_size().ok_or("too large")?];
    reader.next_frame(&mut bytes)?;
    Ok(bytes.as_chunks().0.to_vec())
}

/// What differs, in red over the new picture dimmed; how many pixels.
fn difference(old: &Pixels, new: &Pixels) -> (Pixels, usize) {
    let mut count = 0;
    let drawn = new
        .iter()
        .zip(old)
        .map(|(new, old)| {
            if new == old {
                new.map(|channel| channel / 3)
            } else {
                count += 1;
                [255, 0, 0]
            }
        })
        .collect();
    (drawn, count)
}

#[test]
fn every_screen_is_drawn_as_it_was() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let screen = Screen::new(window, |_| {});
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];

    let bless = std::env::var_os("FEMTOCHESS_BLESS").is_some();
    let failures = folder("../../target/screens");
    let mut changed = Vec::new();
    for language in [Language::En, Language::De] {
        for (name, view) in samples::views(language) {
            screen.show(view);
            platform::render(screen.window().window(), &mut frame).ok_or("not drawn")?;
            let new: Pixels = frame.iter().map(|&p| platform::rgb888(p)).collect();
            let file = format!("{}/{name}.png", language.code());
            let approved = folder("tests/screens").join(&file);
            if bless {
                save(&approved, &new)?;
                continue;
            }
            let old = load(&approved).map_err(|e| format!("{}: {e}", approved.display()))?;
            let (drawn, count) = difference(&old, &new);
            if count > 0 || old.len() != new.len() {
                save(&failures.join(&file), &new)?;
                save(&failures.join("changes").join(&file), &drawn)?;
                changed.push(format!("{file}: {count} pixels"));
            }
        }
    }
    assert!(
        changed.is_empty(),
        "drawn otherwise, see target/screens:\n  {}",
        changed.join("\n  ")
    );
    Ok(())
}
