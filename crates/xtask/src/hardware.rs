//! Files, threads and time are the host's: the shared crates reach them through the traits of
//! `femtochess-platform`. The game's logic and the e-boards' protocols are given the time, and read
//! no clock at all.

use anyhow::{Context, Result, bail};
use std::path::Path;

use crate::sources::{code, is_test_file, production_lines};

/// The traits' implementations, and the programs of the PC, which are hosts themselves.
const HOSTS: [&str; 10] = [
    "crates/bench/",
    "crates/platform/",
    "crates/storage/",
    "sim/",
    "crates/bridge/",
    "crates/release-tool/",
    "crates/tools/",
    "crates/vintage-uci/",
    "crates/rv32-sim/",
    "crates/xtask/",
];

/// What goes around the traits, a file each, and why. A file that no longer does leaves the list.
const AROUND: [(&str, &str); 6] = [
    (
        "crates/gaia/src/search.rs",
        "a search's helper takes the settings of the thread that searches, which the board gives",
    ),
    ("crates/remote/src/server.rs", "the bridge's side, on a PC"),
    (
        "crates/retro/src/machines/fidelity/eag68k/dual.rs",
        "the comparison of the two ways to run the V5, which the board's measures build",
    ),
    (
        "crates/romset/src/lib.rs",
        "the search of a folder of the PC for ROMs, for femtochess-roms",
    ),
    (
        "crates/tablebase/src/lib.rs",
        "shakmaty-syzygy opens the tables itself, as it probes them",
    ),
    (
        "crates/voice-recorder/src/recorder/storage.rs",
        "a program of its own, with a folder that its host names",
    ),
];

/// What is given all that it needs, the time too.
const PURE: [&str; 3] = [
    "crates/core/",
    "crates/eboard-proto/",
    "crates/eboard-reader/",
];

/// What a line does that a trait is there for.
fn does(line: &str) -> Option<&'static str> {
    // `std::fs`, `fs::read`, `use std::{fs, io}`: the module, not a name that holds its letters.
    let is_fs = |(at, _): (usize, &str)| {
        let before = line[..at].chars().next_back();
        let after = &line[at + 2..];
        !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
            && ["::", ",", ";", "}"]
                .iter()
                .any(|next| after.starts_with(next))
    };
    if line.match_indices("fs").any(is_fs) {
        return Some("files go through `platform::Files`");
    }
    ["thread::spawn", "thread::Builder", "thread::scope"]
        .iter()
        .any(|start| line.contains(start))
        .then_some("threads start through `platform::Threads`")
}

/// What the crates of [`PURE`] do without.
fn is_outside(line: &str) -> bool {
    let words = ["std::thread", "std::net", "Instant", "SystemTime"];
    words.iter().any(|word| line.contains(word))
}

pub(crate) fn check(root: &Path, files: &[String]) -> Result<()> {
    let mut problems = Vec::new();
    for path in files.iter().filter(|path| is_shared(path)) {
        let text = std::fs::read_to_string(root.join(path)).with_context(|| path.clone())?;
        problems.extend(problems_of(path, &text));
    }
    for (path, why) in AROUND {
        if !files.iter().any(|file| file == path) {
            problems.push(format!("{path} ({why}) is not there: take it off the list"));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        bail!(
            "the hardware is reached through crates/platform (crates/xtask/src/hardware.rs):\n  {}",
            problems.join("\n  ")
        )
    }
}

/// Whether a file is of the code that the board and the simulator share, tests left out.
fn is_shared(path: &str) -> bool {
    crate::has_extension(path, "rs")
        && path.starts_with("crates/")
        && !path.ends_with("/build.rs")
        && !is_test_file(path)
        && !HOSTS.iter().any(|host| path.starts_with(host))
}

fn problems_of(path: &str, text: &str) -> Vec<String> {
    let lines = production_lines(text);
    let lines = lines.into_iter().map(code);
    if PURE.iter().any(|pure| path.starts_with(pure)) {
        let found = lines.filter(|line| does(line).is_some() || is_outside(line));
        return found
            .map(|line| format!("{path}: no I/O and no clock here: {}", line.trim()))
            .collect();
    }
    let found: Vec<String> = lines
        .filter_map(|line| Some(format!("{path}: {}: {}", does(line)?, line.trim())))
        .collect();
    if !AROUND.iter().any(|(around, _)| *around == path) {
        return found;
    }
    if found.is_empty() {
        vec![format!(
            "{path} goes through the traits: take it off the list"
        )]
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_threads_go_through_the_platform() {
        let found = |line: &str| problems_of("crates/app/src/x.rs", line).len();
        for line in [
            "    let text = std::fs::read(path)?;",
            "use std::{fs, io};",
            "    fs::write(path, data)?;",
            "    std::thread::spawn(run);",
            "    thread::Builder::new().spawn(run)?;",
        ] {
            assert_eq!(found(line), 1, "{line}");
        }
        for line in [
            "    let text = files.read(path)?; // not std::fs::read",
            "    threads.spawn(ThreadClass::Load, run)?;",
            "    let offset = offsets[0];",
            "    Some(format!(\"fs{cc} {ea}\"))",
            "#[cfg(test)]\nuse std::fs;",
        ] {
            assert_eq!(found(line), 0, "{line}");
        }
    }

    #[test]
    fn the_games_logic_reads_no_clock() {
        let found = |path: &str| problems_of(path, "    let now = Instant::now();").len();
        assert_eq!(found("crates/core/src/x.rs"), 1);
        assert_eq!(found("crates/web/src/x.rs"), 0);
    }

    #[test]
    fn hosts_and_tests_do_as_they_like() {
        for path in [
            "sim/src/store.rs",
            "crates/storage/src/card.rs",
            "crates/app/tests/it/games.rs",
            "crates/ui/build.rs",
        ] {
            assert!(!is_shared(path), "{path}");
        }
        assert!(is_shared("crates/app/src/games.rs"));
    }
}
