//! The screens take their look from the theme (`ui/theme.slint`), and their files stay small.

use std::error::Error;
use std::path::{Path, PathBuf};

/// The lines a `.slint` file may have.
const LINES: usize = 400;

/// The properties whose lengths the theme names.
const THEMED: [&str; 7] = [
    "font-size",
    "letter-spacing",
    "spacing",
    "padding",
    "radius",
    "border-width",
    "stroke-width",
];

fn slint_files(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            slint_files(&path, files)?;
        } else if path.extension().is_some_and(|e| e == "slint") {
            files.push(path);
        }
    }
    Ok(())
}

/// Whether `code` holds a colour: `#` and three hexadecimal figures or more.
fn has_color(code: &str) -> bool {
    code.split('#').skip(1).any(|after| {
        let figures = after.chars().take_while(char::is_ascii_hexdigit);
        figures.count() >= 3
    })
}

/// Whether `code` gives a length in pixels to a property that takes the theme's.
fn has_themed_length(code: &str) -> bool {
    code.split(';').any(|binding| {
        let Some((name, value)) = binding.split_once(": ") else {
            return false;
        };
        let name = name.trim();
        // "padding-left", "border-top-left-radius".
        let themed = THEMED
            .iter()
            .any(|&themed| name.starts_with(themed) || name.ends_with(themed));
        themed && value.contains(|c: char| c.is_ascii_digit()) && value.contains("px")
    })
}

#[test]
fn a_literal_look_is_seen() {
    assert!(has_color("background: #0D1012;"));
    assert!(!has_color("background: Theme.ground;"));
    assert!(has_themed_length("    border-top-left-radius: 16px;"));
    assert!(has_themed_length("font-size: root.big ? 26px : 32px;"));
    assert!(!has_themed_length("height: 48px;"));
    assert!(!has_themed_length("padding-left: Space.large;"));
}

#[test]
fn the_screens_take_their_look_from_the_theme() -> Result<(), Box<dyn Error>> {
    let mut files = Vec::new();
    slint_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("ui"),
        &mut files,
    )?;
    assert!(!files.is_empty(), "no screens");
    let mut faults = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path)?;
        let name = path.display();
        let lines = text.lines().count();
        if lines > LINES {
            faults.push(format!("{name}: {lines} lines, over {LINES}"));
        }
        if path.ends_with("theme.slint") {
            continue;
        }
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if has_color(code) || has_themed_length(code) {
                faults.push(format!("{name}:{}: {}", i + 1, code.trim()));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "to take from the theme:\n  {}",
        faults.join("\n  ")
    );
    Ok(())
}
