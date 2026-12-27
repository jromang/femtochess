//! Why a run fails.

use std::path::PathBuf;

use femtochess_app::StartError;
use femtochess_platform::LinkError;
use femtochess_ui::ScreenId;

use crate::microphone::MicrophoneError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("no known board plugged in: give its port with --port (and its kind with --board)")]
    NoBoard,
    #[error(transparent)]
    Link(#[from] LinkError),
    #[error("--ble requires Linux and BlueZ")]
    NoBluetooth,
    #[error("the application does not start: {0}")]
    App(#[from] StartError),
    #[error("the microphone: {0}")]
    Microphone(#[from] MicrophoneError),
    #[error("the windows: {0}")]
    Windows(#[from] slint::PlatformError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{}: {error}", path.display())]
    Picture {
        path: PathBuf,
        error: std::io::Error,
    },
    #[error("the script waits in vain for its step {step}, on the screen {screen:?}")]
    Stalled { step: usize, screen: ScreenId },
}
