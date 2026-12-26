//! The simulator's side of the updates (#58): a pretend firmware install, which logs and
//! remembers the version installed for the next run; the card's free space.

use std::io;
use std::path::{Path, PathBuf};

use femtochess_platform::Update;
use femtochess_sdpack::Manifest;

/// A pretend firmware: its version is the simulator's, until an install changes it. The version
/// installed is kept in `memory` (none: forgotten at the end of the run), with the simulator's
/// own beside it: a simulator of another version forgets it.
#[derive(Debug)]
pub(crate) struct SimUpdate {
    card: PathBuf,
    memory: Option<PathBuf>,
}

/// The simulator's own version.
const OWN: &str = env!("CARGO_PKG_VERSION");

impl SimUpdate {
    /// The firmware of the card at `card`, its version kept in `memory`.
    pub(crate) fn new(card: PathBuf, memory: Option<PathBuf>) -> SimUpdate {
        SimUpdate { card, memory }
    }

    /// Where the interactive runs keep the version installed: beside the store's folder,
    /// `~/.local/share/femtochess/firmware-version`.
    pub(crate) fn default_memory() -> PathBuf {
        crate::storage::default_root().with_file_name("firmware-version")
    }

    /// The version installed over the simulator's own, if any.
    fn installed(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.memory.as_ref()?).ok()?;
        let (own, installed) = text.trim().split_once(' ')?;
        (own == OWN).then(|| installed.to_string())
    }
}

/// Keeps in `memory` that the pretend firmware is `version`, over the simulator's own.
fn remember(memory: &Path, version: &str) -> io::Result<()> {
    if let Some(folder) = memory.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(memory, format!("{OWN} {version}\n"))
}

impl Update for SimUpdate {
    fn version(&self) -> String {
        self.installed().unwrap_or_else(|| OWN.to_string())
    }

    /// Logs the image and the version its manifest gives, and remembers that version.
    fn install(&mut self, image: &str) -> io::Result<()> {
        let size = std::fs::metadata(self.card.join(image))?.len();
        let manifest = std::fs::read(self.card.join(femtochess_update::MANIFEST))?;
        let manifest = Manifest::parse(&manifest)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
        let firmware = manifest
            .firmware
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no firmware"))?;
        eprintln!(
            "update: a board would now install {image} ({size} bytes), firmware {} for the {}",
            firmware.version, firmware.board
        );
        if let Some(memory) = &self.memory {
            remember(memory, &firmware.version.to_string())?;
            eprintln!(
                "update: the next run is firmware {} (until {} is removed)",
                firmware.version,
                memory.display()
            );
        }
        Ok(())
    }

    fn confirm(&mut self) -> io::Result<()> {
        eprintln!("update: firmware {} confirmed", self.version());
        Ok(())
    }
}

/// The free space of the file system that holds `folder`.
pub(crate) fn free_space(folder: &Path) -> io::Result<u64> {
    fs2::available_space(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_is_remembered_for_the_next_run_of_this_version() {
        let dir =
            std::env::temp_dir().join(format!("femtochess-sim-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let card = dir.join("card");
        std::fs::create_dir_all(card.join("update")).expect("a card");
        let manifest = r#"{"schema": 2, "release": "9.0.0", "firmware": {"board": "corep4x",
            "version": "9.0.0", "url": "https://example.org/f.bin", "size": 3, "sha256":
            "0000000000000000000000000000000000000000000000000000000000000000"}, "items": []}"#;
        std::fs::write(card.join(femtochess_update::MANIFEST), manifest).expect("written");
        std::fs::write(card.join(femtochess_update::FIRMWARE), b"abc").expect("written");
        let memory = dir.join("firmware-version");
        let mut update = SimUpdate::new(card.clone(), Some(memory.clone()));
        assert_eq!(update.version(), OWN);
        update
            .install(femtochess_update::FIRMWARE)
            .expect("installed");
        assert_eq!(
            SimUpdate::new(card.clone(), Some(memory.clone())).version(),
            "9.0.0"
        );
        // Another simulator's memory: forgotten.
        std::fs::write(&memory, "0.0.1 9.0.0\n").expect("written");
        assert_eq!(SimUpdate::new(card, Some(memory)).version(), OWN);
        assert!(free_space(&dir).is_ok_and(|free| free > 0));
        let _ = std::fs::remove_dir_all(dir);
    }
}
