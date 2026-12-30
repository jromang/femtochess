//! The game in progress: all that a new one must not inherit.

use std::time::Duration;

use shakmaty::{Color, Move};

use super::book::BookTurn;
use super::{Aids, Failure, Phase};
use crate::clock::{Cadence, ChessClock, MoveCredit};
use crate::game::Game;
use crate::movedetect::Correction;

/// What kind of game it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// The player's, against the engine or with it watching.
    Local,
    /// Two people moving pieces on the same board, with neither engine nor analysis.
    Pair,
    /// Two people on the LAN. The device keeps both clocks and validates every move.
    Browser,
    /// A recorded position analysed without its pieces: the board is not wrong. Once it shows the
    /// position it is followed, and the game is a [`Kind::Local`] one.
    OffBoard,
    /// Online: the opponent, the clocks and the end are the server's.
    Remote,
    /// A recorded game replayed on the board: all its moves, both sides'.
    Replay(Vec<Move>),
}

/// What the engine was asked for, each request with its number: an answer to another one does not
/// count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Work {
    Idle,
    /// Its move.
    Search(u64),
    /// Brain: it thinks on the player's time, and answers nothing.
    Ponder,
    /// It watches.
    Analysis(u64),
    /// It takes up a game that it did not play so far: its move is asked for once it has.
    TakeUp(u64),
    /// It failed over its move: the game and its clock wait until it is asked again.
    Failed(Failure),
}

/// The board does not show what it should.
#[derive(Clone, Debug)]
pub(super) struct Mismatch {
    pub(super) since: Duration,
    pub(super) corrections: Vec<Correction>,
    pub(super) shown: bool,
}

/// The game in progress, or the wait for one.
#[derive(Clone, Debug)]
pub(super) struct Play {
    pub(super) kind: Kind,
    pub(super) game: Game,
    pub(super) phase: Phase,
    /// The announced reply, until the player answers it or the line is abandoned.
    pub(super) book: BookTurn,
    pub(super) human: Color,
    /// The player has the side opposite them: they switched sides, the pieces staying as they
    /// stand.
    pub(super) turned: bool,
    /// The moves played when the sides changed, each time.
    pub(super) switches: Vec<usize>,
    /// A switched reply can be withdrawn even after the engine has stopped its clock.
    pub(super) switch_credit: Option<MoveCredit>,
    pub(super) aids: Aids,
    pub(super) cadence: Cadence,
    pub(super) clock: ChessClock,
    /// Whose clock starts again once the board is right, or back.
    pub(super) paused: Option<Color>,
    pub(super) mismatch: Option<Mismatch>,
    /// The board must show the position before moves count: a command changed the game.
    pub(super) sync: bool,
    pub(super) work: Work,
    /// The engine has played the game from its start, or taken it up.
    pub(super) followed: bool,
    /// The hint asked for in this position.
    pub(super) hint: Option<u64>,
    /// The moves the game started with, from a recorded game: nothing to save while there are
    /// no others.
    pub(super) loaded: Vec<Move>,
}

impl Play {
    /// `game` as it starts, for `human`: nothing on the board yet, nothing asked of the engine, the
    /// clocks full and stopped.
    pub(super) fn new(kind: Kind, game: Game, human: Color, cadence: Cadence) -> Play {
        Play {
            followed: game.ply_count() == 0,
            kind,
            game,
            phase: Phase::WaitingForStart,
            book: BookTurn::None,
            human,
            turned: false,
            switches: Vec::new(),
            switch_credit: None,
            aids: Aids::default(),
            cadence,
            clock: ChessClock::for_cadence(cadence),
            paused: None,
            mismatch: None,
            sync: false,
            work: Work::Idle,
            hint: None,
            loaded: Vec::new(),
        }
    }

    /// No game: the board is awaited.
    pub(super) fn awaited(human: Color, cadence: Cadence) -> Play {
        Play::new(Kind::Local, Game::new(), human, cadence)
    }

    pub(super) fn remote(&self) -> bool {
        self.kind == Kind::Remote
    }

    pub(super) fn replaying(&self) -> bool {
        matches!(self.kind, Kind::Replay(_))
    }

    /// An online game not over: only the server changes it.
    pub(super) fn online(&self) -> bool {
        self.remote() && !matches!(self.phase, Phase::Over(_))
    }

    /// A game in progress, whoever is to move.
    pub(super) fn playing(&self) -> bool {
        matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        )
    }
}
