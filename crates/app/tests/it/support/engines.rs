//! What the stand-ins for Maia and Gaia play and see.

use std::collections::VecDeque;

use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_engines::provisional::Provisional;
use femtochess_engines::{
    Analysis, Engine, EngineError, Limits, Line, Score, SearchResult, StopFlag,
};

/// The depth of what an engine sees at first sight, which holding it does not keep.
pub(crate) const FIRST_SIGHT: u32 = 5;

/// The move `uci` in `position`.
fn legal(position: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<UciMove>().ok()?.to_move(position).ok()
}

/// The provisional engine's moves, under another name.
pub(crate) struct Plain {
    name: &'static str,
    engine: Provisional,
}

impl Plain {
    pub(crate) fn gaia() -> Plain {
        Plain::named("Gaia")
    }

    fn named(name: &'static str) -> Plain {
        Plain {
            name,
            engine: Provisional::new(1),
        }
    }
}

impl Engine for Plain {
    fn name(&self) -> &str {
        self.name
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.engine.go(position, history, limits)
    }
}

/// A Maia whose players play 1. e4: 62.5 % of those rated 1600, 37.5 % of the others.
pub(crate) struct Human(Plain);

impl Human {
    pub(crate) fn maia() -> Human {
        Human(Plain::named("Maia"))
    }
}

impl Engine for Human {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.0.go(position, history, limits)
    }

    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        if rating != opponent || stop.is_stopped() {
            return None;
        }
        let share = if rating == 1600 { 0.625 } else { 0.375 };
        Some(vec![(legal(position, "e2e4")?, share)])
    }
}

/// A Maia with a policy: every legal move as likely.
pub(crate) struct Policied(Plain);

impl Policied {
    pub(crate) fn maia() -> Policied {
        Policied(Plain::named("Maia"))
    }
}

impl Engine for Policied {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.0.go(position, history, limits)
    }

    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        _rating: u32,
        _opponent: u32,
        _stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        let moves = position.legal_moves();
        let each = 1.0 / moves.len() as f32;
        Some(moves.iter().map(|&m| (m, each)).collect())
    }
}

/// A Maia that plays these moves, then the provisional engine's.
pub(crate) struct Scripted {
    moves: VecDeque<&'static str>,
    engine: Plain,
}

impl Scripted {
    pub(crate) fn maia(moves: &[&'static str]) -> Scripted {
        Scripted {
            moves: moves.iter().copied().collect(),
            engine: Plain::named("Maia"),
        }
    }
}

impl Engine for Scripted {
    fn name(&self) -> &str {
        self.engine.name()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        match self.moves.pop_front() {
            Some(uci) => Some(SearchResult {
                best: legal(position, uci).expect("a legal move in the script"),
                ponder: None,
                score: None,
            }),
            None => self.engine.go(position, history, limits),
        }
    }
}

/// A Maia whose computer answers only once `failures` searches have failed.
pub(crate) struct Failing {
    failures: usize,
    failed: bool,
    engine: Plain,
}

impl Failing {
    pub(crate) fn maia(failures: usize) -> Failing {
        Failing {
            failures,
            failed: false,
            engine: Plain::named("Maia"),
        }
    }
}

impl Engine for Failing {
    fn name(&self) -> &str {
        self.engine.name()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.failed = self.failures > 0;
        if self.failed {
            self.failures -= 1;
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn failure(&self) -> Option<EngineError> {
        self.failed.then(|| EngineError::Unreachable("cut".into()))
    }
}

/// The tutor's judge, in Gaia's place: before 1. g4 it sees three lines, e4, d4 and Nf3, at first
/// sight then deeper; after 1. g4, Black's e5 at +3.0; anywhere else, its first legal move at 0.
/// Its moves are the provisional engine's.
pub(crate) struct Seer(Plain);

impl Seer {
    pub(crate) fn gaia() -> Seer {
        Seer(Plain::gaia())
    }

    fn sees(position: &Chess) -> Vec<Line> {
        let line = |cp: i32, moves: &[&str]| {
            let mut at = position.clone();
            let moves = moves
                .iter()
                .map(|uci| {
                    let m = legal(&at, uci).expect("a legal line");
                    at.play_unchecked(m);
                    m
                })
                .collect();
            Line {
                score: Some(Score::Centipawns(cp)),
                moves,
            }
        };
        let start = Chess::default();
        let mut g4 = start.clone();
        g4.play_unchecked(legal(&start, "g2g4").expect("1. g4"));
        if *position == start {
            vec![
                line(30, &["e2e4", "e7e5"]),
                line(25, &["d2d4", "d7d5"]),
                line(20, &["g1f3", "g8f6"]),
            ]
        } else if *position == g4 {
            vec![line(300, &["e7e5", "f2f3"])]
        } else {
            vec![Line {
                score: Some(Score::Centipawns(0)),
                moves: vec![position.legal_moves()[0]],
            }]
        }
    }
}

impl Engine for Seer {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.0.go(position, history, limits)
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.analyze(position, history, limits, 1, report)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        for depth in [FIRST_SIGHT, 12, 14] {
            let mut seen = Seer::sees(position);
            seen.truncate(lines.max(1));
            report(Analysis { depth, lines: seen });
        }
        self.go(position, history, limits)
    }
}
