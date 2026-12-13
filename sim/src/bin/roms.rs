//! Installs the vintage machines' ROMs on the card from whatever the user gives: a file, a folder
//! (a download, an emulator's ROMs) or a link; a MAME set, a collection of sets, zips within zips. Only the programs FemtoChess knows
//! are kept, each checked by its SHA-256 (`tools/installer/roms.json`), and written as MAME's set
//! in `engines/retro/` (`rebel5.zip`…), where the machines read them. Nothing else is copied.
//!
//!     cargo run -p femtochess-sim --bin femtochess-roms -- FILE|FOLDER|URL [--sd DIR]

use std::io::Read;
use std::path::{Path, PathBuf};

use femtochess_retro::rom::{self, KNOWN, KnownRom};

/// The largest download read (a collection of MAME sets is a few hundred megabytes).
const LARGEST: u64 = 2 << 30;

fn default_card() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("femtochess/sd")
}

/// The file, or the link's content.
fn fetch(source: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if source.starts_with("http://") || source.starts_with("https://") {
        eprintln!("downloading {source}…");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent("FemtoChess")
            .build()
            .into();
        let mut body = Vec::new();
        agent
            .get(source)
            .call()?
            .into_body()
            .into_reader()
            .take(LARGEST)
            .read_to_end(&mut body)?;
        Ok(body)
    } else {
        Ok(std::fs::read(source)?)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut source = None;
    let mut card = default_card();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sd" => card = args.next().ok_or("--sd DIR")?.into(),
            _ => source = Some(arg),
        }
    }
    let source = source.ok_or("usage: femtochess-roms FILE|FOLDER|URL [--sd DIR]")?;
    let found = if Path::new(&source).is_dir() {
        rom::scan_dir(Path::new(&source), &KNOWN)?
    } else {
        rom::scan(&fetch(&source)?, &KNOWN)
    };
    let retro = card.join("engines/retro");
    std::fs::create_dir_all(&retro)?;
    let complete = rom::complete_sets(&found);
    let mut sets: Vec<&KnownRom> = Vec::new();
    for known in &KNOWN {
        if !sets.iter().any(|k| k.set == known.set) {
            sets.push(known);
        }
    }
    for known in sets {
        let path = retro.join(format!("{}.zip", known.set));
        let already = std::fs::read(&path)
            .ok()
            .is_some_and(|zip| rom::load_set(&zip, known.set).is_some());
        let files = rom::set_files(known.set).count();
        let seen = found.iter().filter(|(k, _)| k.set == known.set).count();
        match complete.iter().find(|(set, _)| *set == known.set) {
            _ if already => println!("{}: already on the card", known.name),
            Some((_, zip)) => {
                std::fs::write(&path, zip)?;
                println!("{}: installed ({})", known.name, path.display());
            }
            None if seen > 0 => println!("{}: {seen} of its {files} files found", known.name),
            None => println!("{}: not found", known.name),
        }
    }
    Ok(())
}
