//! The firmware's own updates (#58): its version, its install, its confirmation
//! (`platform::Update`).
//!
//! The install comes with the next step of #58: the image downloaded to the card
//! (`update/femtochess.bin`, its signed manifest beside it) read into the PSRAM at the next boot,
//! checked again, and written over the application's partition by a flasher in internal RAM, with
//! a rescue from `update/previous.bin` after starts that fail. Until then the install says so and
//! fails (the screens say the firmware could not be installed), and there is nothing to confirm.

use std::io;

use femtochess_platform::Update;
use log::{info, warn};

/// The firmware of this build.
#[derive(Debug, Default)]
pub struct BoardUpdate;

impl Update for BoardUpdate {
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_string()
    }

    fn install(&mut self, image: &str) -> io::Result<()> {
        warn!("update: {image} not installed: the board's install comes with the next step of #58");
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the board's install comes with the next step of #58",
        ))
    }

    fn confirm(&mut self) -> io::Result<()> {
        info!(
            "update: firmware {} runs (nothing to confirm yet)",
            self.version()
        );
        Ok(())
    }
}
