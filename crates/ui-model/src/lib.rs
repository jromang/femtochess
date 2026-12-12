//! What the screens show, computed from the play session.
//!
//! Front-ends (the touch GUI, the "Pico" front-end, the simulator) draw a [`View`] and send
//! [`Command`]s; they hold no game logic.

use std::time::Duration;

use femtochess_core::movedetect::Correction;
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, File, Move, Piece, Position, Rank, Role, Square};

pub mod text;

/// What the player asks for from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    NewGame { human: Color },
    Undo,
}

/// Applies a command to the session.
pub fn apply(session: &mut Session, command: Command, now: Duration) -> Vec<Effect> {
    match command {
        Command::NewGame { human } => session.new_game(human, now),
        Command::Undo => session.undo(now),
    }
}

/// The screen to show.
#[derive(Clone, Debug, PartialEq)]
pub enum View {
    SetUp(SetUpView),
    Game(GameView),
    EngineMove(EngineMoveView),
    FixBoard(FixView),
}

/// Waiting for the starting position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetUpView {
    pub title: String,
    pub hint: String,
}

/// One player's line: name, detail, clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerLine {
    pub name: String,
    pub detail: String,
    pub clock: String,
    pub running: bool,
}

/// The glance view during a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameView {
    pub opponent: PlayerLine,
    pub you: PlayerLine,
    /// Above the move: who played it.
    pub caption: String,
    /// The last move, large, in figurine notation.
    pub headline: String,
    /// Below the move: news, thinking, result.
    pub detail: String,
    pub game_over: bool,
}

/// The engine's move, to be played on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineMoveView {
    pub title: String,
    pub status: String,
    pub san: String,
    pub from_to: String,
    pub spoken: String,
    pub board: BoardView,
}

/// The board does not match the game.
#[derive(Clone, Debug, PartialEq)]
pub struct FixView {
    pub title: String,
    pub status: String,
    pub corrections: Vec<CorrectionLine>,
    pub board: BoardView,
}

/// One change to make on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorrectionLine {
    pub verb: String,
    pub target: String,
}

/// A board drawn from the player's side: `squares` holds 64 squares, top-left first.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardView {
    pub squares: Vec<SquareView>,
    /// From and to, in square units from the top-left corner (centres at .5).
    pub arrow: Option<((f32, f32), (f32, f32))>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquareView {
    pub col: u8,
    pub row: u8,
    pub dark: bool,
    pub piece: Option<PieceView>,
    pub mark: Mark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceView {
    pub white: bool,
    /// The filled figure (♚…♟).
    pub solid: char,
    /// The outline drawn over a white piece (♔…♙).
    pub outline: Option<char>,
    /// A piece that should be there and is not.
    pub ghost: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    None,
    /// The last move.
    Last,
    /// The squares of the move to play.
    Target,
    /// A square to fix.
    Wrong,
}

/// The view for the session's state at `now`; `opponent` is the engine's name.
pub fn view(session: &Session, opponent: &str, now: Duration) -> View {
    if session.phase() == Phase::WaitingForStart {
        return View::SetUp(SetUpView {
            title: text::SET_UP_TITLE.into(),
            hint: text::SET_UP_HINT.into(),
        });
    }
    if let Some(corrections) = session.corrections() {
        return View::FixBoard(fix_view(session, corrections));
    }
    match session.phase() {
        Phase::EngineMoveToPlay(m) => View::EngineMove(engine_move_view(session, m, opponent)),
        _ => View::Game(game_view(session, opponent, now)),
    }
}

fn game_view(session: &Session, opponent: &str, now: Duration) -> GameView {
    let human = session.human();
    let clock = session.clock();
    let game = session.game();
    let (caption, headline) = match (game.last_san(), game.last_move_number()) {
        (Some(san), Some(number)) => {
            let mover = !game.current().turn();
            let who = if mover == human { text::YOU } else { opponent };
            (text::played(who, number), figurine(&san.to_string(), mover))
        }
        _ => {
            let colour = match human {
                Color::White => text::YOU_PLAY_WHITE,
                Color::Black => text::YOU_PLAY_BLACK,
            };
            let pawn = figure(Piece {
                color: human,
                role: Role::Pawn,
            });
            (colour.to_string(), pawn.to_string())
        }
    };
    let detail = match session.phase() {
        Phase::Over(end) => text::game_end(end, human),
        _ => match session.note(now) {
            Some(note) => text::note(note),
            None if session.phase() == Phase::EngineThinking => text::thinking(opponent),
            None => String::new(),
        },
    };
    GameView {
        opponent: PlayerLine {
            name: opponent.to_string(),
            detail: String::new(),
            clock: format_clock(clock.remaining(!human, now)),
            running: clock.running() == Some(!human),
        },
        you: PlayerLine {
            name: text::YOU.to_string(),
            detail: if session.phase() == Phase::HumanToMove {
                text::TO_MOVE.to_string()
            } else {
                String::new()
            },
            clock: format_clock(clock.remaining(human, now)),
            running: clock.running() == Some(human),
        },
        caption,
        headline,
        detail,
        game_over: matches!(session.phase(), Phase::Over(_)),
    }
}

fn engine_move_view(session: &Session, m: Move, opponent: &str) -> EngineMoveView {
    let current = session.game().current();
    let mover = current.turn();
    let uci = UciMove::from_standard(m).to_string();
    let (from, to) = (squares_of(&uci).0, squares_of(&uci).1);
    let marks: Vec<(Square, Mark)> = [from, to]
        .into_iter()
        .flatten()
        .map(|s| (s, Mark::Target))
        .collect();
    let arrow = from.zip(to);
    EngineMoveView {
        title: text::plays(opponent),
        status: text::CLOCKS_PAUSED.to_string(),
        san: figurine(&SanPlus::from_move(current.clone(), m).to_string(), mover),
        from_to: format!(
            "{} → {}",
            uci.get(0..2).unwrap_or(""),
            uci.get(2..4).unwrap_or("")
        ),
        spoken: text::spoken(current, m),
        board: board_view(current.board(), session.human(), &marks, &[], arrow),
    }
}

fn fix_view(session: &Session, corrections: &[Correction]) -> FixView {
    let mut marks = Vec::new();
    let mut ghosts = Vec::new();
    let mut lines = Vec::new();
    for correction in corrections {
        match *correction {
            Correction::Put { square, piece } => {
                marks.push((square, Mark::Wrong));
                ghosts.push((square, piece));
                lines.push(CorrectionLine {
                    verb: text::PUT.to_string(),
                    target: format!("{}{square}", figure(piece)),
                });
            }
            Correction::Clear { square } => {
                marks.push((square, Mark::Wrong));
                lines.push(CorrectionLine {
                    verb: text::CLEAR.to_string(),
                    target: square.to_string(),
                });
            }
        }
    }
    let empty = Board::empty();
    let actual = session.actual_board().unwrap_or(&empty);
    FixView {
        title: text::FIX_THE_BOARD.to_string(),
        status: if session.clock().running().is_none() {
            text::CLOCKS_PAUSED.to_string()
        } else {
            String::new()
        },
        corrections: lines,
        board: board_view(actual, session.human(), &marks, &ghosts, None),
    }
}

fn squares_of(uci: &str) -> (Option<Square>, Option<Square>) {
    let square =
        |range: std::ops::Range<usize>| uci.get(range).and_then(|s| s.parse::<Square>().ok());
    (square(0..2), square(2..4))
}

/// A board seen from `human`'s side.
fn board_view(
    board: &Board,
    human: Color,
    marks: &[(Square, Mark)],
    ghosts: &[(Square, Piece)],
    arrow: Option<(Square, Square)>,
) -> BoardView {
    let mut squares = Vec::with_capacity(64);
    for row in 0..8u8 {
        for col in 0..8u8 {
            let square = square_at(col, row, human);
            let ghost = ghosts.iter().find(|(s, _)| *s == square).map(|&(_, p)| p);
            let piece = match ghost {
                Some(p) => Some(piece_view(p, true)),
                None => board.piece_at(square).map(|p| piece_view(p, false)),
            };
            let mark = marks
                .iter()
                .find(|(s, _)| *s == square)
                .map_or(Mark::None, |&(_, m)| m);
            squares.push(SquareView {
                col,
                row,
                dark: (square.file().to_u32() + square.rank().to_u32()).is_multiple_of(2),
                piece,
                mark,
            });
        }
    }
    let centre = |square: Square| {
        let (col, row) = cell_of(square, human);
        (f32::from(col) + 0.5, f32::from(row) + 0.5)
    };
    BoardView {
        squares,
        arrow: arrow.map(|(from, to)| (centre(from), centre(to))),
    }
}

fn square_at(col: u8, row: u8, human: Color) -> Square {
    let (file, rank) = match human {
        Color::White => (u32::from(col), 7 - u32::from(row)),
        Color::Black => (7 - u32::from(col), u32::from(row)),
    };
    Square::from_coords(File::new(file), Rank::new(rank))
}

fn cell_of(square: Square, human: Color) -> (u8, u8) {
    let (file, rank) = (square.file().to_u32() as u8, square.rank().to_u32() as u8);
    match human {
        Color::White => (file, 7 - rank),
        Color::Black => (7 - file, rank),
    }
}

fn piece_view(piece: Piece, ghost: bool) -> PieceView {
    let white = piece.color == Color::White;
    PieceView {
        white,
        solid: solid_figure(piece.role),
        outline: white.then(|| outline_figure(piece.role)),
        ghost,
    }
}

fn solid_figure(role: Role) -> char {
    match role {
        Role::King => '♚',
        Role::Queen => '♛',
        Role::Rook => '♜',
        Role::Bishop => '♝',
        Role::Knight => '♞',
        Role::Pawn => '♟',
    }
}

fn outline_figure(role: Role) -> char {
    match role {
        Role::King => '♔',
        Role::Queen => '♕',
        Role::Rook => '♖',
        Role::Bishop => '♗',
        Role::Knight => '♘',
        Role::Pawn => '♙',
    }
}

/// The figure of a piece in text: outline for White, filled for Black.
fn figure(piece: Piece) -> char {
    match piece.color {
        Color::White => outline_figure(piece.role),
        Color::Black => solid_figure(piece.role),
    }
}

/// SAN with figurines for the pieces of `mover` ("Nf3" → "♘f3").
pub fn figurine(san: &str, mover: Color) -> String {
    san.chars()
        .map(|c| match Role::from_char(c.to_ascii_lowercase()) {
            Some(role) if c.is_ascii_uppercase() && role != Role::Pawn => {
                figure(Piece { color: mover, role })
            }
            _ => c,
        })
        .collect()
}

/// A clock: "14:32", or "1:02:03" from one hour. Seconds round up, so that "0:00" means the
/// time is out.
pub fn format_clock(left: Duration) -> String {
    let s = left.as_millis().div_ceil(1000);
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::session::Settings;

    #[test]
    fn figurines_and_clocks() {
        assert_eq!(figurine("Nf3", Color::White), "♘f3");
        assert_eq!(figurine("exd8=Q+", Color::Black), "exd8=♛+");
        assert_eq!(figurine("O-O", Color::White), "O-O");
        assert_eq!(format_clock(Duration::from_secs(872)), "14:32");
        assert_eq!(format_clock(Duration::from_secs(3723)), "1:02:03");
    }

    #[test]
    fn screens_follow_the_session() {
        let mut s = Session::new(Settings::default());
        let t = Duration::from_millis;
        assert!(matches!(view(&s, "Maia", t(0)), View::SetUp(_)));

        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        let View::Game(g) = view(&s, "Maia", t(10)) else {
            panic!("game view")
        };
        assert_eq!(
            (g.you.detail.as_str(), g.you.clock.as_str(), g.you.running),
            ("to move", "15:00", true)
        );

        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(5000));
        let Some(Effect::Search { id, position, .. }) = effects.first() else {
            panic!("search")
        };
        let reply = "g8f6"
            .parse::<UciMove>()
            .expect("uci")
            .to_move(position)
            .expect("legal");
        s.on_engine_move(*id, reply, t(6000));

        let View::EngineMove(e) = view(&s, "Maia", t(6000)) else {
            panic!("engine move view")
        };
        assert_eq!(
            (e.san.as_str(), e.from_to.as_str(), e.spoken.as_str()),
            ("♞f6", "g8 → f6", "Knight f6")
        );
        assert_eq!(e.board.arrow, Some(((6.5, 0.5), (5.5, 2.5))));
        let g8 = &e.board.squares[6];
        assert_eq!(
            (g8.mark, g8.piece.map(|p| p.solid)),
            (Mark::Target, Some('♞'))
        );
    }
}
