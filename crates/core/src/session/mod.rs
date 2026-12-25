//! A game against an engine or a remote opponent, played on the physical board.
//!
//! The session is a state machine fed with board snapshots, engine replies, commands and clock
//! ticks, each with a timestamp; it answers with [`Effect`]s for the caller (start or cancel a
//! search). It never blocks and never reads the time itself, so every path can be tested.
//!
//! Against a remote opponent (an online game, [`Session::start_remote`]), the opponent's moves,
//! the clocks and the end come from the server; the player's moves go out as
//! [`Effect::SendMove`], and no search is ever asked for.

mod engine;
mod events;
mod lifecycle;
mod persist;
mod remote;
mod replay;
mod snapshot;
#[cfg(test)]
mod tests;

use std::time::Duration;

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::{Board, Color, Move, Position};

use crate::board::Orientation;
use crate::clock::{Cadence, ChessClock};
use crate::commands::{BoardCommand, Mode};
use crate::game::Game;
use crate::interrupted::Interrupted;
use crate::movedetect::Correction;

use events::Kept;
pub use events::*;

#[derive(Clone, Debug)]
struct Mismatch {
    since: Duration,
    corrections: Vec<Correction>,
    shown: bool,
}

/// A game against an engine on the physical board.
#[derive(Clone, Debug)]
pub struct Session {
    settings: Settings,
    game: Game,
    human: Color,
    phase: Phase,
    orientation: Orientation,
    /// The player has the side opposite them: they switched sides, the pieces staying as they
    /// stand.
    turned: bool,
    /// The moves played when the sides changed, each time.
    switches: Vec<usize>,
    aids: Aids,
    clock: ChessClock,
    search_id: u64,
    game_id: u64,
    actual: Option<Board>,
    /// The last snapshot as the board sent it.
    codes: Option<[PieceCode; Field::COUNT]>,
    /// A chess computer reports chess squares, independent of the side facing the player.
    logical_board: bool,
    /// A position is being set up: the board is read, not interpreted.
    setting_up: bool,
    mismatch: Option<Mismatch>,
    /// The clock stopped while the corrections are shown.
    paused: Option<Color>,
    /// After a command changed the game, the board must match it before moves count again.
    sync: bool,
    note: Option<(Note, Duration)>,
    /// Announcements made during the current call, returned with its effects.
    announced: Vec<Announcement>,
    /// The opponent plays over the network.
    remote: bool,
    /// The setting the board shows, already passed on.
    command: Option<BoardCommand>,
    /// The analysis running, while the engine watches (0: none).
    analysis_id: u64,
    /// The hint asked for (0: none).
    hint_id: u64,
    /// Brain: the engine thinks on the player's time.
    pondering: bool,
    /// The engine failed over its move: the game and its clock wait until it is asked again.
    engine_lost: bool,
    /// The link to the board is lost: the board is not read, and the clock waits (`paused`).
    lost: bool,
    /// The snapshot being read is the first since the link came back.
    back: bool,
    /// The time control of the game in progress.
    cadence: Cadence,
    /// A game a power cut interrupted, offered until the board shows it or the player chooses.
    pending: Option<Interrupted>,
    /// What was last said to keep ([`Effect::Persist`]).
    kept: Option<Kept>,
    /// A recorded game is replayed on the board: all its moves, both sides'.
    replay: Option<Vec<Move>>,
    /// The moves the game started with, from a recorded game: nothing to save while there are
    /// no others.
    loaded: Vec<Move>,
    /// A recorded position analysed without its pieces: the board is not wrong, and is followed
    /// once it shows the position.
    off_board: bool,
}

impl Session {
    pub fn new(settings: Settings) -> Session {
        let clock = ChessClock::for_cadence(settings.cadence);
        let settings_cadence = settings.cadence;
        Session {
            settings,
            game: Game::new(),
            human: Color::White,
            phase: Phase::WaitingForStart,
            orientation: Orientation::WhiteBottom,
            turned: false,
            switches: Vec::new(),
            aids: Aids::default(),
            clock,
            search_id: 0,
            game_id: 0,
            actual: None,
            codes: None,
            logical_board: false,
            setting_up: false,
            mismatch: None,
            paused: None,
            sync: false,
            note: None,
            announced: Vec::new(),
            remote: false,
            command: None,
            analysis_id: 0,
            hint_id: 0,
            pondering: false,
            engine_lost: false,
            lost: false,
            back: false,
            cadence: settings_cadence,
            pending: None,
            kept: None,
            replay: None,
            loaded: Vec::new(),
            off_board: false,
        }
    }

    /// Whether the opponent plays over the network.
    pub fn remote(&self) -> bool {
        self.remote
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    /// The game's number: each game started (from the board, a command, a resumed or an online
    /// one) takes the next; 0 before the first.
    pub fn game_id(&self) -> u64 {
        self.game_id
    }

    /// The side the human plays.
    pub fn human(&self) -> Color {
        self.human
    }

    pub fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// Whether changing the player's side leaves the reported squares unchanged.
    pub fn logical_board(&self) -> bool {
        self.logical_board
    }

    pub fn clock(&self) -> &ChessClock {
        &self.clock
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
        if self.turned { !self.human } else { self.human }
    }

    /// The help the game had so far.
    pub fn aids(&self) -> Aids {
        self.aids
    }

    /// The moves played when the sides changed, each time.
    pub fn switches(&self) -> &[usize] {
        &self.switches
    }

    /// The board the player should have in front of them.
    pub fn expected_board(&self) -> Board {
        match self.phase {
            Phase::EngineMoveToPlay(m) => {
                let mut target = self.game.current().clone();
                target.play_unchecked(m);
                target.board().clone()
            }
            _ => self.game.current().board().clone(),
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
        PlayedMove::new(self.game.current(), m, by_engine)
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
