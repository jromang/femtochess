//! A game against an engine or a remote opponent, played on the physical board.
//!
//! The session is a state machine fed with board snapshots, engine replies, commands and clock
//! ticks, each with a timestamp; it answers with [`Effect`]s for the caller (start or cancel a
//! search). It never blocks and never reads the time itself, so every path can be tested.
//!
//! Against a remote opponent (an online game, [`Session::start_remote`]), the opponent's moves,
//! the clocks and the end come from the server; the player's moves go out as
//! [`Effect::SendMove`], and no search is ever asked for.

mod book;
mod engine;
mod events;
mod lifecycle;
mod persist;
mod play;
mod remote;
mod replay;
mod snapshot;
#[cfg(test)]
mod tests;

use std::time::Duration;

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::{Board, Color, Move, Position};

use crate::board::Orientation;
use crate::clock::ChessClock;
use crate::commands::{BoardCommand, Mode};
use crate::game::Game;
use crate::interrupted::Interrupted;

use events::Kept;
pub use events::*;
use play::Play;

/// The link to the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    Live,
    /// Unplugged, or out of reach: the board is not read, and the clock waits.
    Lost,
    /// The first snapshot since it was lost is being read.
    Back,
}

/// A game against an engine on the physical board.
#[derive(Clone, Debug)]
pub struct Session {
    settings: Settings,
    /// The game in progress, or the wait for one ([`Session::begin`] replaces it whole).
    play: Play,
    /// The games started: the number of the last one.
    game_id: u64,
    /// The requests made to the engine: the number of the last one.
    request: u64,
    /// The game waits while the board or the engine is used for something else.
    suspended: bool,
    orientation: Orientation,
    actual: Option<Board>,
    /// The last snapshot as the board sent it.
    codes: Option<[PieceCode; Field::COUNT]>,
    /// A chess computer reports chess squares, independent of the side facing the player.
    logical_board: bool,
    link: Link,
    /// The setting the board shows (an extra piece), already passed on.
    command: Option<BoardCommand>,
    note: Option<(Note, Duration)>,
    /// Announcements made during the current call, returned with its effects.
    announced: Vec<Announcement>,
    /// A game a power cut interrupted, offered until the board shows it or the player chooses.
    pending: Option<Interrupted>,
    /// What was last said to keep ([`Effect::Persist`]).
    kept: Option<Kept>,
}

impl Session {
    pub fn new(settings: Settings) -> Session {
        Session {
            play: Play::awaited(Color::White, settings.cadence),
            settings,
            game_id: 0,
            request: 0,
            suspended: false,
            orientation: Orientation::WhiteBottom,
            actual: None,
            codes: None,
            logical_board: false,
            link: Link::Live,
            command: None,
            note: None,
            announced: Vec::new(),
            pending: None,
            kept: None,
        }
    }

    /// Whether the opponent plays over the network.
    pub fn remote(&self) -> bool {
        self.play.remote()
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn phase(&self) -> Phase {
        self.play.phase
    }

    pub fn game(&self) -> &Game {
        &self.play.game
    }

    /// The game's number: each game started (from the board, a command, a resumed or an online
    /// one) takes the next; 0 before the first.
    pub fn game_id(&self) -> u64 {
        self.game_id
    }

    /// The side the human plays.
    pub fn human(&self) -> Color {
        self.play.human
    }

    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Whether changing the player's side leaves the reported squares unchanged.
    pub fn logical_board(&self) -> bool {
        self.logical_board
    }

    pub fn clock(&self) -> &ChessClock {
        &self.play.clock
    }

    /// The pieces last seen on the board.
    pub fn actual_board(&self) -> Option<&Board> {
        self.actual.as_ref()
    }

    /// The latest note, while it is fresh.
    pub fn note(&self, now: Duration) -> Option<Note> {
        self.note
            .filter(|&(_, at)| now.saturating_sub(at) < NOTE_DURATION)
            .map(|(note, _)| note)
    }

    pub fn mode(&self) -> Mode {
        self.settings.mode
    }

    /// The side at the bottom of the board, and of the screen's: the player's, unless they
    /// switched sides.
    pub fn facing(&self) -> Color {
        if self.play.turned {
            !self.play.human
        } else {
            self.play.human
        }
    }

    /// The help the game had so far.
    pub fn aids(&self) -> Aids {
        self.play.aids
    }

    /// The moves played when the sides changed, each time.
    pub fn switches(&self) -> &[usize] {
        &self.play.switches
    }

    /// The board the player should have in front of them.
    pub fn expected_board(&self) -> Board {
        match self.play.phase {
            Phase::EngineMoveToPlay(m) => {
                let mut target = self.play.game.current().clone();
                target.play_unchecked(m);
                target.board().clone()
            }
            _ => self.play.game.current().board().clone(),
        }
    }

    fn announce(&mut self, announcement: Announcement) {
        self.announced.push(announcement);
    }

    /// Appends what to keep across a power cut, if the game changed (not while an interrupted
    /// game is offered), and the announcements made during this call.
    fn flush(&mut self, mut effects: Vec<Effect>) -> Vec<Effect> {
        let key = self.kept_key();
        if self.pending.is_none() && key != self.kept {
            self.kept = key;
            effects.push(Effect::Persist(self.interrupted()));
        }
        effects.extend(self.announced.drain(..).map(Effect::Announce));
        effects
    }

    /// A move from the current position, described before it is played.
    fn describe(&self, m: Move, by_engine: bool) -> PlayedMove {
        PlayedMove::new(self.play.game.current(), m, by_engine)
    }

    fn set_note(&mut self, note: Note, now: Duration) {
        self.note = Some((note, now));
    }
}

/// The side facing the player on a board read in `orientation`.
fn facing(orientation: Orientation) -> Color {
    match orientation {
        Orientation::WhiteBottom => Color::White,
        Orientation::BlackBottom => Color::Black,
    }
}
