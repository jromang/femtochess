//! Moves to find on the physical board: a position to set up, the player's moves to find, the
//! opponent's replies to play for it. What is right, and what the opponent replies, is a
//! [`Script`]'s to say: a puzzle's solution ([`crate::puzzle`]), a repertoire's lines
//! ([`crate::repertoire`]).
//!
//! An [`Exercise`] is fed with the board and the time, as the session is; it answers with
//! [`News`].

use std::time::Duration;

use shakmaty::uci::UciMove;
use shakmaty::{Board, CastlingMode, Chess, Color, Move, Position, Square};

use crate::game::Game;
use crate::movedetect::{self, Correction, Detection};
use crate::session::PlayedMove;

/// How long another move than the right one must stand before it counts as wrong: a piece on its
/// way, or castling begun with the rook, is none.
const SETTLED: Duration = Duration::from_millis(1000);
/// How long a board that shows no move must last before its corrections are shown.
const MISPLACED: Duration = Duration::from_secs(2);

/// What a script does not know yet: the book's moves in this position are to be read, and told to
/// it ([`Exercise::told`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unread(pub Box<Chess>);

/// What an exercise asks for.
pub trait Script {
    /// The move to find in the game's position, the player to move.
    fn answer(&self, game: &Game) -> Option<Move>;

    /// Whether `m`, legal there, is one to accept.
    fn right(&self, game: &Game, m: Move) -> bool;

    /// The opponent's move in the game's position, after the player's last one or at the start;
    /// none when the exercise is over. Asked for each position until it is known: the move is then
    /// played.
    fn reply(&mut self, game: &Game) -> Result<Option<Move>, Unread>;
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The position is to be set up.
    SetUp,
    /// The player looks for the move.
    Find,
    /// Another move stands on the board: to take back.
    Wrong,
    /// The opponent's reply is not known yet: the script reads.
    Awaited,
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
    /// The script needs the book's moves in this position to go on.
    Unread(Chess),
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
    /// The exercise counts now: solved without help nor mistake, or failed. Not when the moves
    /// are shown.
    Scored(bool),
}

/// Moves being found.
#[derive(Clone, Debug)]
pub struct Exercise<S> {
    /// From its start, the moves played since.
    game: Game,
    player: Color,
    script: S,
    /// The player's moves are shown, to learn them: nothing counts.
    shown: bool,
    stage: Stage,
    help: Help,
    failed: bool,
    /// The player's moves found, and those among them that took help or a mistake.
    moves: usize,
    missed: usize,
    /// The move being looked for is one of those.
    missing: bool,
    /// The board seen last, and since when.
    seen: Option<(Board, Duration)>,
    /// The board has been wrong long enough: its corrections show.
    misplaced: bool,
}

impl<S: Script> Exercise<S> {
    /// From the game's position, to be set up; `player`'s moves are those to find, or, `shown`,
    /// to play as they are told.
    pub fn start(game: Game, player: Color, script: S, shown: bool) -> Exercise<S> {
        Exercise {
            game,
            player,
            script,
            shown,
            stage: Stage::SetUp,
            help: Exercise::<S>::first_help(shown),
            failed: false,
            moves: 0,
            missed: 0,
            missing: false,
            seen: None,
            misplaced: false,
        }
    }

    fn first_help(shown: bool) -> Help {
        if shown { Help::Move } else { Help::None }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// The moves so far, those before its start among them.
    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn player(&self) -> Color {
        self.player
    }

    pub fn script(&self) -> &S {
        &self.script
    }

    /// The player's moves are shown, to learn them.
    pub fn shown(&self) -> bool {
        self.shown
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// The player's moves found so far, and those that took help or a mistake.
    pub fn score(&self) -> (usize, usize) {
        (self.moves, self.missed)
    }

    pub fn help(&self) -> Help {
        self.help
    }

    /// The move to find, while the player looks for it.
    pub fn answer(&self) -> Option<Move> {
        match self.stage {
            Stage::Find | Stage::Wrong => self.script.answer(&self.game),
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

    /// The squares the board's lights show: those to correct, the reply to play, the help asked.
    pub fn lights(&self) -> Vec<Square> {
        if let Some(fixes) = self.corrections() {
            let square = |fix: &Correction| match *fix {
                Correction::Put { square, .. } | Correction::Clear { square } => square,
            };
            return fixes.iter().map(square).collect();
        }
        let both = |m: Move| from_to(m).map_or(Vec::new(), |(from, to)| vec![from, to]);
        match (self.stage, self.help, self.answer()) {
            (Stage::Reply(m), _, _) => both(m),
            (_, Help::Move, Some(m)) => both(m),
            (_, Help::Piece, Some(m)) => both(m).into_iter().take(1).collect(),
            _ => Vec::new(),
        }
    }

    /// Help with the move to find: its piece, then the move. The exercise counts as failed.
    pub fn hint(&mut self) -> Vec<News> {
        self.help_with(if self.help == Help::None {
            Help::Piece
        } else {
            Help::Move
        })
    }

    /// The move to find, to be played on the board. The exercise counts as failed.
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
        if self.shown {
            return None;
        }
        self.missing = true;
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
            (Stage::Find | Stage::Wrong, Detection::Move(m))
                if self.script.right(&self.game, m) =>
            {
                self.found_move(m)
            }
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
                let mut news = vec![News::Ready];
                if self.game.current().turn() == self.player {
                    self.stage = Stage::Find;
                } else {
                    news.extend(self.go_on());
                }
                news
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
            Stage::Find | Stage::Awaited | Stage::Solved => Vec::new(),
        }
    }

    fn found_move(&mut self, m: Move) -> Vec<News> {
        self.misplaced = false;
        self.help = Self::first_help(self.shown);
        self.moves += 1;
        self.missed += usize::from(std::mem::take(&mut self.missing));
        let played = PlayedMove::new(self.game.current(), m, false);
        self.game.play(m);
        let mut news = vec![News::Right(played)];
        news.extend(self.go_on());
        news
    }

    /// Tells the script what was read: the exercise goes on if it waited for it.
    pub fn told(&mut self, tell: impl FnOnce(&mut S)) -> Vec<News> {
        tell(&mut self.script);
        if self.stage == Stage::Awaited {
            self.go_on()
        } else {
            Vec::new()
        }
    }

    /// The opponent's turn: its move, or the end.
    fn go_on(&mut self) -> Vec<News> {
        match self.script.reply(&self.game) {
            Ok(None) => {}
            Ok(Some(m)) => {
                self.stage = Stage::Reply(m);
                return vec![News::Reply(PlayedMove::new(self.game.current(), m, true))];
            }
            Err(Unread(position)) => {
                self.stage = Stage::Awaited;
                return vec![News::Unread(*position)];
            }
        }
        self.stage = Stage::Solved;
        let mut news = vec![News::Solved];
        if !self.failed && !self.shown {
            news.push(News::Scored(true));
        }
        news
    }
}

/// A move's squares: a castling's are the king's.
pub fn from_to(m: Move) -> Option<(Square, Square)> {
    match m.to_uci(CastlingMode::Standard) {
        UciMove::Normal { from, to, .. } => Some((from, to)),
        _ => None,
    }
}
