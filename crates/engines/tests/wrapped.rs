//! An engine in a box or behind an opening book is asked all that its wrapper is asked: what a wrapper
//! forgets to hand on would fall back on the trait's default, without a word.

use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use femtochess_engines::polyglot::{Book, WithBook};
use femtochess_engines::{Analysis, Engine, EngineError, Limits, SearchResult, StopFlag};
use shakmaty::{Chess, Color, Move, Position};

/// What the engine was asked, in order.
#[derive(Clone, Default)]
struct Asked(Arc<Mutex<Vec<&'static str>>>);

impl Asked {
    fn note(&self, what: &'static str) {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(what);
    }

    fn take(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// An engine with no default of its own.
struct Whole(Asked);

impl Engine for Whole {
    fn name(&self) -> &'static str {
        "whole"
    }

    fn set_option(&mut self, _: &str, _: &str) {
        self.0.note("option");
    }

    fn new_game(&mut self) {
        self.0.note("new game");
    }

    fn take_up(&mut self, _: &[Chess], _: Color, _: &Limits) -> Result<(), EngineError> {
        self.0.note("take up");
        Err(EngineError::other_game("another game"))
    }

    fn idle(&mut self) -> Option<Duration> {
        self.0.note("idle");
        Some(Duration::ZERO)
    }

    fn hurried_by(&mut self, _: &StopFlag) -> bool {
        self.0.note("hurry");
        true
    }

    fn go(&mut self, _: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
        self.0.note("go");
        None
    }

    fn failure(&self) -> Option<EngineError> {
        self.0.note("failure");
        Some(EngineError::no_search("no search"))
    }

    fn go_reporting(
        &mut self,
        _: &Chess,
        _: &[Chess],
        _: &Limits,
        _: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.0.note("go reporting");
        None
    }

    fn policy(
        &mut self,
        _: &Chess,
        _: &[Chess],
        _: u32,
        _: u32,
        _: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        self.0.note("policy");
        Some(Vec::new())
    }

    fn analyze(
        &mut self,
        _: &Chess,
        _: &[Chess],
        _: &Limits,
        _: usize,
        _: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.0.note("analyse");
        None
    }
}

/// Asks `engine` everything, and checks that the engine inside heard and answered it all.
fn hands_all_on(mut engine: impl Engine, asked: &Asked) {
    let start = Chess::default();
    let history = [start.clone()];
    let (limits, stop) = (Limits::default(), StopFlag::new());
    assert_eq!(engine.name(), "whole");
    engine.set_option("Level", "1");
    engine.new_game();
    let taken = engine.take_up(&history, Color::White, &limits);
    assert!(matches!(taken, Err(EngineError::OtherGame(_))));
    assert_eq!(engine.idle(), Some(Duration::ZERO));
    assert!(engine.hurried_by(&stop));
    assert!(engine.go(&start, &history, &limits).is_none());
    assert!(matches!(engine.failure(), Some(EngineError::NoSearch(_))));
    let reported = engine.go_reporting(&start, &history, &limits, &mut |_| {});
    assert!(reported.is_none());
    let policy = engine.policy(&start, &history, 1500, 1500, &stop);
    assert!(policy.is_some());
    let analysed = engine.analyze(&start, &history, &limits, 1, &mut |_| {});
    assert!(analysed.is_none());
    let all = [
        "option",
        "new game",
        "take up",
        "idle",
        "hurry",
        "go",
        "failure",
        "go reporting",
        "policy",
        "analyse",
    ];
    assert_eq!(asked.take(), all);
}

#[test]
fn a_box_hands_everything_on() {
    let asked = Asked::default();
    let boxed: Box<dyn Engine> = Box::new(Whole(asked.clone()));
    hands_all_on(boxed, &asked);
}

#[test]
fn a_book_without_a_move_hands_everything_on() {
    let asked = Asked::default();
    let empty = Arc::new(Mutex::new(None::<Book<Cursor<Vec<u8>>>>));
    hands_all_on(WithBook::shared(Whole(asked.clone()), empty, 1), &asked);
}

/// An engine that only searches.
struct Plain;

impl Engine for Plain {
    fn name(&self) -> &'static str {
        "plain"
    }

    fn go(&mut self, position: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
        Some(SearchResult {
            best: position.legal_moves()[0],
            ponder: None,
            score: None,
        })
    }
}

/// Its analysis is its search, told once; it has no policy, takes up any game, and never fails.
#[test]
fn an_engine_that_only_searches_answers_the_rest() {
    let start = Chess::default();
    let limits = Limits::default();
    let mut told = Vec::new();
    let found = Plain.analyze(&start, &[], &limits, 3, &mut |analysis| told.push(analysis));
    let best = found.expect("a move").best;
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].lines[0].moves, [best]);
    let reported = Plain.go_reporting(&start, &[], &limits, &mut |_| {});
    assert_eq!(reported.map(|found| found.best), Some(best));
    let policy = Plain.policy(&start, &[], 1500, 1500, &StopFlag::new());
    assert!(policy.is_none());
    assert!(Plain.take_up(&[start], Color::White, &limits).is_ok());
    assert!(Plain.idle().is_none() && Plain.failure().is_none());
}
