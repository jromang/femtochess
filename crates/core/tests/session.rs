//! What always holds of a session, whatever a player, the board, the engine, the server and the
//! screens do, in any order. The events are drawn at random; a sequence that breaks a rule is
//! shortened to the few that matter. Add it to [`FOUND`] with its correction.
//! `PROPTEST_CASES=100000` looks further than an ordinary run.

use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::commands::Mode;
use femtochess_core::game::{Game, GameEnd};
use femtochess_core::session::{Aids, Effect, Failure, Phase, Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Chess, Color, Move, Position, Square};
use proptest::prelude::*;

/// Something that happens to a session. The numbers choose among what is possible then: the move
/// of a list, by its rank modulo its length.
#[derive(Clone, Debug)]
enum Event {
    /// The board shows what the session expects.
    BoardAsExpected,
    /// The board shows the starting position.
    BoardAtStart,
    /// A legal move is made on the board, from the game's position.
    BoardMove(usize),
    /// A piece is lifted from what the session expects.
    BoardLift(usize),
    /// The board shows an earlier position of the game.
    BoardEarlier(usize),
    BoardLost,
    /// The engine answers the last search asked for, with a legal move.
    Answer(usize),
    /// It answers a search that is no longer the last.
    LateAnswer(usize),
    GivesUp,
    /// The engine has taken up the game.
    TakenUp,
    EngineReplaced,
    Fails,
    AskAgain,
    Tick,
    NewGame(Color),
    NewGameFrom(usize),
    Undo,
    Hint,
    MoveNow,
    SwitchSides,
    SwitchBack,
    SetMode(Mode),
    SetCadence(Cadence),
    Leave(Mode),
    Suspend,
    Resume,
    /// The game kept across a power cut, offered to a session just switched on.
    PowerCut,
    ResumeInterrupted,
    ForgetInterrupted,
    Replay(usize),
    TakeOver(Mode),
    AnalyseFrom(usize),
    PlayOn(Mode),
    Online(Color),
    ServerMove(usize),
    ServerClock(u16, u16),
    ServerEnd,
}

fn color() -> impl Strategy<Value = Color> {
    prop_oneof![Just(Color::White), Just(Color::Black)]
}

fn mode() -> impl Strategy<Value = Mode> {
    prop_oneof![
        3 => Just(Mode::Normal),
        1 => Just(Mode::Brain),
        1 => Just(Mode::Analysis),
        1 => Just(Mode::Kibitz),
        1 => Just(Mode::Observe),
        1 => Just(Mode::Ponder),
    ]
}

fn cadence() -> impl Strategy<Value = Cadence> {
    prop_oneof![
        Just(Cadence::Game(TimeControl::fischer(15, 10))),
        Just(Cadence::Game(TimeControl::fischer(1, 0))),
        Just(Cadence::tournament(40, 90, 30, 30)),
        Just(Cadence::MoveTime(Duration::from_secs(10))),
        Just(Cadence::Depth(10)),
    ]
}

fn event() -> impl Strategy<Value = Event> {
    // The ordinary course of a game comes most often, so that the rest happens in its midst.
    prop_oneof![
        12 => Just(Event::BoardAsExpected),
        10 => (0..40usize).prop_map(Event::BoardMove),
        10 => (0..40usize).prop_map(Event::Answer),
        4 => Just(Event::Tick),
        2 => Just(Event::BoardAtStart),
        2 => (0..32usize).prop_map(Event::BoardLift),
        2 => (1..5usize).prop_map(Event::BoardEarlier),
        2 => Just(Event::Undo),
        2 => mode().prop_map(Event::SetMode),
        2 => (0..40usize).prop_map(Event::ServerMove),
        1 => Just(Event::BoardLost),
        1 => (0..40usize).prop_map(Event::LateAnswer),
        1 => Just(Event::GivesUp),
        6 => Just(Event::TakenUp),
        1 => Just(Event::EngineReplaced),
        1 => Just(Event::Fails),
        1 => Just(Event::AskAgain),
        1 => color().prop_map(Event::NewGame),
        1 => (0..4usize).prop_map(Event::NewGameFrom),
        1 => Just(Event::Hint),
        1 => Just(Event::MoveNow),
        1 => Just(Event::SwitchSides),
        1 => Just(Event::SwitchBack),
        1 => cadence().prop_map(Event::SetCadence),
        1 => mode().prop_map(Event::Leave),
        1 => Just(Event::Suspend),
        1 => Just(Event::Resume),
        1 => Just(Event::PowerCut),
        1 => Just(Event::ResumeInterrupted),
        1 => Just(Event::ForgetInterrupted),
        1 => (0..5usize).prop_map(Event::Replay),
        1 => mode().prop_map(Event::TakeOver),
        1 => (0..5usize).prop_map(Event::AnalyseFrom),
        1 => mode().prop_map(Event::PlayOn),
        1 => color().prop_map(Event::Online),
        1 => (0..900u16, 0..900u16).prop_map(|(w, b)| Event::ServerClock(w, b)),
        1 => Just(Event::ServerEnd),
    ]
}

/// What the engine works on, as the effects told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Idle,
    Search(u64),
    TakeUp(u64),
    Analysis(u64),
    Ponder,
}

/// The session, and what the application around it would know.
struct World {
    session: Session,
    now: Duration,
    work: Work,
    /// The last search's id and position, and those of the one before.
    asked: Option<(u64, Chess)>,
    before: Option<(u64, Chess)>,
    last_id: u64,
    /// The last game reported over, and its end.
    over: Option<(u64, GameEnd)>,
    /// The moves of the game kept across a power cut.
    kept: Option<usize>,
}

fn nth(position: &Chess, n: usize) -> Option<Move> {
    let moves = position.legal_moves();
    moves.get(n % moves.len().max(1)).copied()
}

fn recorded() -> Game {
    let mut game = Game::new();
    for uci in ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"] {
        let uci: UciMove = uci.parse().expect("UCI");
        game.play(uci.to_move(game.current()).expect("legal"));
    }
    game
}

fn start(n: usize) -> Chess {
    let fen = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1",
        "4k3/7R/6R1/8/8/8/8/4K3 w - - 0 1",
        "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
    ][n % 4];
    femtochess_test_support::position(fen)
}

impl World {
    fn new() -> World {
        World {
            session: Session::new(Settings::default()),
            now: Duration::ZERO,
            work: Work::Idle,
            asked: None,
            before: None,
            last_id: 0,
            over: None,
            kept: None,
        }
    }

    fn show(&mut self, board: &Board) -> Vec<Effect> {
        let codes = codes_from_board(board, self.session.orientation());
        self.session.on_board(&codes, self.now)
    }

    /// What the board shows after an event on it.
    fn board(&self, event: &Event) -> Board {
        let s = &self.session;
        let mut board = s.expected_board();
        match *event {
            Event::BoardAtStart => board = Board::new(),
            Event::BoardMove(n) => {
                let mut after = s.game().current().clone();
                if let Some(m) = nth(&after, n) {
                    after.play_unchecked(m);
                    board = after.board().clone();
                }
            }
            Event::BoardLift(n) => {
                let squares: Vec<Square> = board.occupied().into_iter().collect();
                board.discard_piece_at(squares[n % squares.len()]);
            }
            Event::BoardEarlier(n) => {
                let positions = s.game().positions();
                board = positions[positions.len().saturating_sub(n + 1)]
                    .board()
                    .clone();
            }
            _ => {}
        }
        board
    }

    fn happen(&mut self, event: &Event) {
        // Enough for a wrong board to be told, and now and then for a flag to fall.
        self.now += Duration::from_millis(1500);
        let now = self.now;
        let current = self.session.game().current().clone();
        let s = &mut self.session;
        // An engine that answers has nothing more to do, whatever becomes of its answer.
        let answers = matches!(event, Event::Answer(_) | Event::GivesUp);
        if answers && self.asked.as_ref().map(|(id, _)| Work::Search(*id)) == Some(self.work) {
            self.work = Work::Idle;
        }
        let effects = match *event {
            Event::BoardAsExpected
            | Event::BoardAtStart
            | Event::BoardMove(_)
            | Event::BoardLift(_)
            | Event::BoardEarlier(_) => {
                let board = self.board(event);
                self.show(&board)
            }
            Event::BoardLost => s.on_board_lost(now),
            Event::Answer(n) => answer(s, self.asked.as_ref(), n, now),
            Event::LateAnswer(n) => answer(s, self.before.as_ref(), n, now),
            Event::GivesUp => match self.asked {
                Some((id, _)) => s.on_engine_gave_up(id, now),
                None => Vec::new(),
            },
            Event::Fails => fails(s, &mut self.work, now),
            Event::TakenUp => taken_up(s, &mut self.work, now),
            Event::EngineReplaced => {
                s.on_engine_replaced();
                Vec::new()
            }
            Event::AskAgain => s.ask_again(now),
            Event::Tick => {
                self.now += Duration::from_secs(20);
                s.on_tick(self.now)
            }
            Event::NewGame(color) => s.new_game(color, now),
            Event::NewGameFrom(n) => s.new_game_from(start(n), Orientation::WhiteBottom, now),
            Event::Undo => s.undo(now),
            Event::Hint => s.hint(),
            Event::MoveNow => s.move_now(),
            Event::SwitchSides => s.switch_sides(now),
            Event::SwitchBack => s.switch_back(now),
            Event::SetMode(mode) => s.set_mode(mode, now),
            Event::SetCadence(cadence) => {
                s.set_cadence(cadence);
                Vec::new()
            }
            Event::Leave(mode) => s.leave(mode, now),
            Event::Suspend => s.suspend(now),
            Event::Resume => s.resume(now),
            Event::PowerCut => {
                let kept = s.interrupted();
                let settings = s.settings().clone();
                *self = World {
                    now,
                    ..World::new()
                };
                self.session = Session::new(settings);
                if let Some(kept) = kept {
                    self.session.offer_interrupted(kept);
                }
                Vec::new()
            }
            Event::ResumeInterrupted => s.resume_interrupted(now),
            Event::ForgetInterrupted => s.forget_interrupted(now),
            Event::Replay(plies) => s.start_replay(&recorded(), plies, Color::White, now),
            Event::TakeOver(mode) => s.take_over(mode, now),
            Event::AnalyseFrom(plies) => s.analyse_from(&recorded(), plies, Color::White, now),
            Event::PlayOn(mode) => {
                let orientation = Orientation::WhiteBottom;
                s.play_on(&recorded(), Color::White, orientation, mode, now)
            }
            Event::Online(human) => {
                let control = TimeControl::fischer(10, 5);
                s.start_remote(Chess::default(), &[], human, control, now)
            }
            Event::ServerMove(n) => {
                let mut moves: Vec<UciMove> = s
                    .game()
                    .moves()
                    .iter()
                    .map(|&m| UciMove::from_standard(m))
                    .collect();
                moves.extend(nth(&current, n).map(UciMove::from_standard));
                s.on_remote_moves(&moves, now)
            }
            Event::ServerClock(white, black) => {
                let seconds = |s: u16| Duration::from_secs(s.into());
                s.on_remote_clock(seconds(white), seconds(black), now);
                Vec::new()
            }
            Event::ServerEnd => s.on_remote_end(GameEnd::Draw, now),
        };
        self.follow(&effects);
        if matches!(event, Event::NewGame(_) | Event::NewGameFrom(_)) {
            assert!(!self.session.suspended(), "a game started, and suspended");
        }
    }

    /// What the application does with the effects.
    fn follow(&mut self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::Search { id, position, .. } => {
                    assert!(*id > self.last_id, "an id used twice");
                    self.last_id = *id;
                    self.work = Work::Search(*id);
                    self.before = self.asked.replace((*id, position.clone()));
                }
                Effect::TakeUp { id, .. } => {
                    self.last_id = self.last_id.max(*id);
                    self.work = Work::TakeUp(*id);
                }
                Effect::Analyze { id, .. } => {
                    self.last_id = self.last_id.max(*id);
                    self.work = Work::Analysis(*id);
                }
                Effect::Ponder { id, .. } => {
                    self.last_id = self.last_id.max(*id);
                    self.work = Work::Ponder;
                }
                Effect::Hint { id, .. } => self.last_id = self.last_id.max(*id),
                Effect::CancelSearch
                    if matches!(self.work, Work::Search(_) | Work::TakeUp(_) | Work::Ponder) =>
                {
                    self.work = Work::Idle;
                }
                Effect::StopAnalysis if matches!(self.work, Work::Analysis(_)) => {
                    self.work = Work::Idle;
                }
                Effect::GameFinished(finished) => {
                    self.over = finished.end.map(|end| (finished.id, end)).or(self.over);
                }
                Effect::Persist(kept) => self.kept = kept.as_ref().map(|k| k.game.ply_count()),
                _ => {}
            }
        }
        // The last work asked for is on the game's position.
        let position = effects.iter().rev().find_map(|effect| match effect {
            Effect::Search { position, .. }
            | Effect::Analyze { position, .. }
            | Effect::Ponder { position, .. } => Some(position),
            Effect::TakeUp { history, .. } => history.last(),
            _ => None,
        });
        if self.work != Work::Idle
            && let Some(position) = position
        {
            assert_eq!(position, self.session.game().current(), "another position");
        }
    }

    /// The rules.
    fn check(&self) {
        let s = &self.session;
        let phase = s.phase();
        let engine = !s.remote() && !s.replaying();

        // The engine works on what the session waits for, and on nothing else.
        let waits = phase == Phase::EngineThinking && engine && !s.suspended() && !s.engine_lost();
        assert_eq!(
            matches!(self.work, Work::Search(_)) || s.taking_up(),
            waits,
            "a search the game waits for, or none: {:?}",
            self.work
        );
        // On the player's turn too, where nobody waits for it.
        if s.taking_up() {
            assert!(matches!(self.work, Work::TakeUp(_)), "{:?}", self.work);
        }
        if let Work::Analysis(id) = self.work {
            assert!(!s.remote(), "an engine analyses an online game");
            assert_eq!(Some(id), s.analysis_id(), "an analysis nobody reads");
        }
        if self.work == Work::Ponder {
            assert_eq!(phase, Phase::HumanToMove, "thinking on nobody's time");
        }
        if s.engine_lost() {
            assert_eq!(phase, Phase::EngineThinking);
        }

        // The game stands on its moves.
        if let Phase::Over(end) = phase {
            assert_eq!(
                self.over,
                Some((s.game_id(), end)),
                "an end nobody heard of"
            );
        }
        if s.interrupted_offer().is_none() {
            let now = s.interrupted().map(|k| k.game.ply_count());
            assert_eq!(self.kept, now, "a power cut would bring back another game");
        }
        if let Phase::EngineMoveToPlay(m) = phase {
            assert!(s.game().current().is_legal(m), "an illegal move to play");
        }
        if phase == Phase::HumanToMove && !s.watching() {
            assert_eq!(
                s.game().current().turn(),
                s.human(),
                "not the player's turn"
            );
        }
        assert_eq!(s.game().positions().len(), s.game().ply_count() + 1);

        // Time only passes, and for one side.
        let later = self.now + Duration::from_secs(7);
        for color in Color::ALL {
            let (left, then) = (
                s.clock().remaining(color, self.now),
                s.clock().remaining(color, later),
            );
            assert!(then <= left, "{color:?}'s clock runs backwards");
            if s.clock().running() != Some(color) {
                assert_eq!(then, left, "{color:?}'s clock runs unseen");
            }
        }
        // Online, the server's clock waits for nobody.
        let board_wrong = s.board_lost() || s.corrections().is_some();
        let stopped = matches!(
            phase,
            Phase::Over(_) | Phase::WaitingForStart | Phase::Replayed
        ) || ((s.suspended() || board_wrong) && !s.remote())
            || s.replaying()
            || s.taking_up()
            || s.engine_lost();
        if stopped {
            assert_eq!(s.clock().running(), None, "the clock runs in {phase:?}");
        }
    }
}

/// A cancelled search answers nobody.
fn fails(session: &mut Session, work: &mut Work, now: Duration) -> Vec<Effect> {
    if let Work::Search(id) | Work::TakeUp(id) = *work {
        session.on_engine_failed(id, Failure::NoAnswer, now);
        *work = Work::Idle;
    }
    Vec::new()
}

fn taken_up(session: &mut Session, work: &mut Work, now: Duration) -> Vec<Effect> {
    let Work::TakeUp(id) = *work else {
        return Vec::new();
    };
    *work = Work::Idle;
    session.on_game_taken_up(id, now)
}

fn answer(
    session: &mut Session,
    asked: Option<&(u64, Chess)>,
    n: usize,
    now: Duration,
) -> Vec<Effect> {
    asked
        .and_then(|(id, position)| Some((*id, nth(position, n)?)))
        .map(|(id, m)| session.on_engine_move(id, m, now))
        .unwrap_or_default()
}

/// Everything about a game that a new one must not inherit.
fn fresh(session: &Session, now: Duration) -> impl PartialEq + std::fmt::Debug + use<> {
    (
        (session.phase(), session.human(), session.game().ply_count()),
        (session.remote(), session.replaying(), session.suspended()),
        (
            session.hint_id(),
            session.engine_lost(),
            session.recorded_plies(),
        ),
        (
            session.switches().to_vec(),
            session.aids() == Aids::default(),
        ),
        Color::ALL.map(|color| session.clock().remaining(color, now)),
        (session.clock().running(), session.analysis_id()),
        session.facing(),
    )
}

/// Sequences that once broke a rule, and what went wrong.
const FOUND: &[(&str, &[Event])] = &[
    (
        "the engine went on analysing during an online game",
        &[
            Event::SetMode(Mode::Analysis),
            Event::BoardAsExpected,
            Event::Online(Color::White),
        ],
    ),
    (
        "an engine given up for lost could still answer, its clock no longer running",
        &[
            Event::BoardAsExpected,
            Event::BoardMove(0),
            Event::Fails,
            Event::Answer(0),
        ],
    ),
    (
        "a game started during a suspension stayed suspended",
        &[
            Event::BoardAsExpected,
            Event::Suspend,
            Event::NewGame(Color::White),
            Event::BoardAsExpected,
            Event::BoardMove(0),
        ],
    ),
    (
        "another mode chosen during a suspension started the engine and the clock",
        &[
            Event::AnalyseFrom(1),
            Event::Suspend,
            Event::SetMode(Mode::Normal),
        ],
    ),
    (
        "the clock of a finished game ran when the board was plugged in again",
        &[
            Event::PlayOn(Mode::Normal),
            Event::BoardLost,
            Event::GivesUp,
            Event::BoardAsExpected,
        ],
    ),
    (
        "the clock of an engine that had failed ran once the board was right",
        &[
            Event::PlayOn(Mode::Normal),
            Event::BoardAsExpected,
            Event::PlayOn(Mode::Normal),
            Event::Tick,
            Event::BoardAsExpected,
            Event::BoardMove(0),
            Event::Tick,
            Event::Fails,
            Event::BoardAsExpected,
        ],
    ),
    (
        "the clock ran while the player set the pieces back after a takeback",
        &[
            Event::PlayOn(Mode::Normal),
            Event::BoardAsExpected,
            Event::Undo,
        ],
    ),
    (
        "the same, the board being wrong already",
        &[
            Event::PlayOn(Mode::Normal),
            Event::BoardMove(0),
            Event::Undo,
        ],
    ),
    (
        "the engine takes up a game that goes on from the board, just after it was asked to ponder",
        &[
            Event::SetMode(Mode::Analysis),
            Event::BoardAsExpected,
            Event::BoardMove(0),
            Event::SetMode(Mode::Brain),
            Event::Undo,
            Event::Suspend,
            Event::Resume,
        ],
    ),
];

#[test]
fn what_was_found_stays_corrected() {
    for (what, events) in FOUND {
        eprintln!("{what}");
        let mut world = World::new();
        for event in *events {
            world.happen(event);
            world.check();
        }
    }
}

fn config() -> ProptestConfig {
    let usual = ProptestConfig::default();
    ProptestConfig {
        cases: usual.cases.max(2000),
        max_shrink_iters: 20_000,
        // `FOUND` keeps them, in words.
        failure_persistence: None,
        ..usual
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn the_rules_hold_whatever_happens(events in prop::collection::vec(event(), 1..60)) {
        let mut world = World::new();
        for event in &events {
            world.happen(event);
            world.check();
        }
    }

    /// A game started after any other is the same as the first of a session.
    #[test]
    fn a_new_game_keeps_nothing_from_the_last(
        events in prop::collection::vec(event(), 0..40),
        human in color(),
        online in any::<bool>(),
    ) {
        let begin = |world: &mut World| {
            let now = world.now;
            let s = &mut world.session;
            s.set_cadence(Settings::default().cadence);
            if online {
                s.start_remote(Chess::default(), &[], human, TimeControl::fischer(10, 5), now);
            } else {
                // Online, the mode does not change before the end.
                s.on_remote_end(GameEnd::Draw, now);
                s.set_mode(Mode::Normal, now);
                s.new_game(human, now);
            }
            fresh(s, now)
        };
        let mut used = World::new();
        for event in &events {
            used.happen(event);
        }
        let mut new = World::new();
        new.now = used.now;
        // The board of both shows the same: nothing yet that starts a game by itself.
        prop_assert_eq!(begin(&mut used), begin(&mut new));
    }
}
