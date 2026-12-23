//! A puzzle solved on the physical board (#100): its position set up, the player's moves
//! compared with the solution, the replies played for the opponent. And the player's progress,
//! kept on the card.
//!
//! [`Solver`] is fed with the board and the time, as the session is; it answers with [`News`].

use std::time::Duration;

use shakmaty::{Board, Chess, Move, Position};

use crate::game::Game;
use crate::movedetect::{self, Correction, Detection};
use crate::rating::{Outcome, Rating};
use crate::session::PlayedMove;

/// How long another move than the solution's must stand before it counts as wrong: a piece on its
/// way, or castling begun with the rook, is none.
const SETTLED: Duration = Duration::from_millis(1000);
/// How long a board that shows no move must last before its corrections are shown.
const MISPLACED: Duration = Duration::from_secs(2);
/// The deviation of the puzzles' ratings: those kept are sure (90 at most).
const PUZZLE_DEVIATION: f64 = 80.0;
/// The puzzles done last, which do not come again while there are others.
const RECENT: usize = 1000;

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The position is to be set up.
    SetUp,
    /// The player looks for the move.
    Find,
    /// Another move stands on the board: to take back.
    Wrong,
    /// The opponent's reply is to be played on the board.
    Reply(Move),
    Solved,
}

/// The help asked for the move to find.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Help {
    #[default]
    None,
    /// The piece that moves.
    Piece,
    /// The move itself.
    Move,
}

/// What happened.
#[derive(Clone, Debug)]
pub enum News {
    /// The position is set up.
    Ready,
    /// The player's move, the right one.
    Right(PlayedMove),
    Wrong,
    /// The board shows neither the position nor a move.
    Misplaced,
    /// The board is right again.
    Fixed,
    /// The opponent's reply, to play on the board.
    Reply(PlayedMove),
    /// The reply stands on the board.
    Replied,
    Solved,
    /// The puzzle counts now: solved without help nor mistake, or failed.
    Scored(bool),
}

/// A puzzle being solved.
#[derive(Clone, Debug)]
pub struct Solver {
    /// The opponent's first move, and those played since.
    game: Game,
    line: Vec<Move>,
    stage: Stage,
    help: Help,
    failed: bool,
    /// The board seen last, and since when.
    seen: Option<(Board, Duration)>,
    /// The board has been wrong long enough: its corrections show.
    misplaced: bool,
}

impl Solver {
    /// The puzzle that `line` solves from `start`: the opponent's move, then the solution. `None`
    /// when its moves are not legal, or it has none to find.
    pub fn new(start: Chess, line: Vec<Move>) -> Option<Solver> {
        let mut game = Game::from_position(start);
        if line.len() < 2 || !line.iter().all(|&m| game.play(m)) {
            return None;
        }
        game.undo(line.len() - 1);
        Some(Solver {
            game,
            line,
            stage: Stage::SetUp,
            help: Help::None,
            failed: false,
            seen: None,
            misplaced: false,
        })
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The puzzle's moves so far, the opponent's first one among them.
    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn help(&self) -> Help {
        self.help
    }

    /// The player's moves: those found, and all.
    pub fn found(&self) -> (usize, usize) {
        (self.game.ply_count() / 2, self.line.len() / 2)
    }

    /// The solution's next move, while the player looks for it.
    pub fn answer(&self) -> Option<Move> {
        match self.stage {
            Stage::Find | Stage::Wrong => self.line.get(self.game.ply_count()).copied(),
            _ => None,
        }
    }

    /// The board the player should have in front of them.
    pub fn expected(&self) -> Board {
        let mut position = self.game.current().clone();
        if let Stage::Reply(m) = self.stage {
            position.play_unchecked(m);
        }
        position.board().clone()
    }

    /// What to change on the board, when it is to be set up, a move taken back, or it is wrong.
    pub fn corrections(&self) -> Option<Vec<Correction>> {
        let shown = self.misplaced || matches!(self.stage, Stage::SetUp | Stage::Wrong);
        let empty = Board::empty();
        let seen = self.seen.as_ref().map_or(&empty, |(board, _)| board);
        shown.then(|| movedetect::corrections(&self.expected(), seen))
    }

    /// Help with the move to find: its piece, then the move. The puzzle counts as failed.
    pub fn hint(&mut self) -> Vec<News> {
        self.help_with(if self.help == Help::None {
            Help::Piece
        } else {
            Help::Move
        })
    }

    /// The move to find, to be played on the board. The puzzle counts as failed.
    pub fn solution(&mut self) -> Vec<News> {
        self.help_with(Help::Move)
    }

    fn help_with(&mut self, help: Help) -> Vec<News> {
        if self.answer().is_none() {
            return Vec::new();
        }
        self.help = help;
        self.fail().into_iter().collect()
    }

    fn fail(&mut self) -> Option<News> {
        (!std::mem::replace(&mut self.failed, true)).then_some(News::Scored(false))
    }

    /// The board shows `actual` at `now`: to call when it changes, and as time passes.
    pub fn follow(&mut self, actual: &Board, now: Duration) -> Vec<News> {
        let since = match &self.seen {
            Some((board, since)) if board == actual => *since,
            _ => {
                self.seen = Some((actual.clone(), now));
                now
            }
        };
        let stood = now.saturating_sub(since);
        if self.stage == Stage::Solved {
            return Vec::new();
        }
        if self.expected() == *actual {
            return self.as_expected();
        }
        // On the way to it, or to a move.
        let current = std::slice::from_ref(self.game.current());
        match (self.stage, movedetect::detect(current, actual)) {
            (Stage::Find | Stage::Wrong, Detection::Move(m)) if self.right(m) => self.found_move(m),
            (Stage::Find, Detection::Move(_)) => {
                if stood < SETTLED {
                    return Vec::new();
                }
                self.stage = Stage::Wrong;
                self.misplaced = false;
                let mut news = vec![News::Wrong];
                news.extend(self.fail());
                news
            }
            (Stage::Find | Stage::Reply(_), Detection::InProgress | Detection::Unchanged) => {
                let fixed = std::mem::take(&mut self.misplaced);
                fixed.then_some(News::Fixed).into_iter().collect()
            }
            (Stage::Find | Stage::Reply(_), _) if stood >= MISPLACED && !self.misplaced => {
                self.misplaced = true;
                vec![News::Misplaced]
            }
            _ => Vec::new(),
        }
    }

    /// The board shows what it should.
    fn as_expected(&mut self) -> Vec<News> {
        let misplaced = std::mem::take(&mut self.misplaced);
        match self.stage {
            Stage::SetUp => {
                self.stage = Stage::Find;
                vec![News::Ready]
            }
            Stage::Wrong => {
                self.stage = Stage::Find;
                vec![News::Fixed]
            }
            Stage::Reply(m) => {
                self.game.play(m);
                self.stage = Stage::Find;
                vec![News::Replied]
            }
            Stage::Find if misplaced => vec![News::Fixed],
            Stage::Find | Stage::Solved => Vec::new(),
        }
    }

    /// The solution's move, or any that mates.
    fn right(&self, m: Move) -> bool {
        let mut after = self.game.current().clone();
        after.play_unchecked(m);
        self.line.get(self.game.ply_count()) == Some(&m) || after.is_checkmate()
    }

    fn found_move(&mut self, m: Move) -> Vec<News> {
        self.misplaced = false;
        self.help = Help::None;
        let played = PlayedMove::new(self.game.current(), m, false);
        self.game.play(m);
        let mut news = vec![News::Right(played)];
        let over = self.game.current().is_checkmate();
        match self.line.get(self.game.ply_count()) {
            Some(&reply) if !over => {
                self.stage = Stage::Reply(reply);
                let reply = PlayedMove::new(self.game.current(), reply, true);
                news.push(News::Reply(reply));
            }
            _ => {
                self.stage = Stage::Solved;
                news.push(News::Solved);
                if !self.failed {
                    news.push(News::Scored(true));
                }
            }
        }
        news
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
        }
    }

    /// The rating of the puzzles to look for.
    pub fn wanted(&self) -> u16 {
        (self.rating.rating + self.level.points()).clamp(0.0, 3500.0) as u16
    }

    pub fn done(&self, id: &[u8]) -> bool {
        self.recent.iter().any(|r| r.as_bytes() == id)
    }

    /// The puzzle `id`, rated `rating`, was solved or failed.
    pub fn score(&mut self, id: &str, rating: u16, solved: bool) {
        self.rating = self.rating.after(&[Outcome {
            rating: f64::from(rating),
            deviation: PUZZLE_DEVIATION,
            score: f64::from(solved),
        }]);
        if solved {
            self.solved += 1;
            self.streak += 1;
        } else {
            self.failed += 1;
            self.streak = 0;
        }
        self.recent.retain(|r| r != id);
        self.recent.push(id.to_string());
        let old = self.recent.len().saturating_sub(RECENT);
        self.recent.drain(..old);
    }

    pub fn to_toml(&self) -> String {
        let mut t = toml::Table::new();
        t.insert("rating".into(), self.rating.rating.into());
        t.insert("deviation".into(), self.rating.deviation.into());
        t.insert("volatility".into(), self.rating.volatility.into());
        t.insert("solved".into(), i64::from(self.solved).into());
        t.insert("failed".into(), i64::from(self.failed).into());
        t.insert("streak".into(), i64::from(self.streak).into());
        if let Some(theme) = &self.theme {
            t.insert("theme".into(), theme.clone().into());
        }
        t.insert("level".into(), self.level.name().into());
        t.insert("few_pieces".into(), self.few.into());
        t.insert("recent".into(), self.recent.join(" ").into());
        t.to_string()
    }

    /// Reads [`Progress::to_toml`]'s text; what is missing or wrong is as at the beginning.
    pub fn from_toml(text: &str, guess: u32) -> Progress {
        let mut progress = Progress::new(guess);
        let Ok(t) = text.parse::<toml::Table>() else {
            return progress;
        };
        let number = |key: &str, low: f64, high: f64| {
            t.get(key)
                .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                .filter(|v| (low..=high).contains(v))
        };
        let count = |key: &str| {
            t.get(key)
                .and_then(toml::Value::as_integer)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(0)
        };
        let text = |key: &str| t.get(key).and_then(toml::Value::as_str);
        use crate::rating::{LOWEST, SUREST, UNKNOWN};
        if let (Some(rating), Some(deviation), Some(volatility)) = (
            number("rating", LOWEST, 4000.0),
            number("deviation", SUREST, UNKNOWN),
            number("volatility", 0.001, 1.0),
        ) {
            progress.rating = Rating {
                rating,
                deviation,
                volatility,
            };
        }
        progress.solved = count("solved");
        progress.failed = count("failed");
        progress.streak = count("streak");
        progress.theme = text("theme").map(str::to_string);
        progress.level = Level::ALL
            .into_iter()
            .find(|l| Some(l.name()) == text("level"))
            .unwrap_or_default();
        progress.few = t.get("few_pieces").and_then(toml::Value::as_bool) == Some(true);
        progress.recent = text("recent")
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::fen::Fen;
    use shakmaty::uci::UciMove;
    use shakmaty::{CastlingMode, Role, Square};

    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn solver(fen: &str, moves: &str) -> Option<Solver> {
        let start: Chess = fen
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal");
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
        assert!(p.done(b"00008") && p.done(b"0000D") && !p.done(b"0000H"));
        assert_eq!(Progress::from_toml(&p.to_toml(), 900), p);
        // The last ones only.
        for i in 0..1200 {
            p.score(&format!("{i:05}"), 1500, i % 2 == 0);
        }
        assert!(!p.done(b"00100") && p.done(b"00200") && p.done(b"01199"));
        // Something else in the file: as at the beginning.
        assert_eq!(Progress::from_toml("rating = 'x'", 900), Progress::new(900));
        assert_eq!(Progress::from_toml("no toml", 900), Progress::new(900));
        assert_eq!(
            Progress::from_toml("rating = nan\ndeviation = 60\nvolatility = 0.06", 900),
            Progress::new(900)
        );
    }

    const UNKNOWN_BEFORE: f64 = crate::rating::UNKNOWN;
}
