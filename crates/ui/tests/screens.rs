//! Every screen drawn as the board draws it, compared pixel for pixel with a picture of
//! `tests/screens/`, in English and in German, whose words are the longest; the notices of a start
//! after a crash in every language, for they fill their two lines.
//!
//! A difference leaves the new picture, and one of what changed, in `target/screens/`. A change
//! meant to be seen: look at them, then draw the pictures again with
//! `FEMTOCHESS_BLESS=1 cargo test -p femtochess-ui --test screens`.

use std::error::Error;
use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

use femtochess_ui::platform::{self, Rgb565Pixel, SoftwarePlatform};
use femtochess_ui::{BootStage, DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::Language;
use femtochess_ui_model::samples;
use slint::ComponentHandle as _;

mod support;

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

/// The board's start, stage by stage.
const BOOT: [(&str, BootStage); 5] = [
    ("boot-hardware", BootStage::Hardware),
    ("boot-tables", BootStage::Tables),
    ("boot-engine", BootStage::Engine),
    ("boot-openings", BootStage::Openings),
    (
        "boot-roms",
        BootStage::Roms {
            checked: 3,
            total: 7,
        },
    ),
];

/// Home's notices after a crash.
const CRASH: [&str; 4] = [
    "home-crash",
    "home-crash-report",
    "home-frozen",
    "home-without-content",
];

/// The window's pictures, compared with the approved ones or, blessed, in their place.
struct Pictures {
    screen: Screen,
    frame: Vec<Rgb565Pixel>,
    bless: bool,
    changed: Vec<String>,
}

impl Pictures {
    fn battery(&mut self, language: Language) -> Result<(), Box<dyn Error>> {
        use femtochess_ui::{BatteryIcon, PowerStatus};

        for (screen, icon, name) in [
            ("home", BatteryIcon::Charging, "battery-charging"),
            ("rest", BatteryIcon::Full, "battery-full"),
            ("game", BatteryIcon::Low, "battery-low"),
        ] {
            let table = samples::Table::sample(screen, language).ok_or("missing screen")?;
            self.screen.show(table.view());
            self.screen.window().global::<PowerStatus>().set_icon(icon);
            self.check(language, name)?;
        }
        self.screen
            .window()
            .global::<PowerStatus>()
            .set_icon(BatteryIcon::Absent);
        Ok(())
    }

    fn check(&mut self, language: Language, name: &str) -> Result<(), Box<dyn Error>> {
        platform::render(self.screen.window().window(), &mut self.frame).ok_or("not drawn")?;
        let new: Pixels = self.frame.iter().map(|&p| platform::rgb888(p)).collect();
        let file = format!("{}/{name}.png", language.code());
        let approved = folder("tests/screens").join(&file);
        if self.bless {
            return save(&approved, &new);
        }
        let old = load(&approved).map_err(|e| format!("{}: {e}", approved.display()))?;
        let (drawn, count) = difference(&old, &new);
        if count > 0 || old.len() != new.len() {
            let failures = folder("../../target/screens");
            save(&failures.join(&file), &new)?;
            save(&failures.join("changes").join(&file), &drawn)?;
            self.changed.push(format!("{file}: {count} pixels"));
        }
        Ok(())
    }
}

#[test]
fn every_screen_is_drawn_as_it_was() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let mut pictures = Pictures {
        screen: Screen::new(window, |_| {}),
        frame: vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize],
        bless: std::env::var_os("FEMTOCHESS_BLESS").is_some(),
        changed: Vec::new(),
    };
    for language in [Language::En, Language::De] {
        pictures.battery(language)?;
        for (name, view) in samples::views(language).chain(support::states(language)) {
            pictures.screen.show(view);
            pictures.check(language, name)?;
        }
        let window = pictures.screen.window();
        window.set_link_status("Chessnut Air".into());
        let set_up = samples::views(language).find(|(name, _)| *name == "set-up");
        let (_, set_up) = set_up.ok_or("no set-up screen")?;
        pictures.screen.show(set_up);
        pictures.check(language, "set-up-board")?;
        let window = pictures.screen.window();
        window.set_link_status("".into());
        window.set_screen_off(true);
        pictures.check(language, "screen-off")?;
        let window = pictures.screen.window();
        window.set_screen_off(false);
        window.set_boot_version("0.2.8".into());
        for (name, stage) in BOOT {
            pictures.screen.window().show_boot(stage, language);
            pictures.check(language, name)?;
        }
    }
    let window = pictures.screen.window();
    window.set_boot_version("".into());
    for language in Language::ALL {
        if matches!(language, Language::En | Language::De) {
            continue;
        }
        for (name, view) in samples::views(language).filter(|(name, _)| CRASH.contains(name)) {
            pictures.screen.show(view);
            pictures.check(language, name)?;
        }
    }
    let changed = pictures.changed;
    assert!(
        changed.is_empty(),
        "drawn otherwise, see target/screens:\n  {}",
        changed.join("\n  ")
    );
    Ok(())
}
