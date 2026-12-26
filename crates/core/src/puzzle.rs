//! A puzzle solved on the physical board (#100): its position set up, the player's moves
//! compared with the solution, the replies played for the opponent. And the player's progress,
//! kept on the card.
//!
//! The board is followed by an [`Exercise`], whose script is the puzzle's solution.

use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Move, Position};

use crate::exercise::{Exercise, Script, Unread};
use crate::game::Game;
use crate::personal::{Named, Problem, Record, by_name};
use crate::rating::{self, Outcome, Rating};

pub use crate::exercise::{Help, News, Stage};

/// The deviation of the puzzles' ratings: those kept are sure (90 at most).
const PUZZLE_DEVIATION: f64 = 80.0;
/// The puzzles done last, which do not come again while there are others.
const RECENT: usize = 1000;
const HISTORY: usize = 32;

/// A puzzle's moves: the opponent's first one, then the solution.
#[derive(Clone, Debug)]
pub struct Solution(Vec<Move>);

impl Script for Solution {
    fn answer(&self, game: &Game) -> Option<Move> {
        self.0.get(game.ply_count()).copied()
    }

    /// The solution's move, or any that mates.
    fn right(&self, game: &Game, m: Move) -> bool {
        let mut after = game.current().clone();
        after.play_unchecked(m);
        self.answer(game) == Some(m) || after.is_checkmate()
    }

    fn reply(&mut self, game: &Game) -> Result<Option<Move>, Unread> {
        Ok(self.answer(game).filter(|_| !game.current().is_checkmate()))
    }
}

/// A puzzle being solved.
pub type Solver = Exercise<Solution>;

impl Exercise<Solution> {
    /// The puzzle that `line` solves from `start`: the opponent's move, then the solution. `None`
    /// when its moves are not legal, or it has none to find.
    pub fn new(start: Chess, line: Vec<Move>) -> Option<Solver> {
        let mut game = Game::from_position(start);
        if line.len() < 2 || !line.iter().all(|&m| game.play(m)) {
            return None;
        }
        game.undo(line.len() - 1);
        let player = game.current().turn();
        Some(Exercise::start(game, player, Solution(line), false))
    }

    /// The player's moves: those found, and all.
    pub fn found(&self) -> (usize, usize) {
        (self.game().ply_count() / 2, self.script().0.len() / 2)
    }
}

/// Where the progress is kept on the card.
pub const PATH: &str = "config/puzzles.toml";

/// The level asked for, around the player's rating.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Easier,
    #[default]
    Mine,
    Harder,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Easier, Level::Mine, Level::Harder];

    /// The points added to the player's rating.
    fn points(self) -> f64 {
        match self {
            Level::Easier => -300.0,
            Level::Mine => 0.0,
            Level::Harder => 300.0,
        }
    }
}

impl Named for Level {
    const ALL: &'static [Level] = &Level::ALL;

    fn name(self) -> &'static str {
        match self {
            Level::Easier => "easier",
            Level::Mine => "mine",
            Level::Harder => "harder",
        }
    }
}

/// The player's puzzles: their rating, what they chose last, the puzzles done.
#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    pub rating: Rating,
    pub solved: u32,
    pub failed: u32,
    /// Solved since the last one failed.
    pub streak: u32,
    /// Lichess's name of the theme; none for all.
    pub theme: Option<String>,
    pub level: Level,
    /// Few pieces on the board only.
    pub few: bool,
    /// The ids of the last ones, the latest last.
    recent: Vec<String>,
    /// Ratings after the most recent attempts, oldest first.
    pub history: Vec<u16>,
}

impl Progress {
    /// Nothing done yet; `rating` a first guess.
    pub fn new(rating: u32) -> Progress {
        Progress {
            rating: Rating::guess(f64::from(rating)),
            solved: 0,
            failed: 0,
            streak: 0,
            theme: None,
            level: Level::Mine,
            few: false,
            recent: Vec::new(),
            history: Vec::new(),
        }
    }

    /// The rating of the puzzles to look for.
    pub fn wanted(&self) -> u16 {
        (self.rating.rating + self.level.points()).clamp(0.0, 3500.0) as u16
    }

    /// The ids of the last ones, the latest last.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// The puzzle `id`, rated `rating`, was solved or failed.
    pub fn score(&mut self, id: &str, rating: u16, solved: bool) {
        self.rating = self.rating.after(&[Outcome {
            rating: f64::from(rating),
            deviation: PUZZLE_DEVIATION,
            score: f64::from(solved),
        }]);
        self.history.push(self.rating.rating.round() as u16);
        if self.history.len() > HISTORY {
            self.history.remove(0);
        }
        if solved {
            self.solved = self.solved.saturating_add(1);
            self.streak = self.streak.saturating_add(1);
        } else {
            self.failed = self.failed.saturating_add(1);
            self.streak = 0;
        }
        self.recent.retain(|r| r != id);
        self.recent.push(id.to_string());
        let old = self.recent.len().saturating_sub(RECENT);
        self.recent.drain(..old);
    }

    pub fn to_toml(&self) -> String {
        File {
            rating: Some(self.rating.rating),
            deviation: Some(self.rating.deviation),
            volatility: Some(self.rating.volatility),
            solved: self.solved,
            failed: self.failed,
            streak: self.streak,
            theme: self.theme.clone(),
            level: self.level,
            few_pieces: self.few,
            recent: self.recent.join(" "),
            history: self.history.clone(),
        }
        .to_text()
    }

    /// Reads [`Progress::to_toml`]'s text, and the problems found; what is missing or wrong is as
    /// at the beginning.
    pub fn from_toml(text: &str, guess: u32) -> (Progress, Vec<Problem>) {
        let (file, problems) = File::from_text(text);
        let rating = match (file.rating, file.deviation, file.volatility) {
            (Some(rating), Some(deviation), Some(volatility)) => Rating {
                rating,
                deviation,
                volatility,
            },
            _ => Rating::guess(f64::from(guess)),
        };
        let mut history = file.history;
        history.drain(..history.len().saturating_sub(HISTORY));
        let progress = Progress {
            rating,
            solved: file.solved,
            failed: file.failed,
            streak: file.streak,
            theme: file.theme,
            level: file.level,
            few: file.few_pieces,
            recent: file.recent.split_whitespace().map(String::from).collect(),
            history,
        };
        (progress, problems)
    }
}

/// The file.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    #[serde(deserialize_with = "rating::points")]
    rating: Option<f64>,
    #[serde(deserialize_with = "rating::deviation")]
    deviation: Option<f64>,
    #[serde(deserialize_with = "rating::volatility")]
    volatility: Option<f64>,
    solved: u32,
    failed: u32,
    streak: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<String>,
    #[serde(with = "by_name")]
    level: Level,
    few_pieces: bool,
    /// The ids, separated by spaces.
    recent: String,
    #[serde(deserialize_with = "rating::rounded")]
    history: Vec<u16>,
}

impl Record for File {}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;
    use shakmaty::{Board, Role, Square};
    use std::time::Duration;

    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn solver(fen: &str, moves: &str) -> Option<Solver> {
        let start = femtochess_test_support::position(fen);
        let mut position = start.clone();
        let mut line = Vec::new();
        for uci in moves.split(' ') {
            let m = uci.parse::<UciMove>().expect("uci").to_move(&position);
            let m = m.expect("legal");
            position.play_unchecked(m);
            line.push(m);
        }
        Solver::new(start, line)
    }

    /// Lichess's puzzle 01243: 1. Qxb7+ Ke6 2. Qxe4+.
    fn fork() -> Solver {
        solver(
            "r7/pp1Qp1B1/8/3kb3/4q3/8/PP3PP1/5K2 b - - 4 34",
            "e5d6 d7b7 d5e6 b7e4",
        )
        .expect("a puzzle")
    }

    /// The board after a move from the solver's position.
    fn after(s: &Solver, uci: &str) -> Board {
        let mut position = s.game().current().clone();
        let m = uci.parse::<UciMove>().expect("uci").to_move(&position);
        position.play_unchecked(m.expect("legal"));
        position.board().clone()
    }

    fn names(news: &[News]) -> Vec<String> {
        news.iter()
            .map(|n| match n {
                News::Right(m) => format!("right {}", m.san),
                News::Reply(m) => format!("reply {}", m.san),
                News::Scored(solved) => format!("scored {solved}"),
                other => format!("{other:?}").to_lowercase(),
            })
            .collect()
    }

    fn show(s: &mut Solver, board: &Board, at: u64) -> Vec<String> {
        names(&s.follow(board, t(at)))
    }

    fn done(progress: &Progress, id: &str) -> bool {
        progress.recent().iter().any(|recent| recent == id)
    }

    #[test]
    fn solved_at_once() {
        let mut s = fork();
        assert_eq!(s.stage(), Stage::SetUp);
        assert!(show(&mut s, &Board::new(), 0).is_empty());
        assert!(s.corrections().is_some_and(|c| c.len() > 10));
        let position = s.expected();
        assert_eq!(show(&mut s, &position, 100), ["ready"]);
        assert_eq!(s.found(), (0, 2));
        let first = after(&s, "d7b7");
        assert_eq!(show(&mut s, &first, 5000), ["right Qxb7+", "reply Ke6"]);
        let reply = s.expected();
        assert_eq!(show(&mut s, &reply, 6000), ["replied"]);
        assert_eq!(s.found(), (1, 2));
        let last = after(&s, "b7e4");
        assert_eq!(
            show(&mut s, &last, 9000),
            ["right Qxe4+", "solved", "scored true"]
        );
        assert_eq!((s.stage(), s.failed()), (Stage::Solved, false));
        assert!(show(&mut s, &Board::new(), 9100).is_empty());
    }

    /// Another move counts once it stands a while, and once only; it is taken back, or the right
    /// one is played in its place.
    #[test]
    fn another_move() {
        let mut s = fork();
        let position = s.expected();
        show(&mut s, &position, 0);
        let wrong = after(&s, "d7d6");
        assert!(show(&mut s, &wrong, 1000).is_empty(), "just played");
        assert!(show(&mut s, &wrong, 1900).is_empty());
        assert_eq!(show(&mut s, &wrong, 2000), ["wrong", "scored false"]);
        assert_eq!(s.corrections().map(|c| c.len()), Some(2));
        assert_eq!(show(&mut s, &position, 3000), ["fixed"]);
        assert!(s.corrections().is_none());
        show(&mut s, &wrong, 4000);
        assert_eq!(show(&mut s, &wrong, 5000), ["wrong"], "counted once");
        let right = after(&s, "d7b7");
        assert_eq!(show(&mut s, &right, 6000), ["right Qxb7+", "reply Ke6"]);
        let reply = s.expected();
        show(&mut s, &reply, 7000);
        let last = after(&s, "b7e4");
        assert_eq!(show(&mut s, &last, 8000), ["right Qxe4+", "solved"]);
        assert!(s.failed());
    }

    /// A piece on its way over other squares, or lifted, is no move; pieces that show nothing are
    /// corrected after a while, without counting.
    #[test]
    fn a_hand_over_the_board() {
        let mut s = fork();
        let position = s.expected();
        show(&mut s, &position, 0);
        let passing = after(&s, "d7c7");
        show(&mut s, &passing, 1000);
        let right = after(&s, "d7b7");
        let mut lifted = position.clone();
        lifted.discard_piece_at(Square::D7);
        assert!(show(&mut s, &lifted, 1300).is_empty());
        assert!(show(&mut s, &lifted, 60_000).is_empty(), "thinking");
        let mut fallen = position.clone();
        fallen.discard_piece_at(Square::A7);
        fallen.set_piece_at(Square::H8, Role::Pawn.of(shakmaty::Color::Black));
        show(&mut s, &fallen, 61_000);
        assert_eq!(show(&mut s, &fallen, 63_000), ["misplaced"]);
        assert!(s.corrections().is_some());
        assert_eq!(show(&mut s, &position, 64_000), ["fixed"]);
        assert!(!s.failed());
        assert_eq!(show(&mut s, &right, 65_000), ["right Qxb7+", "reply Ke6"]);
        // The reply: anything else is corrected towards it.
        show(&mut s, &position, 66_000);
        assert_eq!(show(&mut s, &position, 68_000), ["misplaced"]);
        let reply = s.expected();
        assert_eq!(show(&mut s, &reply, 69_000), ["replied"]);
    }

    /// Any mate is right, and ends the puzzle.
    #[test]
    fn another_mate() {
        let mut s =
            solver("6k1/5ppp/8/8/8/8/r4PPP/R2Q2K1 b - - 0 1", "a2b2 a1a8").expect("a puzzle");
        let position = s.expected();
        show(&mut s, &position, 0);
        let mate = after(&s, "d1d8");
        assert_eq!(
            show(&mut s, &mate, 1000),
            ["right Qd8#", "solved", "scored true"]
        );
    }

    #[test]
    fn help_counts_as_failed() {
        let mut s = fork();
        assert!(s.hint().is_empty(), "nothing to find yet");
        let position = s.expected();
        show(&mut s, &position, 0);
        assert_eq!(names(&s.hint()), ["scored false"]);
        assert_eq!(s.help(), Help::Piece);
        assert!(s.hint().is_empty());
        assert_eq!(s.help(), Help::Move);
        let right = after(&s, "d7b7");
        show(&mut s, &right, 1000);
        assert_eq!(s.help(), Help::None, "for the next move, asked again");
        assert!(solver("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1", "e2e4").is_none());
    }

    #[test]
    fn progress_is_kept() {
        let mut p = Progress::new(1500);
        p.score("00008", 1500, true);
        assert!(p.rating.rating > 1550.0 && p.rating.deviation < UNKNOWN_BEFORE);
        p.score("0000D", 1600, true);
        assert_eq!((p.solved, p.streak), (2, 2));
        p.score("00008", 1400, false);
        assert_eq!((p.failed, p.streak), (1, 0));
        p.theme = Some("fork".into());
        p.level = Level::Harder;
        p.few = true;
        assert_eq!(p.wanted(), (p.rating.rating + 300.0) as u16);
        assert!(done(&p, "00008") && done(&p, "0000D") && !done(&p, "0000H"));
        assert_eq!(
            Progress::from_toml(&p.to_toml(), 900),
            (p.clone(), Vec::new())
        );
        // The last ones only.
        for i in 0..1200 {
            p.score(&format!("{i:05}"), 1500, i % 2 == 0);
        }
        assert!(!done(&p, "00100") && done(&p, "00200") && done(&p, "01199"));
        assert_eq!(p.history.len(), HISTORY);
        assert_eq!(p.history.last(), Some(&(p.rating.rating.round() as u16)));
        assert_eq!(
            Progress::from_toml(&p.to_toml(), 900),
            (p.clone(), Vec::new())
        );
        assert!(
            Progress::from_toml("solved = 100", 900)
                .0
                .history
                .is_empty()
        );
        // Something else in the file: as at the beginning.
        for odd in [
            "rating = 'x'",
            "no toml",
            "rating = nan\ndeviation = 60\nvolatility = 0.06",
        ] {
            let (read, problems) = Progress::from_toml(odd, 900);
            assert_eq!((read, problems.len()), (Progress::new(900), 1), "{odd}");
        }
        // Counts at their most stay there.
        let (mut full, _) = Progress::from_toml(
            "solved = 4294967295\nfailed = 4294967295\nstreak = 4294967295",
            900,
        );
        full.score("00008", 1500, true);
        assert_eq!((full.solved, full.streak), (u32::MAX, u32::MAX));
        full.score("00008", 1500, false);
        assert_eq!(full.failed, u32::MAX);
    }

    const UNKNOWN_BEFORE: f64 = crate::rating::UNKNOWN;
}
