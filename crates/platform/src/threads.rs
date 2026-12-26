//! The application's own threads, by what each is for.

use std::thread::JoinHandle;

/// What a thread is for. A board gives each class its stack, the memory it is in, its core and its
/// priority; the PC std's defaults, but for Gaia's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ThreadClass {
    /// An engine, as long as it plays: searches, a machine emulated. It builds Maia, its weights
    /// read from the card.
    Engine,
    /// Gaia, the opponent or the one that analyses: it builds Gaia, whose per-thread data is built
    /// on the stack, and runs its searches, which are deep (`femtochess_gaia::STACK`). The threads
    /// that Gaia starts from it (a helper for each search, gaiachess's reporter) take std's
    /// settings from it, or a board's: the board gives it settings they inherit.
    Gaia,
    /// The voice: it decodes what the voice says, clip by clip, while the loudspeaker plays it
    /// (`femtochess_audio::player`).
    Voice,
    /// The updates (`femtochess_update`): it looks for a release, downloads it to the card and
    /// checks what it downloaded (each file's SHA-256 as it comes).
    Update,
    /// FemtoChess Web's server, HTTP and WebSocket.
    Web,
    /// A thread of the start's: it reads something of the card while the start goes on, and ends.
    Load,
    /// It reads the e-board (`femtochess_eboard_reader`), as long as the device runs.
    EboardReader,
    /// Wi-Fi: it joins the networks, and serves the page that sets one up.
    Wifi,
    /// The computers of the network: it finds them, and keeps the pairings.
    Computers,
    /// A pairing with a computer: it waits for someone to accept it there, and ends.
    Pairing,
    /// Lichess: signing in and the requests.
    Lichess,
    /// A stream that Lichess keeps open: the account's events, a seek, a game's moves.
    LichessStream,
    /// A game's analysis asked of Lichess: a few requests, and it ends.
    LichessAnalysis,
}

impl ThreadClass {
    pub const ALL: [ThreadClass; 13] = [
        ThreadClass::Engine,
        ThreadClass::Gaia,
        ThreadClass::Voice,
        ThreadClass::Update,
        ThreadClass::Web,
        ThreadClass::Load,
        ThreadClass::EboardReader,
        ThreadClass::Wifi,
        ThreadClass::Computers,
        ThreadClass::Pairing,
        ThreadClass::Lichess,
        ThreadClass::LichessStream,
        ThreadClass::LichessAnalysis,
    ];

    /// The thread's name, in the logs and the debuggers.
    pub const fn name(self) -> &'static str {
        match self {
            ThreadClass::Engine => "engine",
            ThreadClass::Gaia => "gaia",
            ThreadClass::Voice => "voice",
            ThreadClass::Update => "update",
            ThreadClass::Web => "web",
            ThreadClass::Load => "load",
            ThreadClass::EboardReader => "board-reader",
            ThreadClass::Wifi => "wifi",
            ThreadClass::Computers => "computers",
            ThreadClass::Pairing => "pairing",
            ThreadClass::Lichess => "lichess",
            ThreadClass::LichessStream => "lichess-stream",
            ThreadClass::LichessAnalysis => "lichess-analysis",
        }
    }

    /// Whether it writes the board's flash: the secrets that it keeps are in the NVS. The flash and
    /// the PSRAM share a cache, off during a write: a thread that may write never has its stack in
    /// PSRAM. The card is no flash.
    pub const fn may_write_flash(self) -> bool {
        matches!(
            self,
            ThreadClass::Wifi | ThreadClass::Computers | ThreadClass::Lichess
        )
    }
}

/// Starts the application's threads.
pub trait Threads: Send + Sync {
    /// Starts `run` on a new thread of this class, which ends when `run` returns.
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_class_has_a_name_of_its_own() {
        for class in ThreadClass::ALL {
            let same = ThreadClass::ALL
                .iter()
                .filter(|other| other.name() == class.name());
            assert_eq!(same.count(), 1, "{class:?}");
        }
    }
}
