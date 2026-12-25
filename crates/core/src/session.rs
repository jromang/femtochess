//! A game against an engine or a remote opponent, played on the physical board.
//!
//! The session is a state machine fed with board snapshots, engine replies, commands and clock
//! ticks, each with a timestamp; it answers with [`Effect`]s for the caller (start or cancel a
//! search). It never blocks and never reads the time itself, so every path can be tested.
//!
//! Against a remote opponent (an online game, [`Session::start_remote`]), the opponent's moves,
//! the clocks and the end come from the server; the player's moves go out as
//! [`Effect::SendMove`], and no search is ever asked for.

use std::time::Duration;

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::san::SanPlus;
use shakmaty::uci::UciMove;
use shakmaty::{Board, ByColor, Chess, Color, Move, Position};

use crate::board::{self, Orientation};
use crate::clock::{Cadence, ChessClock, TimeControl};
use crate::commands::{self, BoardCommand, Mode};
use crate::game::{Game, GameEnd};
use crate::interrupted::Interrupted;
use crate::movedetect::{self, Correction, Detection};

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
    /// Start a search; reply with [`Session::on_engine_move`] and the same id.
    Search {
        id: u64,
        position: Chess,
        history: Vec<Chess>,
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

/// What changes the game kept across a power cut: its id, its moves, its phase, its mode, the
/// player's side.
type Kept = (u64, usize, Option<Move>, Phase, Mode, Color);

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
}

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

    /// The time control of the next game.
    pub fn set_cadence(&mut self, cadence: Cadence) {
        self.settings.cadence = cadence;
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

    fn fields_for(&self, facing: Orientation) -> Orientation {
        if self.logical_board {
            Orientation::WhiteBottom
        } else {
            facing
        }
    }

    /// Field numbering for lights and external board clients.
    pub fn field_orientation(&self) -> Orientation {
        self.fields_for(self.orientation)
    }

    pub fn clock(&self) -> &ChessClock {
        &self.clock
    }

    /// The pieces last seen on the board.
    pub fn actual_board(&self) -> Option<&Board> {
        self.actual.as_ref()
    }

    /// The changes to make on the board, once it has been wrong long enough to say so.
    pub fn corrections(&self) -> Option<&[Correction]> {
        self.mismatch
            .as_ref()
            .filter(|m| m.shown)
            .map(|m| m.corrections.as_slice())
    }

    /// The latest note, while it is fresh.
    pub fn note(&self, now: Duration) -> Option<Note> {
        self.note
            .filter(|&(_, at)| now.saturating_sub(at) < NOTE_DURATION)
            .map(|(note, _)| note)
    }

    /// A new snapshot in physical sensor order.
    pub fn on_board(&mut self, codes: &[PieceCode; Field::COUNT], now: Duration) -> Vec<Effect> {
        self.logical_board = false;
        self.on_snapshot(codes, now)
    }

    /// A chess computer's position in fixed a8 to h1 order.
    pub fn on_logical_board(
        &mut self,
        codes: &[PieceCode; Field::COUNT],
        now: Duration,
    ) -> Vec<Effect> {
        self.logical_board = true;
        self.on_snapshot(codes, now)
    }

    fn on_snapshot(&mut self, codes: &[PieceCode; Field::COUNT], now: Duration) -> Vec<Effect> {
        let effects = if std::mem::take(&mut self.lost) {
            self.board_back(codes, now)
        } else {
            self.board_changed(codes, now)
        };
        self.flush(effects)
    }

    /// The link to the board was lost (the board unplugged, its cable or its radio gone). A
    /// local game's clock stops until the board is back; online, the server's clock runs, and
    /// it is only said. An engine that thinks finishes, and its move waits as usual. The board
    /// is back with its next snapshot.
    pub fn on_board_lost(&mut self, now: Duration) -> Vec<Effect> {
        if self.lost {
            return Vec::new();
        }
        self.lost = true;
        if !self.remote
            && let Some(color) = self.clock.running()
        {
            self.paused = Some(color);
            self.clock.stop(now);
        }
        // The board is read anew when it is back; a stopped clock keeps its side in `paused`.
        self.mismatch = None;
        self.announce(Announcement::BoardLost);
        self.flush(Vec::new())
    }

    /// Whether the link to the board is lost.
    pub fn board_lost(&self) -> bool {
        self.lost
    }

    /// The first snapshot since the link came back: the game goes on from what the board shows.
    /// The game's position: the clock starts again; a move made meanwhile: it is played; anything
    /// else: the corrections are shown at once, and the clock starts once the board is right.
    fn board_back(&mut self, codes: &[PieceCode; Field::COUNT], now: Duration) -> Vec<Effect> {
        self.announce(Announcement::BoardBack);
        // The clock goes on for the reading (a move made meanwhile completes it), and stops
        // again at once if the board is wrong.
        if let Some(color) = self.paused.take() {
            self.clock.start(color, now);
        }
        self.back = true;
        let effects = self.board_changed(codes, now);
        self.back = false;
        if self.mismatch.is_some() {
            self.wrong_at_once(now);
        } else {
            self.set_note(Note::BoardBack, now);
        }
        effects
    }

    /// A wrong board shows its corrections at once, and the clock waits until it is right.
    fn wrong_at_once(&mut self, now: Duration) {
        if let Some(m) = &mut self.mismatch {
            if !m.shown {
                m.shown = true;
                self.announce(Announcement::BoardWrong);
            }
            if !self.remote && self.paused.is_none() {
                self.paused = self.clock.running();
                self.clock.stop(now);
            }
        }
    }

    /// Offers a game a power cut interrupted ([`crate::interrupted`]), before the board is
    /// read: its first snapshot takes it up if the board shows it; otherwise the player chooses,
    /// [`Session::resume_interrupted`] or [`Session::forget_interrupted`], and no game starts
    /// meanwhile. Only before a game.
    pub fn offer_interrupted(&mut self, game: Interrupted) {
        if self.phase == Phase::WaitingForStart {
            self.orientation = game.orientation;
            self.pending = Some(game);
        }
    }

    /// The interrupted game offered, while the player has not chosen.
    pub fn interrupted_offer(&self) -> Option<&Interrupted> {
        self.pending.as_ref()
    }

    /// Takes up the interrupted game offered, whatever the board shows: its corrections show at
    /// once, and the clock waits until the board is right.
    pub fn resume_interrupted(&mut self, now: Duration) -> Vec<Effect> {
        let Some(kept) = self.pending.take() else {
            return Vec::new();
        };
        let mut effects = self.take_up(kept, now);
        // The board must show the game before anything on it counts: an earlier position is
        // not a takeback here.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.wrong_at_once(now);
        self.flush(effects)
    }

    /// Leaves the interrupted game offered: it is no longer kept, and the board is read as
    /// usual (the starting position starts a game).
    pub fn forget_interrupted(&mut self, now: Duration) -> Vec<Effect> {
        let mut effects = self.leave_interrupted();
        if effects.is_empty() {
            return effects;
        }
        if let Some(codes) = self.codes {
            effects.extend(self.board_changed(&codes, now));
        }
        self.flush(effects)
    }

    /// The interrupted game offered is left (another game starts, or the player chose so): it
    /// is no longer kept.
    fn leave_interrupted(&mut self) -> Vec<Effect> {
        if self.pending.take().is_none() {
            return Vec::new();
        }
        self.kept = None;
        vec![Effect::Persist(None)]
    }

    /// The interrupted game's state put back: its moves, sides, time control, mode and clocks;
    /// the engine's move still to be made, or the side to move's turn.
    fn take_up(&mut self, kept: Interrupted, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        self.remote = false;
        self.forget_record();
        self.game_id += 1;
        self.game = kept.game;
        self.human = kept.human;
        self.orientation = kept.orientation;
        self.turned = kept.human != facing(kept.orientation);
        self.switches.clear();
        self.aids = kept.aids;
        self.cadence = kept.cadence;
        self.settings.cadence = kept.cadence;
        self.settings.mode = kept.mode;
        self.clock = ChessClock::for_cadence(kept.cadence);
        self.clock.restore(kept.time, kept.moves);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.set_note(Note::GameResumed, now);
        self.announce(Announcement::GameResumed);
        match kept.engine_move {
            Some(m) if !self.watching() && self.game.current().is_legal(m) => {
                self.phase = Phase::EngineMoveToPlay(m);
            }
            _ => effects.extend(self.continue_play(now)),
        }
        effects
    }

    /// The game in progress as a power cut must not lose it; `None` without one (no move yet,
    /// over, online).
    pub fn interrupted(&self) -> Option<Interrupted> {
        self.kept_key()?;
        Some(Interrupted {
            game: self.game.clone(),
            human: self.human,
            orientation: self.orientation,
            cadence: self.cadence,
            mode: self.settings.mode,
            time: ByColor {
                white: self.clock.banked(Color::White),
                black: self.clock.banked(Color::Black),
            },
            moves: ByColor {
                white: self.clock.moves_made(Color::White),
                black: self.clock.moves_made(Color::Black),
            },
            engine_move: match self.phase {
                Phase::EngineMoveToPlay(m) => Some(m),
                _ => None,
            },
            aids: self.aids,
        })
    }

    fn kept_key(&self) -> Option<Kept> {
        let playing = matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        );
        let started = self.game.ply_count() > 0 || self.game.positions()[0] != Chess::default();
        (playing && started && !self.remote && !self.replaying()).then(|| {
            (
                self.game_id,
                self.game.ply_count(),
                self.game.moves().last().copied(),
                self.phase,
                self.settings.mode,
                self.human,
            )
        })
    }

    fn board_changed(&mut self, codes: &[PieceCode; Field::COUNT], now: Duration) -> Vec<Effect> {
        // A board plugged in, or back: its first snapshot.
        let first = self.codes.is_none() || self.back;
        self.codes = Some(*codes);
        let seen = board::board_from_codes(codes, self.field_orientation());
        if self.setting_up {
            self.actual = Some(seen);
            return Vec::new();
        }
        // A game a power cut interrupted: taken up if the board shows it, else the player chooses.
        if let Some(kept) = &self.pending {
            let shown = kept.shown_by(&seen);
            self.actual = Some(seen);
            if !shown {
                return Vec::new();
            }
            let Some(kept) = self.pending.take() else {
                return Vec::new();
            };
            let mut effects = self.take_up(kept, now);
            effects.extend(self.recheck(now));
            return effects;
        }
        let remote_game = self.remote && !matches!(self.phase, Phase::Over(_));
        // A setting asked on the board: passed on once, and the board is not a move meanwhile.
        // Not the switch-off or the restart a board shows when it is plugged in (PicoChess).
        let command = commands::recognize(&seen).filter(|c| {
            let at_plug_in = first && matches!(c, BoardCommand::PowerOff | BoardCommand::Restart);
            !remote_game && !at_plug_in
        });
        match command {
            Some(command) => {
                self.actual = Some(seen);
                if self.command == Some(command) {
                    return Vec::new();
                }
                self.command = Some(command);
                self.announce(Announcement::Command(command));
                return vec![Effect::Command(command)];
            }
            None => self.command = None,
        }
        // The two kings in the centre: the player declares the result of a game against the
        // engine.
        let playing = matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        );
        if playing
            && !self.remote
            && !self.replaying()
            && let Some(winner) = commands::declared_result(&seen)
        {
            self.actual = Some(seen);
            return self.declare(winner, now);
        }
        let start = if remote_game {
            None
        } else if self.logical_board {
            (seen == Board::new()).then_some(self.orientation)
        } else {
            board::start_orientation(codes)
        };
        // A game being replayed from the starting position: the pieces set up are its beginning
        // (from either side), not a new game; nor while its position is still to be set up.
        if self.replaying() && self.phase != Phase::Replayed {
            let from_start = self.game.positions()[0].board() == &Board::new();
            if let Some(orientation) = start
                && from_start
                && !(self.sync && self.game.ply_count() > 0)
            {
                self.orientation = orientation;
                self.human = facing(orientation);
            }
            let seen = board::board_from_codes(codes, self.field_orientation());
            self.actual = Some(seen.clone());
            return self.on_actual(&seen, now);
        }
        if let Some(orientation) = start {
            let fresh = self.phase != Phase::WaitingForStart
                && !matches!(self.phase, Phase::Over(_))
                && self.game.ply_count() == 0
                && self.game.positions()[0].board() == &Board::new()
                && orientation == self.orientation;
            if !fresh {
                self.orientation = orientation;
                self.actual = Some(Board::new());
                let human = match orientation {
                    Orientation::WhiteBottom => Color::White,
                    Orientation::BlackBottom => Color::Black,
                };
                return self.start_game(human, now);
            }
        }
        self.actual = Some(seen.clone());
        self.on_actual(&seen, now)
    }

    /// The engine's reply to the search `id`.
    pub fn on_engine_move(&mut self, id: u64, m: Move, now: Duration) -> Vec<Effect> {
        let effects = self.engine_moved(id, m, now);
        self.flush(effects)
    }

    fn engine_moved(&mut self, id: u64, m: Move, now: Duration) -> Vec<Effect> {
        if self.phase != Phase::EngineThinking
            || id != self.search_id
            || !self.game.current().is_legal(m)
        {
            return Vec::new();
        }
        // Its clock stopped with the board: the move still completes it (the increment).
        if self.lost
            && let Some(color) = self.paused.take()
        {
            self.clock.start(color, now);
        }
        self.clock.complete_move(now);
        self.phase = Phase::EngineMoveToPlay(m);
        let chosen = self.describe(m, true);
        self.announce(Announcement::EngineMove(chosen));
        self.recheck(now)
    }

    /// The engine found no move for the search `id` although there are legal ones: it gives up
    /// (a historical program resigns, or proposes a move the rules forbid).
    pub fn on_engine_gave_up(&mut self, id: u64, now: Duration) -> Vec<Effect> {
        if self.phase != Phase::EngineThinking
            || id != self.search_id
            || self.game.current().legal_moves().is_empty()
        {
            return Vec::new();
        }
        self.clock.stop(now);
        let end = GameEnd::Resignation {
            loser: self.game.current().turn(),
        };
        self.phase = Phase::Over(end);
        self.announce(Announcement::GameOver(end));
        let effects = vec![self.finished(Some(end))];
        self.flush(effects)
    }

    /// The engine failed over the search `id` (the computer it runs on does not answer), which
    /// is no resignation: the game waits, its clock stopped, until [`Session::ask_again`].
    /// Whether it does: not for a search the session no longer waits for.
    pub fn on_engine_failed(&mut self, id: u64, now: Duration) -> bool {
        if self.phase != Phase::EngineThinking || id != self.search_id {
            return false;
        }
        self.clock.stop(now);
        self.engine_lost = true;
        true
    }

    /// The game waits for an engine that failed.
    pub fn engine_lost(&self) -> bool {
        self.engine_lost
    }

    /// Asks the engine that failed for its move again.
    pub fn ask_again(&mut self, now: Duration) -> Vec<Effect> {
        if !self.engine_lost {
            return Vec::new();
        }
        let effects = self.continue_play(now);
        self.flush(effects)
    }

    /// Time passes: shows corrections after the delay, and ends the game on time.
    pub fn on_tick(&mut self, now: Duration) -> Vec<Effect> {
        let effects = self.ticked(now);
        self.flush(effects)
    }

    fn ticked(&mut self, now: Duration) -> Vec<Effect> {
        if let Some(m) = &mut self.mismatch
            && !self.lost
            && !m.shown
            && now.saturating_sub(m.since) >= self.settings.mismatch_delay
        {
            m.shown = true;
            // Online, the server's clocks do not stop.
            if !self.remote {
                self.paused = self.clock.running();
                self.clock.stop(now);
            }
            self.announce(Announcement::BoardWrong);
        }
        if let Some(loser) = self.clock.flagged(now).filter(|_| !self.remote) {
            let mut effects = self.cancel_search();
            self.clock.stop(now);
            effects.extend(self.stop_analysis());
            let end = GameEnd::Timeout { loser };
            self.phase = Phase::Over(end);
            self.announce(Announcement::GameOver(end));
            effects.push(self.finished(Some(end)));
            return effects;
        }
        Vec::new()
    }

    /// Starts a new game from the starting position (the board must then show it).
    pub fn new_game(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        if self.logical_board {
            self.orientation = match human {
                Color::White => Orientation::WhiteBottom,
                Color::Black => Orientation::BlackBottom,
            };
        }
        let mut effects = self.start_game(human, now);
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Replays `game`, a recorded one, on the board from its position after `plies` moves: each
    /// move, of both sides, is shown to be played on the board as the engine's are, without a
    /// clock, up to the last ([`Phase::Replayed`]). The board must show the position first; taking
    /// moves back on it goes back in the game. The pieces are read from the side closest to the
    /// position, else `human`'s. Nothing is saved. Not during an online game.
    pub fn start_replay(
        &mut self,
        game: &Game,
        plies: usize,
        human: Color,
        now: Duration,
    ) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.load(game, plies, human, now);
        self.replay = Some(game.moves().to_vec());
        self.sync = true;
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Whether a recorded game is replayed on the board.
    pub fn replaying(&self) -> bool {
        self.replay.is_some()
    }

    /// How many of the game's first moves come from a recorded game taken over or analysed.
    pub fn recorded_plies(&self) -> usize {
        self.loaded.len()
    }

    /// The board does not show yet the position the game goes on from.
    pub fn to_set_up(&self) -> bool {
        self.sync
    }

    /// The player takes over the game being replayed, from its position: they play the side
    /// facing them, the engine the other one, on new clocks, in `mode`. A new game, its first
    /// moves the recorded one's; saved once a move is played.
    pub fn take_over(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        if !self.replaying() || self.game.end().is_some() {
            return Vec::new();
        }
        let game = self.game.clone();
        let orientation = self.orientation;
        self.play_on(&game, facing(orientation), orientation, mode, now)
    }

    /// The player goes on with `game` against the engine, from its last position: a new game in
    /// `mode`, its first moves the ones already there, on new clocks; saved once a move is
    /// played. `orientation` is how the pieces stand. Not during an online game.
    pub fn play_on(
        &mut self,
        game: &Game,
        human: Color,
        orientation: Orientation,
        mode: Mode,
        now: Duration,
    ) -> Vec<Effect> {
        if game.end().is_some() || (self.remote && !matches!(self.phase, Phase::Over(_))) {
            return Vec::new();
        }
        let mut effects = self.load(game, game.ply_count(), human, now);
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        self.human = human;
        self.turned = human != facing(orientation);
        self.settings.mode = mode;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        // A piece still in the hand, or a wrong board, is put right first.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Analyses `game`, a recorded one, from its position after `plies` moves: at once, whatever
    /// the board shows, which is followed from when it shows the position. Not during an online
    /// game.
    pub fn analyse_from(
        &mut self,
        game: &Game,
        plies: usize,
        human: Color,
        now: Duration,
    ) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.load(game, plies, human, now);
        self.settings.mode = Mode::Analysis;
        self.off_board = true;
        self.sync = true;
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The game in progress left for `game`'s first `plies` moves; what goes on from there is the
    /// caller's to say.
    fn load(&mut self, game: &Game, plies: usize, human: Color, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        effects.extend(self.leave_interrupted());
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.setting_up = false;
        self.remote = false;
        self.game_id += 1;
        self.game = game.clone();
        self.game.undo(game.ply_count().saturating_sub(plies));
        self.loaded = self.game.moves().to_vec();
        self.orientation = self.closest_orientation(self.game.current().board(), human);
        self.human = facing(self.orientation);
        self.turned = false;
        self.switches.clear();
        self.aids = Aids::default();
        self.actual = self.board_seen(self.orientation);
        self.cadence = self.settings.cadence;
        self.clock.stop(now);
        self.clock = ChessClock::for_cadence(self.settings.cadence);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.note = None;
        self.hint_id = 0;
        effects
    }

    /// Whether the game is suspended.
    pub fn suspended(&self) -> bool {
        self.setting_up
    }

    /// The pieces last seen. Only physical sensor fields turn with `orientation`.
    pub fn board_seen(&self, orientation: Orientation) -> Option<Board> {
        let fields = self.fields_for(orientation);
        self.codes
            .as_ref()
            .map(|codes| board::board_from_codes(codes, fields))
    }

    /// While the game is suspended: the board is read in the orientation closest to `expected`,
    /// `human`'s side facing them when it is a tie.
    pub fn turn_to(&mut self, expected: &Board, human: Color) {
        if self.setting_up {
            self.orientation = self.closest_orientation(expected, human);
            self.actual = self.board_seen(self.orientation);
        }
    }

    /// Suspends the game (to set up a position, or while a phone app uses the board): the search
    /// stops, the clocks stop, the board is read without being interpreted.
    pub fn suspend(&mut self, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        self.clock.stop(now);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.setting_up = true;
        self.flush(effects)
    }

    /// During temporary exploration a physical trial move or takeback must never
    /// be scored when we leave setup, including after a browser disconnect.
    pub fn require_position_on_resume(&mut self) {
        if self.setting_up && matches!(self.phase, Phase::HumanToMove | Phase::EngineThinking) {
            self.sync = true;
        }
    }

    /// Ends a suspension without a new game: the game goes on where it was.
    pub fn resume(&mut self, now: Duration) -> Vec<Effect> {
        if !self.setting_up {
            return Vec::new();
        }
        self.setting_up = false;
        self.actual = self.board_seen(self.orientation);
        let mut effects = match self.phase {
            Phase::EngineThinking => self.continue_play(now),
            // A watching engine may have been used for temporary analysis.
            // Restart it on the live position, with the original clock mode.
            Phase::HumanToMove if self.watching() => self.continue_play(now),
            Phase::HumanToMove => {
                self.start_clock(self.human, now);
                Vec::new()
            }
            _ => Vec::new(),
        };
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Starts a game from `start`, set up on the board seen with `orientation`; the player plays
    /// the side facing them.
    pub fn new_game_from(
        &mut self,
        start: Chess,
        orientation: Orientation,
        now: Duration,
    ) -> Vec<Effect> {
        self.setting_up = false;
        self.orientation = orientation;
        self.actual = self.board_seen(orientation);
        let human = match orientation {
            Orientation::WhiteBottom => Color::White,
            Orientation::BlackBottom => Color::Black,
        };
        let mut effects = self.start_from(start, human, now);
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Starts an online game from `start` and the moves already played (a game resumed): the
    /// human plays `human`. The board is read in the orientation closest to the position, and
    /// must match it before moves count.
    pub fn start_remote(
        &mut self,
        start: Chess,
        moves: &[UciMove],
        human: Color,
        control: TimeControl,
        now: Duration,
    ) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.leave_interrupted());
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.setting_up = false;
        self.remote = true;
        self.game_id += 1;
        self.game = Game::from_position(start);
        for uci in moves {
            match uci.to_move(self.game.current()) {
                Ok(m) => {
                    self.game.play(m);
                }
                Err(_) => break,
            }
        }
        self.human = human;
        self.turned = false;
        self.switches.clear();
        self.aids = Aids::default();
        self.clock = ChessClock::new(control);
        self.mismatch = None;
        self.paused = None;
        self.orientation = self.closest_orientation(self.game.current().board(), human);
        self.actual = self.board_seen(self.orientation);
        self.sync = true;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The orientation in which the board seen is closest to `expected`; the human's side facing
    /// them when it is a tie, or nothing was seen.
    fn closest_orientation(&self, expected: &Board, human: Color) -> Orientation {
        let facing = match human {
            Color::White => Orientation::WhiteBottom,
            Color::Black => Orientation::BlackBottom,
        };
        let turned = match facing {
            Orientation::WhiteBottom => Orientation::BlackBottom,
            Orientation::BlackBottom => Orientation::WhiteBottom,
        };
        let errors = |o| {
            self.board_seen(o).map_or(usize::MAX, |seen| {
                movedetect::corrections(expected, &seen).len()
            })
        };
        if errors(turned) < errors(facing) {
            turned
        } else {
            facing
        }
    }

    /// An online game: the server's moves since the start. The opponent's new move is to be
    /// played on the board; the player's move not yet acknowledged is waited for; any other
    /// history (a takeback, a refused move) replaces the game's, and the board must follow.
    pub fn on_remote_moves(&mut self, moves: &[UciMove], now: Duration) -> Vec<Effect> {
        if !self.remote || matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut position = self.game.positions()[0].clone();
        let mut server = Vec::with_capacity(moves.len());
        for uci in moves {
            let Ok(m) = uci.to_move(&position) else {
                return Vec::new();
            };
            position.play_unchecked(m);
            server.push(m);
        }
        let local = self.game.moves();
        // The player's last move, sent but not yet in the server's history.
        let in_flight = local.len() == server.len() + 1
            && local.starts_with(&server)
            && self.game.positions()[server.len()].turn() == self.human;
        let effects = if server == local || in_flight {
            Vec::new()
        } else if server.len() == local.len() + 1 && server.starts_with(local) {
            let m = server[local.len()];
            match self.phase {
                Phase::EngineThinking => self.opponent_moved(m, now),
                _ => Vec::new(),
            }
        } else {
            let start = self.game.positions()[0].clone();
            self.game = Game::from_position(start);
            for m in server {
                self.game.play(m);
            }
            self.mismatch = None;
            self.sync = true;
            let mut effects = self.continue_play(now);
            effects.extend(self.recheck(now));
            effects
        };
        self.flush(effects)
    }

    fn opponent_moved(&mut self, m: Move, now: Duration) -> Vec<Effect> {
        // The player's time runs from the opponent's move, as on the server.
        self.clock.start(self.human, now);
        self.phase = Phase::EngineMoveToPlay(m);
        let chosen = self.describe(m, true);
        self.announce(Announcement::EngineMove(chosen));
        self.recheck(now)
    }

    /// The mode: against the engine, or the engine watching. Applies at once: a game in progress
    /// goes on in the new mode (the engine's search or analysis stops, the side to move is the
    /// engine's or the player's). Not during an online game; once it is over, for the next.
    pub fn set_mode(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        let online = self.remote && !matches!(self.phase, Phase::Over(_));
        if online || mode == self.settings.mode {
            return Vec::new();
        }
        let was_watching = self.watching();
        self.settings.mode = mode;
        // For the game after the one replayed.
        if self.replaying() {
            return Vec::new();
        }
        let playing = matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        );
        // Gaia's analysis helped, before the change or after it.
        if playing && self.game.ply_count() > 0 && (was_watching || self.watching()) {
            self.aids.hint = true;
        }
        let mut effects = self.cancel_search();
        if was_watching && !self.watching() {
            effects.extend(self.stop_analysis());
        }
        if playing {
            effects.extend(self.continue_play(now));
        }
        self.flush(effects)
    }

    pub fn mode(&self) -> Mode {
        self.settings.mode
    }

    /// The player leaves the game, for `mode` (an analysis started for once, given up): it ends
    /// without a result, reported unfinished if moves were played; the board is then read as at
    /// start, the starting position making a game ready. Not during an online game.
    pub fn leave(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.clock.stop(now);
        self.setting_up = false;
        self.settings.mode = mode;
        self.remote = false;
        self.phase = Phase::WaitingForStart;
        self.game = Game::new();
        self.switches.clear();
        self.aids = Aids::default();
        if self.turned {
            self.take_other_side();
        }
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.hint_id = 0;
        // A lost board is read when it is back.
        if !self.lost
            && let Some(codes) = self.codes
        {
            effects.extend(self.board_changed(&codes, now));
        }
        self.flush(effects)
    }

    /// The engine watches: the player plays both sides and every position is analysed. Not
    /// online (fair play).
    pub fn watching(&self) -> bool {
        self.settings.mode.watching() && !self.remote && !self.replaying()
    }

    /// The analysis running, whose news count: 0 for none.
    pub fn analysis_id(&self) -> u64 {
        self.analysis_id
    }

    /// The player asks for a hint on their turn, against the engine. Never online.
    pub fn hint(&mut self) -> Vec<Effect> {
        if self.remote || self.phase != Phase::HumanToMove || self.watching() {
            return Vec::new();
        }
        self.search_id += 1;
        self.hint_id = self.search_id;
        self.aids.hint = true;
        vec![Effect::Hint {
            id: self.hint_id,
            position: self.game.current().clone(),
            history: self.game.positions().to_vec(),
        }]
    }

    /// The hint asked for last, whose reply counts while the position is the same: 0 for none.
    pub fn hint_id(&self) -> u64 {
        self.hint_id
    }

    /// The clocks run: not while the engine analyses, but while it observes; not in a replay.
    fn timed_play(&self) -> bool {
        if self.replaying() {
            return false;
        }
        !self.watching() || self.settings.mode == Mode::Observe
    }

    fn stop_analysis(&mut self) -> Vec<Effect> {
        if self.analysis_id == 0 {
            return Vec::new();
        }
        self.analysis_id = 0;
        vec![Effect::StopAnalysis]
    }

    /// A chess computer ended its game. Only accept its result for the
    /// active local game, once the final position agrees with ours.
    pub fn on_board_draw(&mut self, now: Duration) -> Vec<Effect> {
        if !self.logical_board
            || self.remote
            || self.replaying()
            || self.setting_up
            || self.lost
            || self.pending.is_some()
            || self.game.ply_count() == 0
            || self.actual.as_ref() != Some(self.game.current().board())
            || !matches!(
                self.phase,
                Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
            )
        {
            return Vec::new();
        }
        let effects = self.declare(None, now);
        self.flush(effects)
    }

    /// The player declared the result on the board: `Some(winner)`, or a draw.
    fn declare(&mut self, winner: Option<Color>, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        self.clock.stop(now);
        let end = match winner {
            Some(winner) => GameEnd::Resignation { loser: !winner },
            None => GameEnd::Draw,
        };
        self.mismatch = None;
        self.paused = None;
        self.phase = Phase::Over(end);
        self.announce(Announcement::GameOver(end));
        effects.push(self.finished(Some(end)));
        effects
    }

    /// An online game: the server's clocks.
    pub fn on_remote_clock(&mut self, white: Duration, black: Duration, now: Duration) {
        if self.remote {
            self.clock.set(white, black, now);
        }
    }

    /// An online game: the server ended it.
    pub fn on_remote_end(&mut self, end: GameEnd, now: Duration) -> Vec<Effect> {
        if !self.remote || matches!(self.phase, Phase::Over(_) | Phase::WaitingForStart) {
            return Vec::new();
        }
        self.clock.stop(now);
        self.phase = Phase::Over(end);
        self.announce(Announcement::GameOver(end));
        let effects = vec![self.finished(Some(end))];
        self.flush(effects)
    }

    /// The engine plays now, with what it found so far. Not online.
    pub fn move_now(&mut self) -> Vec<Effect> {
        if self.phase == Phase::EngineThinking && !self.remote {
            self.aids.moved_now = true;
            vec![Effect::MoveNow]
        } else {
            Vec::new()
        }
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

    /// Whether the player may switch sides: on their turn, against the engine.
    pub fn can_switch_sides(&self) -> bool {
        self.phase == Phase::HumanToMove
            && !self.remote
            && !self.setting_up
            && !self.watching()
            && !self.replaying()
    }

    /// The engine takes the player's side, and plays; the player has the other one. The pieces
    /// stay as they stand, and each colour keeps its clock.
    pub fn switch_sides(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_sides() {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        self.switches.push(self.game.ply_count());
        self.aids.switched = true;
        self.take_other_side();
        effects.extend(self.continue_play(now));
        self.flush(effects)
    }

    fn take_other_side(&mut self) {
        self.human = !self.human;
        self.turned = !self.turned;
    }

    /// The sides were switched just now: the engine's move that followed is not on the board
    /// yet.
    pub fn can_switch_back(&self) -> bool {
        matches!(
            self.phase,
            Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        ) && !self.remote
            && self.switches.last() == Some(&self.game.ply_count())
    }

    /// The player takes their side back: it is their turn again.
    pub fn switch_back(&mut self, now: Duration) -> Vec<Effect> {
        if !self.can_switch_back() {
            return Vec::new();
        }
        let mut effects = self.cancel_search();
        self.switches.pop();
        self.aids.switched = !self.switches.is_empty();
        self.take_other_side();
        effects.extend(self.continue_play(now));
        // The engine's move may be half made on the board.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Takes back to the human's previous turn; the board must then be set back. Not online.
    pub fn undo(&mut self, now: Duration) -> Vec<Effect> {
        if self.remote {
            return Vec::new();
        }
        let plies = match self.phase {
            Phase::WaitingForStart => return Vec::new(),
            Phase::EngineThinking | Phase::EngineMoveToPlay(_) | Phase::Replayed => 1,
            // Both sides are the player's.
            Phase::HumanToMove if self.watching() => 1,
            Phase::HumanToMove => 2,
            Phase::Over(_) if self.game.current().turn() == self.human => 2,
            Phase::Over(_) => 1,
        };
        // Before the game goes on: a replay says its next move once the board is right.
        self.sync = true;
        let mut effects = self.take_back(plies, now);
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    fn start_game(&mut self, human: Color, now: Duration) -> Vec<Effect> {
        self.start_from(Chess::default(), human, now)
    }

    fn start_from(&mut self, start: Chess, human: Color, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.leave_interrupted());
        self.remote = false;
        if self.unsaved() {
            effects.push(self.finished(None));
        }
        self.forget_record();
        self.game_id += 1;
        self.game = Game::from_position(start);
        self.human = human;
        self.turned = false;
        self.switches.clear();
        self.aids = Aids::default();
        self.cadence = self.settings.cadence;
        self.clock = ChessClock::for_cadence(self.settings.cadence);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects
    }

    /// Re-reads the last snapshot after the game changed without the board moving.
    fn recheck(&mut self, now: Duration) -> Vec<Effect> {
        // The board shows a setting (an extra piece): it is not wrong, and is read again once the
        // piece is taken away. A lost board is read when it is back.
        if self.command.is_some() || self.lost {
            return Vec::new();
        }
        match self.actual.clone() {
            Some(actual) => self.on_actual(&actual, now),
            None => Vec::new(),
        }
    }

    fn on_actual(&mut self, actual: &Board, now: Duration) -> Vec<Effect> {
        if self.phase == Phase::WaitingForStart {
            return Vec::new();
        }
        if self.sync {
            // In a replay, the position its next move is made from.
            let expected = if self.replaying() {
                self.game.current().board().clone()
            } else {
                self.expected_board()
            };
            if &expected == actual {
                self.sync = false;
                self.off_board = false;
                self.clear_mismatch(now);
                self.announce_replayed();
            } else if self.off_board {
                return Vec::new();
            } else {
                self.track_mismatch(movedetect::corrections(&expected, actual), now);
                if let Some(m) = &mut self.mismatch
                    && !m.shown
                {
                    m.shown = true;
                    self.announce(Announcement::BoardWrong);
                }
                return Vec::new();
            }
        }
        match self.phase {
            Phase::WaitingForStart => Vec::new(),
            Phase::EngineMoveToPlay(m) => self.on_engine_move_board(m, actual, now),
            Phase::HumanToMove | Phase::EngineThinking => {
                match movedetect::detect(self.game.positions(), actual) {
                    Detection::Unchanged | Detection::InProgress => {
                        self.clear_mismatch(now);
                        Vec::new()
                    }
                    Detection::Move(m) if self.phase == Phase::HumanToMove => {
                        self.clear_mismatch(now);
                        self.note = None;
                        let played = self.describe(m, false);
                        self.announce(Announcement::Moved(played));
                        self.game.play(m);
                        let mut effects = if self.remote {
                            vec![Effect::SendMove(m)]
                        } else {
                            Vec::new()
                        };
                        effects.extend(self.after_move(now));
                        effects
                    }
                    Detection::Takeback(_) if self.remote => {
                        let fixes = movedetect::corrections(self.game.current().board(), actual);
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                    Detection::Takeback(plies) => {
                        self.clear_mismatch(now);
                        self.take_back(plies, now)
                    }
                    Detection::Move(_) => {
                        let fixes = movedetect::corrections(self.game.current().board(), actual);
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                    Detection::Mismatch(fixes) => {
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                }
            }
            Phase::Replayed => {
                match movedetect::detect(self.game.positions(), actual) {
                    Detection::Unchanged | Detection::InProgress => self.clear_mismatch(now),
                    Detection::Takeback(plies) => {
                        self.clear_mismatch(now);
                        return self.take_back(plies, now);
                    }
                    // The pieces are put away, or set up for a new game.
                    Detection::Move(_) | Detection::Mismatch(_) => {}
                }
                Vec::new()
            }
            Phase::Over(_) => match movedetect::detect(self.game.positions(), actual) {
                Detection::Takeback(plies) if !self.remote => self.take_back(plies, now),
                _ => Vec::new(),
            },
        }
    }

    fn on_engine_move_board(&mut self, m: Move, actual: &Board, now: Duration) -> Vec<Effect> {
        let target = self.expected_board();
        if &target == actual {
            self.clear_mismatch(now);
            self.note = None;
            let played = self.describe(m, true);
            self.announce(Announcement::Moved(played));
            self.game.play(m);
            return self.after_move(now);
        }
        match movedetect::detect(self.game.positions(), actual) {
            Detection::Unchanged | Detection::InProgress => {
                self.clear_mismatch(now);
                Vec::new()
            }
            Detection::Move(other)
                if self.settings.accept_other_engine_move && !self.remote && !self.replaying() =>
            {
                self.clear_mismatch(now);
                let played = self.describe(other, true);
                self.announce(Announcement::Moved(played));
                self.game.play(other);
                self.set_note(Note::OtherMoveAccepted, now);
                self.after_move(now)
            }
            Detection::Takeback(plies) if !self.remote => {
                self.clear_mismatch(now);
                self.take_back(plies, now)
            }
            Detection::Takeback(_) | Detection::Move(_) | Detection::Mismatch(_) => {
                self.track_mismatch(movedetect::corrections(&target, actual), now);
                Vec::new()
            }
        }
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

    fn after_move(&mut self, now: Duration) -> Vec<Effect> {
        let mover = !self.game.current().turn();
        if self.clock.running() == Some(mover) {
            self.clock.complete_move(now);
        } else if !self.remote && self.game.ply_count() == 1 && self.timed_play() {
            // The game's first move, made before any clock ran: it counts on the mover's clock
            // (its increment, a tournament's moves), without time spent.
            self.clock.start(mover, now);
            self.clock.complete_move(now);
        }
        // The end of a game replayed is said, the game neither over nor saved.
        if self.replaying() {
            if let Some(end) = self.game.end() {
                self.announce(Announcement::GameOver(end));
            }
            return self.continue_play(now);
        }
        if let Some(end) = self.game.end() {
            self.clock.stop(now);
            let mut effects = self.cancel_search();
            effects.extend(self.stop_analysis());
            self.phase = Phase::Over(end);
            self.announce(Announcement::GameOver(end));
            effects.push(self.finished(Some(end)));
            return effects;
        }
        self.continue_play(now)
    }

    /// Hands the move to the side to move and starts its clock.
    fn continue_play(&mut self, now: Duration) -> Vec<Effect> {
        self.engine_lost = false;
        let turn = self.game.current().turn();
        // A hint asked for in the position before is no longer one.
        self.hint_id = 0;
        if let Some(moves) = &self.replay {
            self.clock.stop(now);
            self.phase = match moves.get(self.game.ply_count()) {
                Some(&m) => Phase::EngineMoveToPlay(m),
                None => Phase::Replayed,
            };
            self.announce_replayed();
            return Vec::new();
        }
        if self.timed_play() {
            self.start_clock(turn, now);
        } else {
            self.clock.stop(now);
        }
        if self.watching() {
            // The player plays both sides; the engine analyses.
            self.phase = Phase::HumanToMove;
            self.search_id += 1;
            self.analysis_id = self.search_id;
            vec![Effect::Analyze {
                id: self.analysis_id,
                position: self.game.current().clone(),
                history: self.game.positions().to_vec(),
            }]
        } else if turn == self.human {
            self.phase = Phase::HumanToMove;
            if self.settings.mode == Mode::Brain && !self.remote {
                // The engine thinks on the player's time: its next search starts from what
                // it found (Gaia keeps its table from one search to the next).
                self.search_id += 1;
                self.pondering = true;
                return vec![Effect::Ponder {
                    id: self.search_id,
                    position: self.game.current().clone(),
                    history: self.game.positions().to_vec(),
                }];
            }
            Vec::new()
        } else if self.remote {
            // The opponent's move comes from the server.
            self.phase = Phase::EngineThinking;
            Vec::new()
        } else {
            self.phase = Phase::EngineThinking;
            // Its search replaces the thinking on the player's time.
            self.pondering = false;
            self.search_id += 1;
            vec![Effect::Search {
                id: self.search_id,
                position: self.game.current().clone(),
                history: self.game.positions().to_vec(),
                limits: self.search_limits(now),
            }]
        }
    }

    /// The next move of the game replayed, said once the board shows the position before it.
    fn announce_replayed(&mut self) {
        if self.replaying()
            && !self.sync
            && let Phase::EngineMoveToPlay(m) = self.phase
        {
            let next = self.describe(m, true);
            self.announce(Announcement::EngineMove(next));
        }
    }

    /// What the engine may spend on its move, from the time control and the clocks.
    fn search_limits(&self, now: Duration) -> SearchLimits {
        let engine = !self.human;
        match self.settings.cadence {
            Cadence::MoveTime(time) => SearchLimits {
                movetime: Some(time),
                ..SearchLimits::default()
            },
            // As a tournament's clock: the engine spends more on the moves that need it.
            Cadence::MoveAverage(_) => SearchLimits {
                clock: self
                    .clock
                    .on_average(engine)
                    .map(|(left, moves)| ClockLimits {
                        white: left,
                        black: left,
                        increment: Duration::ZERO,
                        moves_to_go: Some(moves),
                    }),
                ..SearchLimits::default()
            },
            Cadence::Depth(depth) => SearchLimits {
                depth: Some(depth),
                ..SearchLimits::default()
            },
            Cadence::Nodes(nodes) => SearchLimits {
                nodes: Some(nodes),
                ..SearchLimits::default()
            },
            Cadence::Game(_) | Cadence::Tournament { .. } => SearchLimits {
                clock: Some(ClockLimits {
                    white: self.clock.remaining(Color::White, now),
                    black: self.clock.remaining(Color::Black, now),
                    increment: self.clock.increment(),
                    moves_to_go: self.clock.moves_to_go(engine),
                }),
                ..SearchLimits::default()
            },
        }
    }

    fn take_back(&mut self, plies: usize, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        self.clock.stop(now);
        let taken = self.game.undo(plies);
        self.aids.taken_back |= taken > 0;
        let played = self.game.ply_count();
        self.switches.retain(|&at| at <= played);
        self.set_note(Note::TakenBack(taken), now);
        self.announce(Announcement::TakenBack(taken));
        effects.extend(self.continue_play(now));
        effects
    }

    /// The game in progress, to save when the program stops (`None` without a move, or when
    /// the game is over and already reported).
    pub fn game_in_progress(&self) -> Option<FinishedGame> {
        self.unsaved().then(|| self.record(None))
    }

    /// The game as it is, over or not.
    pub fn game_so_far(&self) -> FinishedGame {
        self.record(match self.phase {
            Phase::Over(end) => Some(end),
            _ => None,
        })
    }

    /// The game in progress has moves to save: not one being replayed, nor one from a recorded
    /// game without a move of its own.
    fn unsaved(&self) -> bool {
        !matches!(self.phase, Phase::Over(_) | Phase::WaitingForStart)
            && !self.replaying()
            && self.game.ply_count() > 0
            && !self.loaded.starts_with(self.game.moves())
    }

    /// The game is no longer, or not, one from a recorded game.
    fn forget_record(&mut self) {
        self.replay = None;
        self.loaded.clear();
        self.off_board = false;
    }

    fn finished(&self, end: Option<GameEnd>) -> Effect {
        Effect::GameFinished(self.record(end))
    }

    fn record(&self, end: Option<GameEnd>) -> FinishedGame {
        FinishedGame {
            id: self.game_id,
            game: self.game.clone(),
            human: self.human,
            switches: self.switches.clone(),
            aids: self.aids,
            recorded: !self.loaded.is_empty(),
            end,
            online: self.remote,
        }
    }

    fn cancel_search(&mut self) -> Vec<Effect> {
        self.engine_lost = false;
        if self.phase == Phase::EngineThinking {
            self.search_id += 1;
            vec![Effect::CancelSearch]
        } else if std::mem::take(&mut self.pondering) {
            vec![Effect::CancelSearch]
        } else {
            Vec::new()
        }
    }

    fn track_mismatch(&mut self, corrections: Vec<Correction>, now: Duration) {
        match &mut self.mismatch {
            Some(m) => m.corrections = corrections,
            None => {
                self.mismatch = Some(Mismatch {
                    since: now,
                    corrections,
                    shown: false,
                });
            }
        }
    }

    fn clear_mismatch(&mut self, now: Duration) {
        if let Some(m) = self.mismatch.take()
            && m.shown
        {
            if let Some(color) = self.paused.take() {
                self.clock.start(color, now);
            }
            self.set_note(Note::BoardFixed, now);
            self.announce(Announcement::BoardFixed);
        }
    }

    /// Starts `color`'s clock once a move is played: a game made ready (the pieces set up, a new
    /// game) waits for its first move, whoever plays it; online, the server's clocks run as it
    /// says. While the board is lost (not online), once it is back.
    fn start_clock(&mut self, color: Color, now: Duration) {
        if !self.remote && self.game.ply_count() == 0 {
            self.clock.stop(now);
        } else if self.lost && !self.remote {
            self.clock.stop(now);
            self.paused = Some(color);
        } else {
            self.clock.start(color, now);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::codes_from_board;
    use shakmaty::Square;
    use shakmaty::uci::UciMove;

    const T: fn(u64) -> Duration = Duration::from_millis;

    fn mv(pos: &Chess, uci: &str) -> Move {
        uci.parse::<UciMove>()
            .expect("uci")
            .to_move(pos)
            .expect("legal")
    }

    fn codes(board: &Board) -> [PieceCode; 64] {
        codes_from_board(board, Orientation::WhiteBottom)
    }

    fn board_after(session: &Session, uci: &str) -> Board {
        let pos = session.game().current().clone();
        let m = mv(&pos, uci);
        pos.play(m).expect("legal").board().clone()
    }

    /// The effects that ask for work (searches, cancels, saves), without the announcements and
    /// what to keep across a power cut.
    fn work(effects: Vec<Effect>) -> Vec<Effect> {
        effects
            .into_iter()
            .filter(|e| !matches!(e, Effect::Announce(_) | Effect::Persist(_)))
            .collect()
    }

    fn search_id(effects: &[Effect]) -> u64 {
        let ids: Vec<u64> = effects
            .iter()
            .filter_map(|e| match e {
                Effect::Search { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        match ids.as_slice() {
            [id] => *id,
            other => panic!("expected one search, got {other:?}"),
        }
    }

    /// A game just started, White at the bottom.
    fn on_the_board() -> Session {
        let mut s = Session::new(Settings::default());
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            T(0),
        );
        s
    }

    /// The engine takes White on the player's turn and plays; the pieces, the screen's bottom
    /// and the clocks stay as they are; the player's moves are Black's from then on.
    #[test]
    fn switching_sides() {
        let mut s = Session::new(Settings::default());
        let show = |s: &mut Session, board: &Board, at: u64| {
            s.on_board(&codes_from_board(board, Orientation::WhiteBottom), T(at))
        };
        show(&mut s, &Board::new(), 0);
        assert!(s.can_switch_sides() && !s.can_switch_back());
        let effects = s.switch_sides(T(1000));
        let Some(Effect::Search { id, position, .. }) =
            effects.iter().find(|e| matches!(e, Effect::Search { .. }))
        else {
            panic!("no search: {effects:?}")
        };
        assert_eq!((s.human(), s.facing()), (Color::Black, Color::White));
        let e4 = position
            .legal_moves()
            .into_iter()
            .find(|m| m.to() == Square::E4);
        let id = *id;
        s.on_engine_move(id, e4.expect("e4"), T(2000));
        assert!(s.can_switch_back() && !s.can_switch_sides());
        let mut played = Chess::default();
        played.play_unchecked(e4.expect("e4"));
        show(&mut s, played.board(), 3000);
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(!s.can_switch_back(), "its move stands on the board");
        let e5 = played
            .legal_moves()
            .into_iter()
            .find(|m| m.to() == Square::E5);
        played.play_unchecked(e5.expect("e5"));
        let effects = show(&mut s, played.board(), 10_000);
        assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
        assert_eq!(s.clock().running(), Some(Color::White));
        let kept = s.interrupted().expect("in progress");
        assert_eq!(kept.human, Color::Black);
        assert_eq!(kept.orientation, Orientation::WhiteBottom);
        let game = s.game_in_progress().expect("moves");
        assert_eq!((game.human, game.switches), (Color::Black, vec![0]));
        // The next game is an ordinary one.
        show(&mut s, &Board::new(), 20_000);
        assert_eq!((s.human(), s.facing()), (Color::White, Color::White));
        assert!(s.can_switch_sides());
    }

    /// Given back before the engine's move is made; a takeback forgets a later change.
    #[test]
    fn switching_back() {
        let mut s = on_the_board();
        let effects = s.switch_sides(T(1000));
        let search = effects.iter().find_map(|e| match e {
            Effect::Search { id, position, .. } => Some((*id, position.legal_moves()[0])),
            _ => None,
        });
        let (id, m) = search.expect("a search");
        let effects = s.switch_back(T(1500));
        assert!(effects.iter().any(|e| matches!(e, Effect::CancelSearch)));
        assert!(s.on_engine_move(id, m, T(1600)).is_empty(), "too late");
        assert_eq!((s.human(), s.phase()), (Color::White, Phase::HumanToMove));
        assert!(!s.can_switch_back() && s.switch_back(T(1700)).is_empty());
        // Its move chosen, still to be made.
        let effects = s.switch_sides(T(2000));
        let id = effects.iter().find_map(|e| match e {
            Effect::Search { id, .. } => Some(*id),
            _ => None,
        });
        s.on_engine_move(id.expect("a search"), m, T(2500));
        assert!(matches!(s.phase(), Phase::EngineMoveToPlay(_)));
        s.switch_back(T(3000));
        assert_eq!((s.human(), s.phase()), (Color::White, Phase::HumanToMove));
        assert!(s.switches.is_empty());
    }

    #[test]
    fn move_now_while_the_engine_thinks_only() {
        let mut s = on_the_board();
        assert!(s.move_now().is_empty());
        s.switch_sides(T(1000));
        assert!(matches!(s.move_now()[..], [Effect::MoveNow]));
        assert_eq!(s.phase(), Phase::EngineThinking);
        // Not while the player plays both sides.
        let mut s = on_the_board();
        s.set_mode(Mode::Analysis, T(1000));
        assert!(!s.can_switch_sides() && s.switch_sides(T(2000)).is_empty());
    }

    /// The kings in the centre end the game with the result they declare: on d5 and e4, White
    /// wins, whatever the rest of the board.
    #[test]
    fn the_kings_in_the_centre_declare_the_result() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert!(id > 0);
        let mut board = s.expected_board();
        let pawn = board.remove_piece_at(Square::E4).expect("the pawn on e4");
        board.set_piece_at(Square::E3, pawn);
        let white = board.remove_piece_at(Square::E1).expect("the white king");
        let black = board.remove_piece_at(Square::E8).expect("the black king");
        board.set_piece_at(Square::E4, white);
        board.set_piece_at(Square::D5, black);
        let effects = work(s.on_board(&codes(&board), T(2000)));
        let end = GameEnd::Resignation {
            loser: Color::Black,
        };
        assert_eq!(s.phase(), Phase::Over(end));
        assert!(matches!(effects.first(), Some(Effect::CancelSearch)));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::GameFinished(f) if f.end == Some(end)))
        );
        assert!(s.clock().running().is_none());
    }

    /// A setting chosen on the board restarts a game with no move yet: the extra queen is not a
    /// wrong board, and once taken away the game goes on.
    #[test]
    fn a_setting_on_the_board_is_not_a_wrong_board() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let mut asking = Board::new();
        asking.set_piece_at(Square::H5, Color::Black.queen());
        let effects = s.on_board(&codes(&asking), T(1000));
        assert!(matches!(
            effects.first(),
            Some(Effect::Command(BoardCommand::Level(7)))
        ));
        // The level applies to this game, which starts again.
        s.new_game(Color::White, T(1000));
        s.on_tick(T(5000));
        assert!(
            s.corrections().is_none(),
            "the queen is a setting, not an error"
        );
        s.on_board(&codes(&Board::new()), T(6000));
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(s.corrections().is_none());
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(7000)));
        assert!(id > 0, "moves count again");
    }

    /// An analysis left for the normal mode: its moves reported unfinished, the analysis
    /// stopped, no game until the starting position is set up, which starts a game against the
    /// engine; the starting position already on the board makes it ready at once.
    #[test]
    fn an_analysis_left_for_a_game() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.set_mode(Mode::Analysis, T(100));
        s.on_board(&codes(&board_after(&s, "e2e4")), T(1000));
        let effects = s.leave(Mode::Normal, T(2000));
        assert!(matches!(effects.first(), Some(Effect::StopAnalysis)));
        let left = finished(&effects);
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].game.ply_count(), left[0].end), (1, None));
        assert_eq!(
            (s.phase(), s.mode()),
            (Phase::WaitingForStart, Mode::Normal)
        );
        assert_eq!(s.analysis_id(), 0);
        let effects = s.on_board(&codes(&Board::new()), T(3000));
        assert!(announced(&effects).iter().any(|a| a == "NewGame"));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(4000)));
        assert!(id > 0, "the engine plays");

        // Left with the starting position on the board: a game ready, nothing reported.
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.set_mode(Mode::Analysis, T(100));
        let effects = s.leave(Mode::Normal, T(200));
        assert!(finished(&effects).is_empty());
        assert_eq!((s.phase(), s.mode()), (Phase::HumanToMove, Mode::Normal));
        assert!(s.clock().running().is_none());
    }

    /// The engine watching: the player plays both sides, every position is analysed, the clocks
    /// stand still, a takeback is one move; back to a game against the engine, it plays its side.
    #[test]
    fn the_engine_watching() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let effects = s.set_mode(Mode::Analysis, T(100));
        let Some(Effect::Analyze { id, .. }) = effects.first() else {
            panic!("an analysis: {effects:?}")
        };
        assert_eq!(*id, s.analysis_id());
        assert!(s.clock().running().is_none(), "no clock while analysing");

        // White's move, then Black's, both the player's.
        let effects = work(s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert!(matches!(effects.as_slice(), [Effect::Analyze { .. }]));
        assert_eq!(s.phase(), Phase::HumanToMove);
        let effects = work(s.on_board(&codes(&board_after(&s, "e7e5")), T(2000)));
        assert!(matches!(effects.as_slice(), [Effect::Analyze { .. }]));
        assert_eq!(s.game().ply_count(), 2);
        assert!(
            s.hint().is_empty(),
            "the analysis shows the best move already"
        );

        // A takeback is one move.
        s.undo(T(3000));
        assert_eq!(s.game().ply_count(), 1);

        // Back to the engine: Black to move is the engine's side, it searches.
        let effects = s.set_mode(Mode::Normal, T(4000));
        assert!(s.aids().hint, "Gaia's analysis was a help");
        assert!(matches!(effects.first(), Some(Effect::StopAnalysis)));
        search_id(&effects);
        assert_eq!(s.analysis_id(), 0);
    }

    /// Observing, the clocks run, from the first move.
    #[test]
    fn observing_keeps_the_clocks() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.set_mode(Mode::Observe, T(100));
        assert_eq!(s.clock().running(), None, "not before the first move");
        s.on_board(&codes(&board_after(&s, "d2d4")), T(1000));
        assert_eq!(s.clock().running(), Some(Color::Black));
    }

    #[test]
    fn temporary_analysis_preserves_observer_clocks_and_restarts_the_live_analysis() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.set_mode(Mode::Observe, T(100));
        s.on_board(&codes(&board_after(&s, "d2d4")), T(1000));
        let analysis = s.analysis_id();
        let left = s.clock().remaining(Color::Black, T(2000));
        assert!(matches!(
            s.suspend(T(2000)).as_slice(),
            [Effect::StopAnalysis]
        ));
        assert_eq!(s.clock().running(), None);
        assert_eq!(s.clock().remaining(Color::Black, T(32000)), left);
        s.resume(T(32000));
        assert!(s.analysis_id() > analysis);
        assert_eq!(s.clock().running(), Some(Color::Black));
        assert_eq!(s.clock().remaining(Color::Black, T(32000)), left);
        assert_eq!(s.game().ply_count(), 1);
    }

    /// A hint, on the player's turn only, and no longer once they moved.
    #[test]
    fn hints() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let effects = s.hint();
        let Some(Effect::Hint { id, .. }) = effects.first() else {
            panic!("a hint: {effects:?}")
        };
        assert_eq!(*id, s.hint_id());
        s.on_board(&codes(&board_after(&s, "e2e4")), T(1000));
        assert_eq!(s.hint_id(), 0);
        assert!(s.hint().is_empty(), "not on the engine's turn");
        // Told of the game, until the next one.
        assert_eq!(s.game_so_far().aids.to_text(), "hint");
        s.undo(T(1500));
        assert_eq!(s.aids().to_text(), "hint undo");
        s.new_game(Color::White, T(2000));
        assert_eq!(s.aids(), Aids::default());
    }

    /// Brain: on the player's turn the engine thinks; their move brings its own search, which
    /// replaces that thinking; a game ended by the player, or back to the normal mode, stops it.
    #[test]
    fn brain_thinks_on_the_players_time() {
        let settings = Settings {
            mode: Mode::Brain,
            ..Settings::default()
        };
        let mut s = Session::new(settings);
        let effects = work(s.on_board(&codes(&Board::new()), T(0)));
        assert!(matches!(effects.as_slice(), [Effect::Ponder { .. }]));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "f2f3")), T(1000)));
        let reply = mv(s.game().current(), "e7e5");
        s.on_engine_move(id, reply, T(2000));
        let effects = work(s.on_board(&codes(&s.expected_board()), T(3000)));
        assert!(
            matches!(effects.as_slice(), [Effect::Ponder { .. }]),
            "{effects:?}"
        );
        // Fool's mate is the engine's; the player's own mate would stop it the same way.
        let effects = work(s.set_mode(Mode::Normal, T(4000)));
        assert!(
            matches!(effects.as_slice(), [Effect::CancelSearch]),
            "{effects:?}"
        );
        assert!(work(s.set_mode(Mode::Normal, T(4100))).is_empty());
    }

    /// A move that ends the game while the engine thinks on the player's time stops it.
    #[test]
    fn a_mate_stops_the_thinking_on_the_players_time() {
        let mut s = Session::new(Settings {
            mode: Mode::Brain,
            ..Settings::default()
        });
        s.on_board(&codes(&Board::new()), T(0));
        // The engine plays Black's moves of a fool's mate the other way round.
        for (human, engine) in [("e2e4", "f7f6"), ("d2d4", "g7g5")] {
            let id = search_id(&s.on_board(&codes(&board_after(&s, human)), T(1000)));
            let reply = mv(s.game().current(), engine);
            s.on_engine_move(id, reply, T(2000));
            s.on_board(&codes(&s.expected_board()), T(3000));
        }
        let effects = work(s.on_board(&codes(&board_after(&s, "d1h5")), T(4000)));
        assert!(
            matches!(effects.first(), Some(Effect::CancelSearch)),
            "{effects:?}"
        );
        assert!(matches!(s.phase(), Phase::Over(GameEnd::Checkmate { .. })));
    }

    /// A board plugged in on the switch-off position does not switch off; set later, it does.
    #[test]
    fn switch_off_is_not_the_first_board_seen() {
        let mut off = Board::new();
        off.set_piece_at(Square::E1, Color::White.queen());
        let mut s = Session::new(Settings::default());
        let first = s.on_board(&codes(&off), T(0));
        assert!(!first.iter().any(|e| matches!(e, Effect::Command(_))));
        s.on_board(&codes(&Board::new()), T(1000));
        let later = s.on_board(&codes(&off), T(2000));
        assert!(matches!(
            later.first(),
            Some(Effect::Command(BoardCommand::PowerOff))
        ));
    }

    #[test]
    fn plays_a_game_against_the_engine() {
        let mut s = Session::new(Settings::default());
        assert_eq!(s.phase(), Phase::WaitingForStart);
        assert!(work(s.on_board(&codes(&Board::new()), T(0))).is_empty());
        assert_eq!((s.phase(), s.human()), (Phase::HumanToMove, Color::White));
        assert_eq!(s.note(T(10)), Some(Note::NewGame));

        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert_eq!(s.phase(), Phase::EngineThinking);
        assert_eq!(s.clock().running(), Some(Color::Black));

        let reply = mv(s.game().current(), "e7e5");
        assert!(work(s.on_engine_move(id, reply, T(2000))).is_empty());
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(reply));
        assert_eq!(
            s.clock().running(),
            None,
            "clocks wait while the engine's move is played"
        );

        let target = s.expected_board();
        assert!(work(s.on_board(&codes(&target), T(3000))).is_empty());
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.game().ply_count(), 2);
        assert_eq!(s.clock().running(), Some(Color::White));
    }

    #[test]
    fn an_extra_queen_on_the_starting_position_asks_for_a_book() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let mut with_queen = Board::new();
        with_queen.set_piece_at(
            Square::B4,
            shakmaty::Piece {
                color: Color::Black,
                role: shakmaty::Role::Queen,
            },
        );
        let effects = s.on_board(&codes(&with_queen), T(1000));
        assert!(matches!(
            effects.as_slice(),
            [
                Effect::Command(BoardCommand::Book(9)),
                Effect::Announce(Announcement::Command(BoardCommand::Book(9)))
            ]
        ));
        // Once: the same board again asks for nothing, and it is not a wrong board.
        assert!(s.on_board(&codes(&with_queen), T(1100)).is_empty());
        assert!(s.on_tick(T(9000)).is_empty());
        assert_eq!(s.corrections(), None);
        // The queen goes: the same game goes on, which a new queen can change again.
        assert!(s.on_board(&codes(&Board::new()), T(9500)).is_empty());
        assert_eq!(s.phase(), Phase::HumanToMove);
        let effects = s.on_board(&codes(&with_queen), T(9600));
        assert!(matches!(effects.first(), Some(Effect::Command(_))));

        // Playing Black: the squares are the same, seen from White.
        let mut s = Session::new(Settings::default());
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::BlackBottom),
            T(0),
        );
        let effects = s.on_board(
            &codes_from_board(&with_queen, Orientation::BlackBottom),
            T(1000),
        );
        assert!(matches!(
            effects.first(),
            Some(Effect::Command(BoardCommand::Book(9)))
        ));
    }

    #[test]
    fn an_engine_without_a_move_resigns() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert!(
            s.on_engine_gave_up(id + 1, T(1500)).is_empty(),
            "a stale search"
        );
        let effects = s.on_engine_gave_up(id, T(2000));
        assert_eq!(
            s.phase(),
            Phase::Over(GameEnd::Resignation {
                loser: Color::Black
            })
        );
        assert!(effects.iter().any(|e| matches!(e, Effect::GameFinished(_))));
    }

    #[test]
    fn a_failing_engine_does_not_resign() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert!(!s.on_engine_failed(id + 1, T(1500)), "a stale search");
        assert!(s.ask_again(T(1500)).is_empty(), "nothing failed");

        // The game waits, and so does the engine's clock.
        assert!(s.on_engine_failed(id, T(2000)));
        assert!(s.engine_lost());
        assert_eq!(s.phase(), Phase::EngineThinking);
        let left = s.clock().remaining(Color::Black, T(2000));
        assert_eq!(s.clock().remaining(Color::Black, T(60_000)), left);
        assert!(s.on_tick(T(60_000)).is_empty());

        // Asked again, it plays; the answer to the search that failed no longer counts.
        let again = search_id(&s.ask_again(T(60_000)));
        assert!(!s.engine_lost());
        assert_ne!(again, id);
        assert_eq!(s.clock().running(), Some(Color::Black));
        let reply = s.game().current().legal_moves()[0];
        assert!(s.on_engine_move(id, reply, T(61_000)).is_empty());
        s.on_engine_move(again, reply, T(61_000));
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(reply));
    }

    #[test]
    fn a_move_taken_back_forgets_the_engine_that_failed() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1000)));
        assert!(s.on_engine_failed(id, T(2000)));
        s.on_board(&codes(&Board::new()), T(3000));
        assert!(!s.engine_lost());
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(s.ask_again(T(4000)).is_empty());
    }

    #[test]
    fn reversed_start_means_playing_black() {
        let mut s = Session::new(Settings::default());
        let reversed = codes_from_board(&Board::new(), Orientation::BlackBottom);
        let effects = s.on_board(&reversed, T(0));
        assert_eq!(
            (s.human(), s.orientation()),
            (Color::Black, Orientation::BlackBottom)
        );
        search_id(&effects);
    }

    #[test]
    fn only_a_live_local_game_accepts_the_chess_computers_draw() {
        let mut s = Session::new(Settings::default());
        let start = codes(&Board::new());
        s.on_logical_board(&start, T(0));
        assert!(s.on_board_draw(T(1)).is_empty());
        let after = codes(&board_after(&s, "e2e4"));
        s.on_logical_board(&after, T(2));
        let effects = s.on_board_draw(T(3));
        assert_eq!(s.phase(), Phase::Over(GameEnd::Draw));
        assert!(effects.iter().any(|e| matches!(e, Effect::CancelSearch)));
        assert_eq!(finished(&effects).len(), 1);
        assert!(s.on_board_draw(T(4)).is_empty());

        s.start_remote(
            Chess::default(),
            &ucis("e2e4"),
            Color::Black,
            TimeControl::fischer(10, 5),
            T(5),
        );
        s.on_logical_board(&after, T(6));
        assert!(s.on_board_draw(T(7)).is_empty());
        assert_eq!(s.phase(), Phase::HumanToMove);
    }

    #[test]
    fn logical_squares_survive_reconnection_until_a_sensor_board_takes_over() {
        let mut s = Session::new(Settings::default());
        let start = codes(&Board::new());
        s.on_logical_board(&start, T(0));
        s.new_game(Color::Black, T(10));
        let game_id = s.game_id();
        s.on_board_lost(T(20));
        s.on_logical_board(&start, T(30));
        assert_eq!(s.game_id(), game_id);
        assert_eq!(s.human(), Color::Black);
        assert_eq!(s.orientation(), Orientation::BlackBottom);
        assert_eq!(s.field_orientation(), Orientation::WhiteBottom);
        assert_eq!(s.actual_board(), Some(&Board::new()));
        s.on_board_lost(T(40));
        let reversed = codes_from_board(&Board::new(), Orientation::BlackBottom);
        s.on_board(&reversed, T(50));
        assert_eq!(s.field_orientation(), Orientation::BlackBottom);
        assert_eq!(s.actual_board(), Some(&Board::new()));
    }

    #[test]
    fn stale_or_illegal_engine_replies_are_ignored() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "d2d4")), T(10)));
        let reply = mv(s.game().current(), "d7d5");
        s.on_engine_move(id + 7, reply, T(20));
        assert_eq!(s.phase(), Phase::EngineThinking);
        let illegal = mv(&Chess::default(), "e2e4");
        s.on_engine_move(id, illegal, T(20));
        assert_eq!(s.phase(), Phase::EngineThinking);
    }

    #[test]
    fn another_move_for_the_engine_is_accepted() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(10)));
        s.on_engine_move(id, mv(s.game().current(), "e7e5"), T(20));
        s.on_board(&codes(&board_after(&s, "c7c5")), T(30));
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(
            s.game().last_san().map(|m| m.to_string()).as_deref(),
            Some("c5")
        );
        assert_eq!(s.note(T(40)), Some(Note::OtherMoveAccepted));
    }

    #[test]
    fn a_wrong_board_is_reported_after_the_delay_and_stops_the_clock() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        exchange(&mut s, "e2e4", "e7e5", 0);
        let right = s.expected_board();
        let mut wrong = right.clone();
        let knight = wrong.remove_piece_at(Square::G1).expect("knight");
        wrong.set_piece_at(Square::D5, knight);
        s.on_board(&codes(&wrong), T(1000));
        s.on_tick(T(2000));
        assert!(s.corrections().is_none(), "not before the delay");
        s.on_tick(T(3100));
        assert_eq!(s.corrections().map(<[Correction]>::len), Some(2));
        assert_eq!(s.clock().running(), None);

        s.on_board(&codes(&right), T(4000));
        assert!(s.corrections().is_none());
        assert_eq!(s.clock().running(), Some(Color::White));
        assert_eq!(s.note(T(4001)), Some(Note::BoardFixed));
    }

    /// The board lost while the player thinks: their clock stops, no flag falls and no
    /// correction shows; back as it was, the clock goes on with the time it had (#136).
    #[test]
    fn a_lost_board_stops_the_clock_until_it_is_back() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        // 1. e4 e5, White's clock running from the reply on the board.
        exchange(&mut s, "e2e4", "e7e5", 0);
        let effects = s.on_board_lost(T(5_002));
        assert!(announced(&effects).iter().any(|a| a == "BoardLost"));
        assert!(s.board_lost());
        assert_eq!(s.clock().running(), None);
        assert!(
            work(s.on_tick(T(2_000_000))).is_empty(),
            "no flag while lost"
        );
        assert!(s.corrections().is_none());

        let effects = s.on_board(&codes(&s.expected_board()), T(2_000_000));
        assert!(announced(&effects).iter().any(|a| a == "BoardBack"));
        assert!(!s.board_lost());
        assert_eq!(s.clock().running(), Some(Color::White));
        assert_eq!(
            s.clock().remaining(Color::White, T(2_000_000)),
            Duration::from_secs(15 * 60 + 10 - 5)
        );
        assert_eq!(s.note(T(2_000_001)), Some(Note::BoardBack));
    }

    /// A move made while the board was lost is played when it is back: the player's clock
    /// completes it (the increment; the game's first move takes no time) and the engine's turn
    /// begins.
    #[test]
    fn a_move_made_while_the_board_was_lost_is_played() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.on_board_lost(T(1_000));
        let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(60_000));
        assert!(search_id(&effects) > 0);
        assert_eq!(s.game().ply_count(), 1);
        assert_eq!(s.clock().running(), Some(Color::Black));
        assert_eq!(
            s.clock().remaining(Color::White, T(60_000)),
            Duration::from_secs(15 * 60 + 10)
        );
    }

    /// Back with a wrong board: the corrections show at once, the clock waiting until the
    /// board is right.
    #[test]
    fn a_wrong_board_after_the_loss_shows_the_corrections_at_once() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        exchange(&mut s, "e2e4", "e7e5", 0);
        s.on_board_lost(T(1_002));
        let right = s.expected_board();
        let mut wrong = right.clone();
        let knight = wrong.remove_piece_at(Square::G1).expect("knight");
        wrong.set_piece_at(Square::D5, knight);
        let effects = s.on_board(&codes(&wrong), T(30_000));
        assert!(announced(&effects).iter().any(|a| a == "BoardWrong"));
        assert_eq!(s.corrections().map(<[Correction]>::len), Some(2));
        assert_eq!(s.clock().running(), None);

        s.on_board(&codes(&right), T(40_000));
        assert!(s.corrections().is_none());
        assert_eq!(s.clock().running(), Some(Color::White));
        assert_eq!(
            s.clock().remaining(Color::White, T(40_000)),
            Duration::from_secs(15 * 60 + 10 - 1)
        );
        assert_eq!(s.note(T(40_001)), Some(Note::BoardFixed));
    }

    /// The engine's move found while the board is lost: its clock completes the move, and the
    /// move waits to be played on the board once it is back.
    #[test]
    fn the_engines_move_while_the_board_is_lost_waits_for_it() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
        s.on_board_lost(T(3_000));
        let e5 = mv(s.game().current(), "e7e5");
        s.on_engine_move(id, e5, T(20_000));
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(e5));
        assert_eq!(s.clock().running(), None);
        assert_eq!(
            s.clock().remaining(Color::Black, T(20_000)),
            Duration::from_secs(15 * 60 - 2 + 10)
        );
        assert!(s.corrections().is_none(), "not read while lost");

        s.on_board(&codes(&board_after(&s, "e7e5")), T(50_000));
        assert_eq!(s.game().ply_count(), 2);
        assert_eq!(s.clock().running(), Some(Color::White));
    }

    /// A new game started while the board is lost: the board, back, must show the starting
    /// position; the game is then ready, its clocks waiting for its first move.
    #[test]
    fn a_new_game_while_the_board_is_lost_waits_for_the_board() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
        s.on_board_lost(T(2_000));
        s.new_game(Color::White, T(3_000));
        assert_eq!(s.clock().running(), None);

        // The board, back, still shows the old game.
        s.on_board(&codes(s.actual_board().expect("seen")), T(10_000));
        assert!(s.corrections().is_some());
        assert_eq!(s.clock().running(), None);
        s.on_board(&codes(&Board::new()), T(20_000));
        assert!(s.corrections().is_none());
        assert_eq!(s.clock().running(), None);
        assert_eq!(
            s.clock().remaining(Color::White, T(20_000)),
            Duration::from_mins(15)
        );
        s.on_board(&codes(&board_after(&s, "e2e4")), T(30_000));
        assert_eq!(s.clock().running(), Some(Color::Black));
    }

    /// What each call says to keep across a power cut.
    fn persisted(effects: &[Effect]) -> Vec<Option<usize>> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Persist(kept) => Some(kept.as_ref().map(|k| k.game.ply_count())),
                _ => None,
            })
            .collect()
    }

    /// The game is kept after each move, the engine's chosen move with it, and no longer once
    /// it is over (#95).
    #[test]
    fn the_game_is_kept_after_each_change_until_it_ends() {
        let mut s = Session::new(Settings::default());
        assert!(persisted(&s.on_board(&codes(&Board::new()), T(0))).is_empty());
        let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
        assert_eq!(persisted(&effects), [Some(1)]);
        let id = search_id(&effects);
        let e5 = mv(s.game().current(), "e7e5");
        let effects = s.on_engine_move(id, e5, T(2_000));
        let Some(Effect::Persist(Some(kept))) =
            effects.iter().find(|e| matches!(e, Effect::Persist(_)))
        else {
            panic!("the engine's move kept: {effects:?}")
        };
        assert_eq!(kept.engine_move, Some(e5));
        // The first move took no time.
        assert_eq!(kept.time.white, Duration::from_secs(15 * 60 + 10));
        let effects = s.on_board(&codes(&s.expected_board()), T(3_000));
        assert_eq!(persisted(&effects), [Some(2)]);
        assert!(persisted(&s.on_tick(T(3_500))).is_empty(), "nothing new");

        // The kings alone in the centre: White wins, and nothing is kept any more.
        let mut board = s.expected_board();
        let pawn = board.remove_piece_at(Square::E4).expect("the pawn on e4");
        board.set_piece_at(Square::E3, pawn);
        let pawn = board.remove_piece_at(Square::E5).expect("the pawn on e5");
        board.set_piece_at(Square::E6, pawn);
        let white = board.remove_piece_at(Square::E1).expect("the white king");
        let black = board.remove_piece_at(Square::E8).expect("the black king");
        board.set_piece_at(Square::E4, white);
        board.set_piece_at(Square::D5, black);
        let effects = s.on_board(&codes(&board), T(4_000));
        assert!(matches!(s.phase(), Phase::Over(_)));
        assert_eq!(persisted(&effects), [None]);
    }

    /// A game in progress, kept: White has played e4 and the engine e5, White to move.
    fn kept_game() -> Interrupted {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
        let e5 = mv(s.game().current(), "e7e5");
        s.on_engine_move(id, e5, T(5_000));
        s.on_board(&codes(&s.expected_board()), T(6_000));
        s.interrupted().expect("a game in progress")
    }

    /// Switched on again with the board as the game left it: the game goes on, its clocks as
    /// they were at the start of the turn.
    #[test]
    fn an_interrupted_game_on_the_board_is_taken_up() {
        let kept = kept_game();
        let board = kept.game.current().board().clone();
        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept);
        let effects = s.on_board(&codes(&board), T(100));
        assert_eq!(s.game().ply_count(), 2);
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.clock().running(), Some(Color::White));
        // White's first move took no time.
        assert_eq!(
            s.clock().remaining(Color::White, T(100)),
            Duration::from_secs(15 * 60 + 10)
        );
        assert_eq!(
            s.clock().remaining(Color::Black, T(100)),
            Duration::from_secs(15 * 60 - 4 + 10)
        );
        assert_eq!(s.note(T(101)), Some(Note::GameResumed));
        assert_eq!(persisted(&effects), [Some(2)]);
        assert!(s.interrupted_offer().is_none());

        // It goes on: White's move, the engine's search.
        let effects = s.on_board(&codes(&board_after(&s, "g1f3")), T(2_000));
        assert!(search_id(&effects) > 0);
    }

    /// The engine's move still to be made, already made on the board when it is switched on:
    /// it is played.
    #[test]
    fn the_engines_move_kept_is_played_from_the_board() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000)));
        let e5 = mv(s.game().current(), "e7e5");
        s.on_engine_move(id, e5, T(5_000));
        let kept = s.interrupted().expect("a game in progress");
        let after = board_after(&s, "e7e5");

        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept);
        s.on_board(&codes(&after), T(100));
        assert_eq!(s.game().ply_count(), 2);
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.clock().running(), Some(Color::White));
    }

    /// Switched on again with another board: no game starts, even from the starting position,
    /// until the player chooses; taken up, its corrections show at once and the clock waits.
    #[test]
    fn an_interrupted_game_not_on_the_board_waits_for_the_player() {
        let kept = kept_game();
        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept);
        let effects = s.on_board(&codes(&Board::new()), T(100));
        assert!(work(effects).is_empty());
        assert_eq!(s.phase(), Phase::WaitingForStart);
        assert!(s.interrupted_offer().is_some());

        let effects = s.resume_interrupted(T(1_000));
        assert_eq!(persisted(&effects), [Some(2)]);
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(s.corrections().is_some());
        assert_eq!(s.clock().running(), None);

        let mut right = Board::new();
        for (from, to) in [(Square::E2, Square::E4), (Square::E7, Square::E5)] {
            let pawn = right.remove_piece_at(from).expect("a pawn");
            right.set_piece_at(to, pawn);
        }
        s.on_board(&codes(&right), T(2_000));
        assert!(s.corrections().is_none());
        assert_eq!(s.clock().running(), Some(Color::White));
    }

    /// Left: it is no longer kept, and the starting position on the board starts a game.
    #[test]
    fn a_forgotten_interrupted_game_lets_the_board_start_one() {
        let kept = kept_game();
        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept);
        s.on_board(&codes(&Board::new()), T(100));
        let effects = s.forget_interrupted(T(1_000));
        assert_eq!(persisted(&effects), [None]);
        assert!(s.interrupted_offer().is_none());
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.game().ply_count(), 0);
    }

    /// A new game started from the menu while the interrupted game is offered replaces it.
    #[test]
    fn a_new_game_replaces_the_interrupted_one() {
        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept_game());
        s.on_board(&codes(&Board::new()), T(100));
        let effects = s.new_game(Color::White, T(1_000));
        assert_eq!(persisted(&effects), [None]);
        assert!(s.interrupted_offer().is_none());
        assert_eq!(s.game().ply_count(), 0);
    }

    /// Online, the server's clock runs: the loss is only said.
    #[test]
    fn online_the_clock_runs_while_the_board_is_lost() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        s.start_remote(
            Chess::default(),
            &[],
            Color::White,
            TimeControl::fischer(10, 5),
            T(100),
        );
        assert_eq!(s.clock().running(), Some(Color::White));
        let effects = s.on_board_lost(T(1_000));
        assert!(announced(&effects).iter().any(|a| a == "BoardLost"));
        assert_eq!(s.clock().running(), Some(Color::White));
        let effects = s.on_board(&codes(&board_after(&s, "e2e4")), T(5_000));
        let e4 = mv(&Chess::default(), "e2e4");
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::SendMove(m) if *m == e4))
        );
    }

    #[test]
    fn setting_back_an_earlier_position_takes_back() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let after_e4 = board_after(&s, "e2e4");
        let id = search_id(&s.on_board(&codes(&after_e4), T(10)));
        s.on_engine_move(id, mv(s.game().current(), "e7e5"), T(20));
        let after_e5 = s.expected_board();
        s.on_board(&codes(&after_e5), T(30));
        let after_nf3 = board_after(&s, "g1f3");
        s.on_board(&codes(&after_nf3), T(40));
        assert_eq!(s.game().ply_count(), 3);

        // Back to the position after 1.e4 e5: the human is to move again.
        let effects = s.on_board(&codes(&after_e5), T(50));
        assert!(matches!(work(effects).as_slice(), [Effect::CancelSearch]));
        assert_eq!((s.phase(), s.game().ply_count()), (Phase::HumanToMove, 2));
        assert_eq!(s.note(T(60)), Some(Note::TakenBack(1)));
    }

    #[test]
    fn the_undo_command_waits_for_the_board() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let after_e4 = board_after(&s, "e2e4");
        s.on_board(&codes(&after_e4), T(10));
        let effects = s.undo(T(20));
        assert!(matches!(work(effects).as_slice(), [Effect::CancelSearch]));
        assert_eq!(s.game().ply_count(), 0);
        assert!(s.corrections().is_some(), "the board still shows e4");
        // The board shows e4 again: that is not a move until the board has been set back.
        s.on_board(&codes(&after_e4), T(30));
        assert_eq!(s.game().ply_count(), 0);
        s.on_board(&codes(&Board::new()), T(40));
        assert!(s.corrections().is_none());
        assert_eq!(s.phase(), Phase::HumanToMove);
    }

    /// The engine thinking too long: its flag ends the game.
    #[test]
    fn the_flag_ends_the_game() {
        let settings = Settings {
            cadence: Cadence::Game(TimeControl::fischer(1, 0)),
            ..Settings::default()
        };
        let mut s = Session::new(settings);
        s.on_board(&codes(&Board::new()), T(0));
        s.on_board(&codes(&board_after(&s, "e2e4")), T(1_000));
        let effects = s.on_tick(T(62_000));
        assert_eq!(
            s.phase(),
            Phase::Over(GameEnd::Timeout {
                loser: Color::Black
            })
        );
        assert_eq!(finished(&effects).len(), 1);
    }

    /// A game made ready runs no clock: left 20 minutes, no time is used and no flag falls,
    /// nothing is to be saved. The first move starts the other side's clock, its own credited
    /// with the increment.
    #[test]
    fn a_game_ready_waits_for_its_first_move() {
        let minute = |m: u64| T(m * 60_000);
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.clock().running(), None);
        assert!(work(s.on_tick(minute(20))).is_empty(), "no flag");
        assert_eq!(s.phase(), Phase::HumanToMove);
        for color in [Color::White, Color::Black] {
            assert_eq!(
                s.clock().remaining(color, minute(20)),
                Duration::from_mins(15)
            );
        }
        assert!(s.game_in_progress().is_none(), "nothing to save");
        assert!(s.interrupted().is_none(), "nothing to keep");

        s.on_board(&codes(&board_after(&s, "e2e4")), minute(20));
        assert_eq!(s.clock().running(), Some(Color::Black));
        assert_eq!(
            s.clock().remaining(Color::White, minute(21)),
            Duration::from_secs(15 * 60 + 10)
        );
        assert_eq!(
            s.clock().remaining(Color::Black, minute(21)),
            Duration::from_mins(14)
        );
    }

    /// The engine playing White: its first move is made without its clock running; the
    /// player's runs once that move stands on the board.
    #[test]
    fn the_engine_playing_white_moves_first_on_no_clock() {
        let mut s = Session::new(Settings::default());
        let reversed = |b: &Board| codes_from_board(b, Orientation::BlackBottom);
        let id = search_id(&s.on_board(&reversed(&Board::new()), T(0)));
        assert_eq!(s.human(), Color::Black);
        assert_eq!(s.clock().running(), None);
        let e4 = mv(s.game().current(), "e2e4");
        s.on_engine_move(id, e4, T(30_000));
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
        assert_eq!(s.clock().running(), None);
        s.on_board(&reversed(&s.expected_board()), T(40_000));
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.clock().running(), Some(Color::Black));
        assert_eq!(
            s.clock().remaining(Color::White, T(50_000)),
            Duration::from_secs(15 * 60 + 10)
        );
        assert_eq!(
            s.clock().remaining(Color::Black, T(50_000)),
            Duration::from_secs(15 * 60 - 10)
        );
    }

    fn finished(effects: &[Effect]) -> Vec<&FinishedGame> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::GameFinished(f) => Some(f),
                _ => None,
            })
            .collect()
    }

    /// The human plays `human_move`; the engine answers `reply`, which is then set on the board.
    fn exchange(s: &mut Session, human_move: &str, reply: &str, t: u64) -> Vec<Effect> {
        let effects = s.on_board(&codes(&board_after(s, human_move)), T(t));
        let id = search_id(&effects);
        let m = mv(s.game().current(), reply);
        s.on_engine_move(id, m, T(t + 1));
        s.on_board(&codes(&s.expected_board()), T(t + 2))
    }

    fn announced(effects: &[Effect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Announce(Announcement::Moved(p)) => Some(format!("moved {}", p.san)),
                Effect::Announce(Announcement::EngineMove(p)) => Some(format!("engine {}", p.san)),
                Effect::Announce(a) => Some(format!("{a:?}")),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn events_are_announced() {
        let mut s = Session::new(Settings::default());
        assert_eq!(
            announced(&s.on_board(&codes(&Board::new()), T(0))),
            ["NewGame"]
        );
        let effects = s.on_board(&codes(&board_after(&s, "f2f3")), T(10));
        assert_eq!(announced(&effects), ["moved f3"]);
        let id = search_id(&effects[..1]);
        let reply = mv(s.game().current(), "e7e5");
        assert_eq!(
            announced(&s.on_engine_move(id, reply, T(20))),
            ["engine e5"]
        );
        let effects = s.on_board(&codes(&s.expected_board()), T(30));
        assert_eq!(announced(&effects), ["moved e5"]);

        let mut wrong = s.game().current().board().clone();
        let knight = wrong.remove_piece_at(Square::B1).expect("knight");
        wrong.set_piece_at(Square::D5, knight);
        assert!(announced(&s.on_board(&codes(&wrong), T(40))).is_empty());
        assert_eq!(announced(&s.on_tick(T(3000))), ["BoardWrong"]);
        let fixed = s.game().current().board().clone();
        assert_eq!(
            announced(&s.on_board(&codes(&fixed), T(3100))),
            ["BoardFixed"]
        );

        let effects = s.on_board(&codes(&board_after(&s, "g2g4")), T(3200));
        let id = search_id(&effects[..1]);
        let mate = mv(s.game().current(), "d8h4");
        assert_eq!(
            announced(&s.on_engine_move(id, mate, T(3300))),
            ["engine Qh4#"]
        );
        let effects = s.on_board(&codes(&s.expected_board()), T(3400));
        assert_eq!(
            announced(&effects),
            ["moved Qh4#", "GameOver(Checkmate { winner: Black })"]
        );
    }

    #[test]
    fn a_position_set_up_on_the_board_starts_a_game() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        exchange(&mut s, "e2e4", "e7e5", 10);
        assert!(work(s.suspend(T(20))).is_empty());
        assert_eq!(s.clock().running(), None);

        // While setting up, nothing is a move or an error, not even the start position.
        let endgame: Chess = "8/8/4k3/8/8/4K3/4P3/8 b - - 0 1"
            .parse::<shakmaty::fen::Fen>()
            .expect("fen")
            .into_position(shakmaty::CastlingMode::Standard)
            .expect("legal");
        assert!(work(s.on_board(&codes(&Board::new()), T(30))).is_empty());
        assert!(work(s.on_board(&codes(endgame.board()), T(40))).is_empty());
        s.on_tick(T(9000));
        assert!(s.corrections().is_none());

        // Black to move and the player has White: the engine starts at once.
        let effects = s.new_game_from(endgame.clone(), Orientation::WhiteBottom, T(9100));
        search_id(&effects);
        assert!(
            finished(&effects).len() == 1,
            "the game in progress is saved"
        );
        assert_eq!(s.game().ply_count(), 0);
        assert_eq!(s.phase(), Phase::EngineThinking);
        assert!(
            s.corrections().is_none(),
            "the board already shows the position"
        );

        // Setting up the start position afterwards starts a normal game.
        s.on_board(&codes(&Board::new()), T(9200));
        assert_eq!(s.game().positions()[0].board(), &Board::new());
    }

    #[test]
    fn leaving_the_setup_resumes_the_game() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let id = search_id(&s.on_board(&codes(&board_after(&s, "e2e4")), T(10)));
        assert!(matches!(
            work(s.suspend(T(20))).as_slice(),
            [Effect::CancelSearch]
        ));
        let effects = s.resume(T(30));
        assert!(
            search_id(&effects) > id,
            "a new search replaces the cancelled one"
        );
        assert_eq!(s.phase(), Phase::EngineThinking);
    }

    #[test]
    fn games_are_saved_when_they_end_or_are_left() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        assert!(
            finished(&s.new_game(Color::White, T(10))).is_empty(),
            "no move, nothing to save"
        );
        s.on_board(&codes(&Board::new()), T(20));
        exchange(&mut s, "d2d4", "d7d5", 30);
        assert!(s.game_in_progress().is_some_and(|g| g.end.is_none()));

        // Left for a new game: saved unfinished.
        let effects = s.on_board(&codes(&Board::new()), T(40));
        let left = finished(&effects);
        assert_eq!(left.len(), 1);
        assert_eq!((left[0].game.ply_count(), left[0].end), (2, None));
        let first_id = left[0].id;

        // Fool's mate: saved once, with its result, under a new id.
        exchange(&mut s, "f2f3", "e7e5", 50);
        let effects = exchange(&mut s, "g2g4", "d8h4", 60);
        let lost = finished(&effects);
        assert_eq!(lost.len(), 1);
        assert_eq!(
            lost[0].end,
            Some(GameEnd::Checkmate {
                winner: Color::Black
            })
        );
        assert_ne!(lost[0].id, first_id);
        assert!(s.game_in_progress().is_none(), "already reported");

        // Starting again after a finished game saves nothing more.
        assert!(finished(&s.on_board(&codes(&Board::new()), T(70))).is_empty());
    }

    fn ucis(moves: &str) -> Vec<UciMove> {
        moves
            .split_whitespace()
            .map(|m| m.parse().expect("uci"))
            .collect()
    }

    #[test]
    fn plays_an_online_game_as_black() {
        let mut s = Session::new(Settings::default());
        // The board stands in the start position, White facing the player.
        s.on_board(&codes(&Board::new()), T(0));
        let control = TimeControl::fischer(10, 5);
        let effects = s.start_remote(Chess::default(), &[], Color::Black, control, T(100));
        assert!(work(effects).is_empty(), "no search online");
        assert!(s.remote());
        assert_eq!(
            (s.phase(), s.human()),
            (Phase::EngineThinking, Color::Black)
        );
        // White facing the player reads the start position best: that orientation is kept.
        assert_eq!(s.orientation(), Orientation::WhiteBottom);

        // The start position on the board does not start a local game.
        assert!(work(s.on_board(&codes(&Board::new()), T(200))).is_empty());
        assert!(s.remote());

        // White's move from the server, to be played on the board.
        assert!(work(s.on_remote_moves(&ucis("e2e4"), T(300))).is_empty());
        let e4 = mv(s.game().current(), "e2e4");
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
        assert_eq!(s.clock().running(), Some(Color::Black));
        // Another move does not count for it.
        assert!(work(s.on_board(&codes(&board_after(&s, "d2d4")), T(400))).is_empty());
        assert_eq!(s.phase(), Phase::EngineMoveToPlay(e4));
        s.on_board(&codes(&board_after(&s, "e2e4")), T(500));
        assert_eq!(s.phase(), Phase::HumanToMove);

        // The player's move goes to the server; its echo changes nothing.
        let effects = work(s.on_board(&codes(&board_after(&s, "c7c5")), T(1000)));
        let c5 = s.game().moves()[1];
        assert!(matches!(effects[..], [Effect::SendMove(m)] if m == c5));
        assert_eq!(s.phase(), Phase::EngineThinking);
        assert!(work(s.on_remote_moves(&ucis("e2e4"), T(1100))).is_empty());
        assert!(work(s.on_remote_moves(&ucis("e2e4 c7c5"), T(1200))).is_empty());
        assert_eq!(s.game().ply_count(), 2);

        // The server's clocks, never a flag of our own.
        s.on_remote_clock(Duration::from_secs(590), Duration::from_secs(3), T(1200));
        assert_eq!(
            s.clock().remaining(Color::Black, T(1200)),
            Duration::from_secs(3)
        );
        assert!(work(s.on_tick(T(60_000))).is_empty());
        assert!(!matches!(s.phase(), Phase::Over(_)));

        // A takeback on the board is not allowed online.
        assert!(work(s.on_board(&codes(&Board::new()), T(61_000))).is_empty());
        assert_eq!(s.game().ply_count(), 2);

        // The server ends it.
        let end = GameEnd::Resignation {
            loser: Color::White,
        };
        let effects = work(s.on_remote_end(end, T(62_000)));
        assert!(matches!(&effects[..], [Effect::GameFinished(f)] if f.end == Some(end)));
        assert_eq!(s.phase(), Phase::Over(end));
        assert!(work(s.on_remote_end(GameEnd::Draw, T(63_000))).is_empty());

        // Afterwards the start position starts a local game.
        let effects = s.on_board(&codes(&Board::new()), T(64_000));
        assert!(!s.remote());
        assert!(work(effects).is_empty());
        assert_eq!(s.phase(), Phase::HumanToMove);
    }

    #[test]
    fn an_online_game_follows_the_server_history() {
        let mut s = Session::new(Settings::default());
        let mut board = Board::new();
        s.on_board(&codes(&board), T(0));
        // A game resumed after two moves: the board must show them before moves count.
        let control = TimeControl::fischer(15, 10);
        s.start_remote(
            Chess::default(),
            &ucis("e2e4 e7e5"),
            Color::White,
            control,
            T(10),
        );
        assert_eq!(s.game().ply_count(), 2);
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert!(
            s.corrections().is_some(),
            "the board shows the start position"
        );
        for (from, to) in [(Square::E2, Square::E4), (Square::E7, Square::E5)] {
            let piece = board.remove_piece_at(from).expect("pawn");
            board.set_piece_at(to, piece);
        }
        s.on_board(&codes(&board), T(20));
        assert!(s.corrections().is_none());

        // The server took a move back: its history wins, and the board must follow.
        s.on_remote_moves(&ucis("e2e4"), T(30));
        assert_eq!(s.game().ply_count(), 1);
        assert_eq!(s.phase(), Phase::EngineThinking);
        assert!(s.corrections().is_some());
    }

    /// 1. e4 e5 2. Nf3 Nc6, recorded.
    fn recorded() -> Game {
        let mut game = Game::new();
        for uci in ["e2e4", "e7e5", "g1f3", "b8c6"] {
            let m = mv(game.current(), uci);
            assert!(game.play(m));
        }
        game
    }

    /// The board after the recorded game's first `plies` moves.
    fn recorded_board(plies: usize) -> Board {
        recorded().positions()[plies].board().clone()
    }

    fn to_play(s: &Session) -> Option<String> {
        match s.phase() {
            Phase::EngineMoveToPlay(m) => Some(UciMove::from_standard(m).to_string()),
            _ => None,
        }
    }

    /// Each move of both sides is shown, played on the board and said; no engine, no clock, and
    /// nothing kept nor saved, at the last move nor when a new game replaces it.
    #[test]
    fn a_recorded_game_is_replayed_on_the_board() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let effects = s.start_replay(&recorded(), 0, Color::White, T(10));
        assert!(s.replaying() && s.corrections().is_none());
        assert_eq!(to_play(&s).as_deref(), Some("e2e4"));
        assert_eq!(announced(&effects), ["engine e4"]);
        for (plies, next) in [
            (1, Some("e7e5")),
            (2, Some("g1f3")),
            (3, Some("b8c6")),
            (4, None),
        ] {
            let effects = s.on_board(&codes(&recorded_board(plies)), T(1000 * plies as u64));
            assert_eq!(s.game().ply_count(), plies);
            assert_eq!(to_play(&s).as_deref(), next);
            assert!(work(effects).is_empty(), "nothing to search, keep or save");
            assert_eq!(s.clock().running(), None);
        }
        assert_eq!(s.phase(), Phase::Replayed);
        assert!(s.game_in_progress().is_none() && s.interrupted().is_none());
        // The starting position set up: a new game, nothing saved of the replay.
        let effects = s.on_board(&codes(&Board::new()), T(9000));
        assert!(!s.replaying() && finished(&effects).is_empty());
        assert_eq!((s.phase(), s.game().ply_count()), (Phase::HumanToMove, 0));
    }

    /// Going back on the board goes back in the game, to its beginning too; another move is
    /// wrong, never played.
    #[test]
    fn a_replay_goes_back_and_refuses_other_moves() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&recorded_board(2)), T(0));
        s.start_replay(&recorded(), 2, Color::White, T(10));
        assert_eq!(to_play(&s).as_deref(), Some("g1f3"));
        s.on_board(&codes(&recorded_board(1)), T(1000));
        assert_eq!(to_play(&s).as_deref(), Some("e7e5"));
        s.on_board(&codes(&recorded_board(0)), T(2000));
        assert!(s.replaying());
        assert_eq!(to_play(&s).as_deref(), Some("e2e4"));

        let mut other = Chess::default();
        other.play_unchecked(mv(&other.clone(), "d2d4"));
        s.on_board(&codes(other.board()), T(3000));
        s.on_tick(T(6000));
        assert_eq!(s.game().ply_count(), 0);
        assert!(s.corrections().is_some_and(|c| !c.is_empty()));
        s.on_board(&codes(&recorded_board(1)), T(7000));
        assert_eq!(s.game().ply_count(), 1);
        assert!(s.corrections().is_none());
    }

    /// From a later move, the position is set up first, its move said only then; the pieces at
    /// the start, touched and put back, start no game.
    #[test]
    fn a_replay_from_a_later_move_waits_for_its_position() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let effects = s.start_replay(&recorded(), 3, Color::White, T(10));
        assert!(s.to_set_up() && s.corrections().is_some());
        assert!(!announced(&effects).iter().any(|a| a.starts_with("engine")));
        let mut lifted = Board::new();
        lifted.discard_piece_at(Square::E2);
        s.on_board(&codes(&lifted), T(100));
        s.on_board(&codes(&Board::new()), T(200));
        assert!(s.replaying() && s.to_set_up());
        let effects = s.on_board(&codes(&recorded_board(3)), T(300));
        assert!(!s.to_set_up() && s.corrections().is_none());
        assert!(announced(&effects).contains(&"engine Nc6".to_string()));
    }

    /// The board turned round: the same game, seen from Black's side.
    #[test]
    fn a_replay_follows_a_board_turned_round() {
        let turned = |b: &Board| board::codes_from_board(b, Orientation::BlackBottom);
        let mut s = Session::new(Settings::default());
        s.start_replay(&recorded(), 0, Color::White, T(0));
        s.on_board(&turned(&Board::new()), T(10));
        assert!(s.replaying());
        assert_eq!(s.human(), Color::Black);
        s.on_board(&turned(&recorded_board(1)), T(1000));
        assert_eq!(to_play(&s).as_deref(), Some("e7e5"));
        // The player takes over Black, the side facing them.
        s.take_over(Mode::Normal, T(2000));
        assert_eq!((s.human(), s.phase()), (Color::Black, Phase::HumanToMove));
    }

    /// Taken over: a game against the engine from there, with its history and new clocks, saved
    /// once it has a move of its own.
    #[test]
    fn a_replay_is_taken_over() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&recorded_board(1)), T(0));
        s.start_replay(&recorded(), 1, Color::White, T(10));
        let id = s.game_id();
        let effects = s.take_over(Mode::Normal, T(1000));
        assert!(!s.replaying() && s.game_id() != id);
        let history = effects.iter().find_map(|e| match e {
            Effect::Search { history, .. } => Some(history.len()),
            _ => None,
        });
        assert_eq!(history, Some(2), "the engine plays Black, knowing 1. e4");
        assert_eq!(s.clock().running(), Some(Color::Black));
        assert!(s.game_in_progress().is_none(), "no move of its own yet");
        let reply = mv(s.game().current(), "c7c5");
        s.on_engine_move(search_id(&effects), reply, T(2000));
        s.on_board(&codes(&board_after(&s, "c7c5")), T(3000));
        assert_eq!(s.phase(), Phase::HumanToMove);
        assert_eq!(s.game_in_progress().map(|g| g.game.ply_count()), Some(2));
    }

    /// A recorded position analysed at once, whatever the board shows; followed once the board
    /// shows it; never saved without a move of its own.
    #[test]
    fn a_recorded_position_is_analysed_without_its_pieces() {
        let mut s = Session::new(Settings::default());
        s.on_board(&codes(&Board::new()), T(0));
        let effects = s.analyse_from(&recorded(), 3, Color::White, T(10));
        assert!(effects.iter().any(
            |e| matches!(e, Effect::Analyze { position, .. } if position.board() == &recorded_board(3))
        ));
        s.on_tick(T(60_000));
        assert!(s.corrections().is_none(), "the board is not wrong");
        assert!(s.watching() && s.game_in_progress().is_none());
        s.on_board(&codes(&recorded_board(3)), T(61_000));
        s.on_board(&codes(&recorded_board(4)), T(62_000));
        assert_eq!(s.game().ply_count(), 4, "followed from there");
        let effects = s.leave(Mode::Normal, T(63_000));
        assert_eq!(finished(&effects).len(), 1, "a move of its own: saved");

        let mut s = Session::new(Settings::default());
        s.analyse_from(&recorded(), 3, Color::White, T(0));
        assert!(finished(&s.leave(Mode::Normal, T(10))).is_empty());
    }
}
