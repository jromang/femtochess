//! What goes in and out of a session: its settings, its phase, its effects.

use std::time::Duration;

use shakmaty::san::SanPlus;
use shakmaty::{Chess, Color, Move, Position};

use crate::clock::{Cadence, TimeControl};
use crate::commands::{BoardCommand, Mode};
use crate::game::{Game, GameEnd};
use crate::interrupted::Interrupted;

/// How long a [`Note`] stays on screen.
pub const NOTE_DURATION: Duration = Duration::from_secs(3);

/// Session settings.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The time control of games against the engine.
    pub cadence: Cadence,
    /// How long a wrong board must last before the corrections are shown and the clock stops
    /// (pieces in the hand during a move are not an error).
    pub mismatch_delay: Duration,
    /// Accept another legal move played for the engine instead of the one it chose.
    pub accept_other_engine_move: bool,
    /// Against the engine, or the engine watching (PicoChess's modes).
    pub mode: Mode,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            cadence: Cadence::Game(TimeControl::fischer(15, 10)),
            mismatch_delay: Duration::from_secs(2),
            accept_other_engine_move: true,
            mode: Mode::Normal,
        }
    }
}

/// What the session waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No game yet: set up the starting position.
    WaitingForStart,
    /// The human's turn.
    HumanToMove,
    /// The engine searches (online: the opponent thinks).
    EngineThinking,
    /// The engine (online: the opponent) chose this move; it counts once it stands on the board.
    EngineMoveToPlay(Move),
    /// A recorded game replayed on the board reached its last move.
    Replayed,
    /// The game is over.
    Over(GameEnd),
}

/// Short-lived news, for the screen and the voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    NewGame,
    TakenBack(usize),
    OtherMoveAccepted,
    BoardFixed,
    /// The board answers again, as the game left it.
    BoardBack,
    /// A game a power cut interrupted goes on.
    GameResumed,
}

/// Work for the caller.
#[derive(Clone, Debug)]
pub enum Effect {
    /// Start a search; reply with [`on_engine_move`](super::Session::on_engine_move) and the same id.
    Search {
        id: u64,
        position: Chess,
        history: Vec<Chess>,
        limits: SearchLimits,
    },
    /// The engine takes up this game, the side `engine` being its own, that it did not play so far
    /// (a power cut interrupted it, another engine played it); reply with
    /// [`on_game_taken_up`](super::Session::on_game_taken_up) and the same id. On the player's
    /// turn too, so that it is ready sooner: no reply counts then, and it is asked again.
    TakeUp {
        id: u64,
        history: Vec<Chess>,
        engine: Color,
        limits: SearchLimits,
    },
    /// The current search is to give its move now.
    MoveNow,
    /// Cancel the current search; its reply will be ignored.
    CancelSearch,
    /// The engine watching analyses this position until told otherwise: its news carry `id`.
    Analyze {
        id: u64,
        position: Chess,
        history: Vec<Chess>,
    },
    /// The analysis stops (the game is over, or the engine no longer watches).
    StopAnalysis,
    /// Brain: the engine thinks on the player's time, on this position, until its own search
    /// (or a cancel) replaces this one; no reply counts.
    Ponder {
        id: u64,
        position: Chess,
        history: Vec<Chess>,
    },
    /// The player asks for a hint: a short search for them, its reply carrying `id`.
    Hint {
        id: u64,
        position: Chess,
        history: Vec<Chess>,
    },
    /// The board asks for a setting (an extra piece on the starting position).
    Command(BoardCommand),
    /// An online game: send the player's move to the server.
    SendMove(Move),
    /// A game ended, or was left for a new one: save it. A game resumed by a takeback and
    /// finished again comes back with the same id.
    GameFinished(FinishedGame),
    /// Something happened: for sounds and the voice.
    Announce(Announcement),
    /// What a power cut must not lose, after each change of the game: keep it where a power cut
    /// cannot leave it half written ([`crate::interrupted`]); `None`: nothing to keep any more
    /// (the game is over, or was left).
    Persist(Option<Interrupted>),
}

/// Why the game waits for its engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It does not answer (the computer it runs on is out of reach): it may yet.
    NoAnswer,
    /// It cannot go on with this game: another opponent can, or it can from an earlier position.
    OtherGame,
}

/// What changes the game kept across a power cut: its id, its moves, its phase, its mode, the
/// player's side.
pub(super) type Kept = (u64, usize, Option<Move>, Phase, Mode, Color);

/// What happened, for sounds and the voice.
#[derive(Clone, Debug)]
pub enum Announcement {
    NewGame,
    /// A move now stands on the board (the human's, or the engine's once played for it).
    Moved(PlayedMove),
    /// The engine chose its move: the player must now play it on the board.
    EngineMove(PlayedMove),
    /// The board has been wrong long enough: the corrections are shown.
    BoardWrong,
    BoardFixed,
    /// The link to the board was lost: a local game's clock stops until it is back.
    BoardLost,
    /// The link to the board is back.
    BoardBack,
    /// A game a power cut interrupted goes on.
    GameResumed,
    TakenBack(usize),
    GameOver(GameEnd),
    /// The board asked for a setting.
    Command(BoardCommand),
    /// A puzzle was solved, or an opening's line finished.
    TrainingDone,
}

/// What the engine may spend on a move: none of these for an engine that does not search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchLimits {
    pub movetime: Option<Duration>,
    pub depth: Option<u32>,
    pub nodes: Option<u32>,
    pub clock: Option<ClockLimits>,
}

/// Both clocks as the engine starts its move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClockLimits {
    pub white: Duration,
    pub black: Duration,
    pub increment: Duration,
    /// A tournament: the engine's moves left before the second period.
    pub moves_to_go: Option<u32>,
}

/// A move and what it does.
#[derive(Clone, Debug)]
pub struct PlayedMove {
    pub m: Move,
    /// The position it was played in.
    pub before: Chess,
    pub san: SanPlus,
    pub by_engine: bool,
    pub capture: bool,
    pub check: bool,
    pub mate: bool,
}

impl PlayedMove {
    /// The legal move `m` from `before`.
    pub fn new(before: &Chess, m: Move, by_engine: bool) -> PlayedMove {
        let mut after = before.clone();
        after.play_unchecked(m);
        PlayedMove {
            m,
            before: before.clone(),
            san: SanPlus::from_move(before.clone(), m),
            by_engine,
            capture: m.is_capture(),
            check: after.is_check(),
            mate: after.is_checkmate(),
        }
    }
}

/// The help a game had, by which it does not tell the player's strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aids {
    pub hint: bool,
    pub taken_back: bool,
    pub switched: bool,
    pub moved_now: bool,
}

impl Aids {
    /// Each one's name, as the game in progress is kept.
    fn named(&mut self) -> [(&'static str, &mut bool); 4] {
        [
            ("hint", &mut self.hint),
            ("undo", &mut self.taken_back),
            ("switch", &mut self.switched),
            ("now", &mut self.moved_now),
        ]
    }

    /// "hint undo".
    pub fn to_text(mut self) -> String {
        let names = self.named().into_iter().filter(|(_, had)| **had);
        names.map(|(name, _)| name).collect::<Vec<_>>().join(" ")
    }

    pub fn parse(text: &str) -> Aids {
        let mut aids = Aids::default();
        for (name, had) in aids.named() {
            *had = text.split(' ').any(|word| word == name);
        }
        aids
    }
}

/// A game to save.
#[derive(Clone, Debug)]
pub struct FinishedGame {
    /// The session's number for the game, the same while it is resumed.
    pub id: u64,
    pub game: Game,
    /// The side the human played (at the end, if the sides changed).
    pub human: Color,
    /// The moves played when the sides changed, each time.
    pub switches: Vec<usize>,
    pub aids: Aids,
    /// Its first moves come from a recorded game, or a repertoire.
    pub recorded: bool,
    /// How it ended; `None` for a game left unfinished.
    pub end: Option<GameEnd>,
    /// Played online, against a remote opponent.
    pub online: bool,
    /// Both players made their moves on this board.
    pub two_players: bool,
}
