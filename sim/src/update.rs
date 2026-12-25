//! The simulator's side of the updates (#58): a pretend firmware install, which logs and
//! remembers the version installed for the next run; the card's free space; an HTTP client kept
//! to this PC, for the scripted runs.

use std::io;
use std::path::{Path, PathBuf};

use femtochess_platform::{Http, HttpRequest, HttpResponse, NewImage, Update};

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
pub(crate) fn remember(memory: &Path, version: &str) -> io::Result<()> {
    if let Some(folder) = memory.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(memory, format!("{OWN} {version}\n"))
}

impl Update for SimUpdate {
    fn version(&self) -> String {
        self.installed().unwrap_or_else(|| OWN.to_string())
    }

    /// Logs the image, and remembers its version.
    fn install(&mut self, image: &NewImage<'_>) -> io::Result<()> {
        let NewImage { path, version, .. } = image;
        let size = std::fs::metadata(self.card.join(path))?.len();
        eprintln!("update: a board would now install {path} ({size} bytes), firmware {version}");
        if let Some(memory) = &self.memory {
            remember(memory, version)?;
            eprintln!(
                "update: the next run is firmware {version} (until {} is removed)",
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

/// An HTTP client that reaches this PC alone: the scripted runs never leave it.
#[derive(Debug)]
pub(crate) struct LocalOnly<H>(pub H);

impl<H: Http> Http for LocalOnly<H> {
    fn send(&self, request: &HttpRequest<'_>) -> io::Result<HttpResponse> {
        let local = ["http://127.0.0.1:", "http://localhost:"]
            .iter()
            .any(|prefix| request.url.starts_with(prefix));
        if !local {
            eprintln!("scripted run: {} not asked (off this PC)", request.url);
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        self.0.send(request)
    }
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
        std::fs::write(card.join(femtochess_update::FIRMWARE), b"abc").expect("written");
        let memory = dir.join("firmware-version");
        let mut update = SimUpdate::new(card.clone(), Some(memory.clone()));
        assert_eq!(update.version(), OWN);
        update
            .install(&NewImage {
                path: femtochess_update::FIRMWARE,
                version: "9.0.0",
                sha256: &"0".repeat(64),
            })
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
