//! Sounds of the game.
//!
//! - [`cue_for`]: which sound an announcement of the session calls for, at a [`Level`].
//! - [`synth::render`]: the sounds themselves, synthesised in code (16-bit mono at any rate):
//!   no sample files to ship and no licence to check. Render each cue once at start-up.
//!
//! - [`listen`]: where a spoken phrase starts and ends.
//! - [`voice`]: the moves said aloud, from the clips of a voice on the card.
//! - [`mixer`]: what the loudspeaker plays, the cues at once and the sentences in turn.
//! - [`player`]: the application's side of it, the voice decoded on a thread of its own.

use femtochess_core::session::Announcement;

pub mod listen;
pub mod mixer;
pub mod player;
pub mod synth;
pub mod voice;

/// A short sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    /// A piece put down.
    Move,
    /// A capture.
    Capture,
    /// Check.
    Check,
    /// The engine chose its move: play it on the board.
    EngineMove,
    /// The board does not match the game.
    WrongBoard,
    /// The board matches again.
    BoardFixed,
    /// The game is over.
    GameEnd,
    NewGame,
    TakeBack,
}

impl Cue {
    pub const ALL: [Cue; 9] = [
        Cue::Move,
        Cue::Capture,
        Cue::Check,
        Cue::EngineMove,
        Cue::WrongBoard,
        Cue::BoardFixed,
        Cue::GameEnd,
        Cue::NewGame,
        Cue::TakeBack,
    ];
}

/// How much to hear. Quiet by default: the pieces make their own noise on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    Off,
    /// Only what needs attention: the engine's move, check, a wrong board, the end, a new
    /// game, a takeback.
    #[default]
    Essential,
    /// Also every move and capture.
    All,
}

/// The sound for an announcement, if any at this level.
pub fn cue_for(announcement: &Announcement, level: Level) -> Option<Cue> {
    if level == Level::Off {
        return None;
    }
    match announcement {
        Announcement::NewGame | Announcement::GameResumed => Some(Cue::NewGame),
        Announcement::EngineMove(_) => Some(Cue::EngineMove),
        // Mate is told by the end of the game.
        Announcement::Moved(m) if m.mate => None,
        Announcement::Moved(m) if m.check => Some(Cue::Check),
        Announcement::Moved(m) if level == Level::All => {
            Some(if m.capture { Cue::Capture } else { Cue::Move })
        }
        Announcement::Moved(_) => None,
        // A board lost is told as a wrong one, a board back as a fixed one.
        Announcement::BoardWrong | Announcement::BoardLost => Some(Cue::WrongBoard),
        Announcement::BoardFixed | Announcement::BoardBack => Some(Cue::BoardFixed),
        Announcement::TakenBack(_) => Some(Cue::TakeBack),
        Announcement::GameOver(_) | Announcement::TrainingDone => Some(Cue::GameEnd),
        // A setting taken from the board: the same "all right" as a fixed board.
        Announcement::Command(_) => Some(Cue::BoardFixed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::game::GameEnd;
    use femtochess_core::session::PlayedMove;
    use femtochess_core::shakmaty::san::SanPlus;
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_core::shakmaty::{Chess, Color};

    fn moved(check: bool, mate: bool, capture: bool) -> Announcement {
        let pos = Chess::default();
        let m = "e2e4"
            .parse::<UciMove>()
            .expect("uci")
            .to_move(&pos)
            .expect("legal");
        Announcement::Moved(PlayedMove {
            m,
            before: pos.clone(),
            san: SanPlus::from_move(pos, m),
            by_engine: false,
            capture,
            check,
            mate,
        })
    }

    #[test]
    fn levels_choose_what_is_heard() {
        let quiet = moved(false, false, false);
        assert_eq!(cue_for(&quiet, Level::Essential), None);
        assert_eq!(cue_for(&quiet, Level::All), Some(Cue::Move));
        assert_eq!(
            cue_for(&moved(false, false, true), Level::All),
            Some(Cue::Capture)
        );
        assert_eq!(
            cue_for(&moved(true, false, true), Level::Essential),
            Some(Cue::Check)
        );
        assert_eq!(cue_for(&moved(true, true, true), Level::All), None);
        let end = Announcement::GameOver(GameEnd::Checkmate {
            winner: Color::White,
        });
        assert_eq!(cue_for(&end, Level::Essential), Some(Cue::GameEnd));
        assert_eq!(cue_for(&end, Level::Off), None);
        assert_eq!(
            cue_for(&Announcement::BoardWrong, Level::Essential),
            Some(Cue::WrongBoard)
        );
    }
}
