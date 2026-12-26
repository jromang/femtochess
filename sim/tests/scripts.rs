//! The scripted runs, on the program itself, as the desktop packages and the documentation start
//! it: its data in a folder of the test's own, an opponent that needs nothing on the card.

use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

/// The names of the pictures the program saves with these arguments and a folder, in their order;
/// each is whole, and none is another's.
fn pictures(arguments: &[&str]) -> Vec<String> {
    let home = tempfile::tempdir().expect("a folder");
    let folder = home.path().join("pictures");
    let ended = Command::new(env!("CARGO_BIN_EXE_femtochess-sim"))
        .args(arguments)
        .arg(&folder)
        .args(["--engine", "turochamp", "--without", "wifi,ble,audio"])
        .env("HOME", home.path())
        .env("LOCALAPPDATA", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .env("XDG_DATA_HOME", home.path())
        .output()
        .expect("the simulator starts");
    let said = String::from_utf8_lossy(&ended.stderr);
    assert!(ended.status.success(), "{}: {said}", ended.status);

    let mut files: Vec<_> = std::fs::read_dir(&folder)
        .expect("the pictures' folder")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    files.sort();
    let mut seen = HashSet::new();
    for file in &files {
        assert!(seen.insert(pixels(file)), "{}: twice", file.display());
    }
    let name = |file: &Path| {
        let name = file.file_stem().expect("a name");
        name.to_string_lossy().into_owned()
    };
    files.iter().map(|file| name(file)).collect()
}

/// A picture's pixels, of several colours.
fn pixels(file: &Path) -> Vec<u8> {
    let picture = std::fs::read(file).expect("a picture");
    let eboard = file.ends_with("00-eboard.ppm");
    let (width, height) = if eboard { (544, 652) } else { (480, 480) };
    let head = format!("P6\n{width} {height}\n255\n");
    let pixels = picture
        .strip_prefix(head.as_bytes())
        .unwrap_or_else(|| panic!("{}: its size", file.display()));
    assert_eq!(pixels.len(), width * height * 3, "{}", file.display());
    let first = &pixels[..3];
    assert!(
        pixels.chunks(3).any(|pixel| pixel != first),
        "{}: blank",
        file.display()
    );
    pixels.to_vec()
}

#[test]
fn the_screens_that_follow_what_the_device_has() {
    assert_eq!(
        pictures(&["--capabilities-demo"]),
        ["00-start", "01-new-game", "02-settings", "03-settings-end"]
    );
}

#[test]
fn a_short_game_on_the_emulated_board() {
    assert_eq!(
        pictures(&["--snapshots"]),
        [
            "00-eboard",
            "01-home",
            "02-engine-move",
            "03-your-move",
            "04-board-lost",
            "05-board-back",
            "06-fix-the-board",
            "07-game-over",
            "08-new-game",
        ]
    );
}
