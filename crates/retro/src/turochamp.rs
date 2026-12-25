//! Turochamp: the chess program Alan Turing and David Champernowne wrote on paper in 1948, and
//! Turing played by hand in 1952. A port of PyTuroChamp's reconstruction (mdoege/PyTuroChamp,
//! public domain) at its defaults, move for move: same evaluation, same search, same choice
//! between equal moves, and the reconstruction's quirks kept.
//!
//! - **Material** (searched): pawn 1, knight 3, bishop 3.5, rook 5, queen 10.
//! - **Search**: every move of the program, every reply, then captures only, while they are not
//!   "dead" (a capture that can be taken back, or a check), up to 7 plies.
//! - **Position** (one ply, for the program's side): mobility of the pieces (the square root of
//!   moves plus twice the captures), pieces defended, the king's exposure (a queen's mobility
//!   from its square, subtracted), pawns advanced and defended, castling, checks and mates.
//! - The move with the best material decides; position breaks the ties. Between equal moves the
//!   reconstruction keeps python-chess's order of legal moves, so this port sorts them the same
//!   way ([`python_order`]).

use femtochess_engines::{Engine, Limits, Score, SearchResult};
use shakmaty::zobrist::Zobrist64;
use shakmaty::{
    Bitboard, Board, Chess, Color, EnPassantMode, Move, MoveList, Position, Role, Square, attacks,
};

/// The program's name, for the screens and the PGN.
pub const NAME: &str = "Turochamp 1948";

/// Plies searched in full: the program's move (the reply is searched in full too).
const MAXPLIES: u32 = 1;
/// The deepest capture sequence searched.
const QPLIES: u32 = MAXPLIES + 6;

/// A mate, in the material value's units.
const MATE: f64 = 1000.0;

/// Turochamp as an [`Engine`].
#[derive(Debug)]
pub struct Turochamp {
    /// The side it played last: the reconstruction measures the position before its move from
    /// that side's point of view (Black when it starts, as in PyTuroChamp).
    last: Color,
}

impl Default for Turochamp {
    fn default() -> Self {
        Turochamp { last: Color::Black }
    }
}

impl Engine for Turochamp {
    fn name(&self) -> &str {
        NAME
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        _limits: &Limits,
    ) -> Option<SearchResult> {
        let (best, _, material) = choose(position, history, self.last)?;
        self.last = position.turn();
        let pm = if position.turn() == Color::White {
            1.0
        } else {
            -1.0
        };
        Some(SearchResult {
            best,
            ponder: None,
            score: Some(Score::Centipawns((100.0 * pm * material) as i32)),
        })
    }
}

/// The move Turochamp plays in `position` (`history`: the game's positions, the current one
/// last, for repetitions), with its value (positional plus material, as PyTuroChamp reports
/// it) and its material value alone. `last`: the side the program played before.
pub fn choose(position: &Chess, history: &[Chess], last: Color) -> Option<(Move, f64, f64)> {
    let compc = position.turn();
    let pm = if compc == Color::White { 1.0 } else { -1.0 };
    let lastpos = getpos(position, last);
    let castling_now = position.castles().has_color(compc);
    let mut search = Search {
        keys: history.iter().map(key).collect(),
    };
    if search.keys.last() != Some(&key(position)) {
        search.keys.push(key(position));
    }
    let mut scored: Vec<(Move, f64, f64)> = Vec::new();
    for m in python_order(position) {
        let castle = if m.is_castle() { pm } else { 0.0 };
        let after = position.clone().play_unchecked_owned(m);
        let mut p = getpos(&after, compc) - lastpos + castle;
        // Castling kept for later.
        if castling_now && after.castles().has_color(compc) {
            p += pm;
        }
        // The reconstruction counts the castlings of the side to move next: the opponent's.
        for reply in after.legal_moves() {
            if reply.is_castle() {
                p += pm;
            }
        }
        search.keys.push(key(&after));
        let t = match result(&after, &search.keys) {
            Some(value) => value,
            None if compc == Color::White => search.min(&after, None, 0, -1e6, 1e6),
            None => search.max(&after, None, 0, -1e6, 1e6),
        };
        search.keys.pop();
        scored.push((m, p, t));
    }
    // Python's stable sort, reversed for White: between equal moves, Black keeps the first
    // and White the last.
    scored.sort_by(|a, b| (a.1 + 1000.0 * a.2).total_cmp(&(b.1 + 1000.0 * b.2)));
    if compc == Color::White {
        scored.reverse();
    }
    scored.into_iter().next().map(|(m, p, t)| (m, p + t, t))
}

/// The legal moves in python-chess's order: pieces by square from h8 down, then castling, pawn
/// captures, pawn pushes, double pushes and en passant; in check, the king's moves first.
pub fn python_order(position: &Chess) -> MoveList {
    let in_check = position.is_check();
    let mut moves = position.legal_moves();
    let down = |sq: Square| 63 - u8::from(sq);
    let promotion = |role: Option<Role>| match role {
        Some(Role::Queen) | None => 0,
        Some(Role::Rook) => 1,
        Some(Role::Bishop) => 2,
        _ => 3,
    };
    moves.sort_by_key(|m| match *m {
        Move::Normal {
            role: Role::King,
            to,
            ..
        } if in_check => (0, down(to), 0, 0),
        Move::Normal {
            role: Role::Pawn,
            from,
            to,
            capture: Some(_),
            promotion: p,
        } => (3, down(from), down(to), promotion(p)),
        Move::Normal {
            role: Role::Pawn,
            from,
            to,
            promotion: p,
            ..
        } => {
            if u8::from(from).abs_diff(u8::from(to)) == 16 {
                (5, down(to), 0, 0)
            } else {
                (4, down(to), promotion(p), 0)
            }
        }
        Move::Normal { from, to, .. } => (1, down(from), down(to), 0),
        Move::Castle { rook, .. } => (2, down(rook), 0, 0),
        Move::EnPassant { from, .. } => (6, down(from), 0, 0),
        Move::Put { .. } => (7, 0, 0, 0),
    });
    moves
}

fn key(position: &Chess) -> u64 {
    position.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

/// The square root rounded to one decimal, as Python's `round(math.sqrt(x), 1)`.
fn rounded_sqrt(x: u32) -> f64 {
    format!("{:.1}", f64::from(x).sqrt())
        .parse()
        .unwrap_or_default()
}

/// Squares a piece reaches (empty) and enemy pieces it attacks, counted 1 and 2.
fn reach(board: &Board, targets: Bitboard, enemy: Color) -> u32 {
    targets
        .into_iter()
        .map(|sq| match board.piece_at(sq) {
            None => 1,
            Some(piece) if piece.color == enemy => 2,
            Some(_) => 0,
        })
        .sum()
}

/// The positional value for the side `compc` (positive: good for White, as the material).
fn getpos(position: &Chess, compc: Color) -> f64 {
    let board = position.board();
    let occupied = board.occupied();
    let playc = !compc;
    let legal = position.legal_moves();
    let mut ppv = 0.0;
    if legal.is_empty() && position.is_check() {
        ppv = if position.turn() == Color::White {
            -MATE
        } else {
            MATE
        };
    }
    // python-chess's piece map runs from h8 down to a1.
    for sq in occupied.into_iter().rev() {
        let Some(piece) = board.piece_at(sq) else {
            continue;
        };
        if piece.color != compc {
            continue;
        }
        if piece.role == Role::Pawn {
            let rank = i32::from(u8::from(sq.rank()));
            ppv += 0.2
                * f64::from(if compc == Color::White {
                    rank - 1
                } else {
                    6 - rank
                });
            let defended = board
                .attacks_to(sq, compc, occupied)
                .into_iter()
                .any(|at| board.role_at(at) != Some(Role::Pawn));
            if defended {
                ppv += 0.3;
            }
        } else {
            ppv += rounded_sqrt(reach(board, board.attacks_from(sq), playc));
            if piece.role != Role::Queen && piece.role != Role::King {
                let defenders = board.attacks_to(sq, compc, occupied).count();
                if defenders == 1 {
                    ppv += 1.0;
                }
                if defenders > 1 {
                    ppv += 1.5;
                }
            }
            if piece.role == Role::King {
                // The king's exposure: a queen's mobility from its square.
                ppv -= rounded_sqrt(reach(board, attacks::queen_attacks(sq, occupied), playc));
            }
        }
    }
    if position.is_check() {
        ppv += 0.5;
    }
    // Mates in one for the side to move.
    for m in legal {
        if position.clone().play_unchecked_owned(m).is_checkmate() {
            ppv += 1.0;
        }
    }
    if compc == Color::White { ppv } else { -ppv }
}

/// The material, White's minus Black's.
fn getval(position: &Chess) -> f64 {
    let board = position.board();
    let count = |role: Role, color: Color| (board.by_role(role) & board.by_color(color)).count();
    let diff = |role: Role| count(role, Color::White) as f64 - count(role, Color::Black) as f64;
    diff(Role::Pawn)
        + 3.0 * diff(Role::Knight)
        + 3.5 * diff(Role::Bishop)
        + 5.0 * diff(Role::Rook)
        + 10.0 * diff(Role::Queen)
}

/// python-chess's insufficient material for one side.
fn insufficient(board: &Board, color: Color) -> bool {
    let ours = board.by_color(color);
    if (ours & (board.pawns() | board.rooks() | board.queens())).any() {
        return false;
    }
    if (ours & board.knights()).any() {
        return ours.count() <= 2
            && !(board.by_color(!color) & !board.kings() & !board.queens()).any();
    }
    if (ours & board.bishops()).any() {
        let same_color = !(board.bishops() & Bitboard::DARK_SQUARES).any()
            || !(board.bishops() & Bitboard::LIGHT_SQUARES).any();
        return same_color && !board.pawns().any() && !board.knights().any();
    }
    true
}

/// The game's result as python-chess's `result(claim_draw=True)` gives it, as a value: a mate
/// ±1000 (White's point of view), a draw (stalemate, material, the 75 and 50 moves rules,
/// repetitions) 0, `None` while the game goes on. `keys`: the positions so far, the current one
/// last.
fn result(position: &Chess, keys: &[u64]) -> Option<f64> {
    let legal = position.legal_moves();
    if legal.is_empty() && position.is_check() {
        return Some(if position.turn() == Color::White {
            -MATE
        } else {
            MATE
        });
    }
    let board = position.board();
    let current = keys.last().copied().unwrap_or_else(|| key(position));
    let seen = |k: u64| keys.iter().filter(|&&x| x == k).count();
    let clock = position.halfmoves();
    if (insufficient(board, Color::White) && insufficient(board, Color::Black))
        || legal.is_empty()
        || clock >= 150
        || seen(current) >= 5
    {
        return Some(0.0);
    }
    // Claims: fifty moves, now or after a move that resets nothing; a threefold repetition,
    // now or after a move.
    if clock >= 100 {
        return Some(0.0);
    }
    if clock >= 99
        && legal.iter().any(|m| {
            !m.is_zeroing()
                && !position
                    .clone()
                    .play_unchecked_owned(*m)
                    .legal_moves()
                    .is_empty()
        })
    {
        return Some(0.0);
    }
    if seen(current) >= 3 {
        return Some(0.0);
    }
    for m in legal {
        if seen(key(&position.clone().play_unchecked_owned(m))) >= 2 {
            return Some(0.0);
        }
    }
    None
}

/// The material search below the program's move.
struct Search {
    /// The game's positions and the search's path, the current one last.
    keys: Vec<u64>,
}

impl Search {
    /// A move: an exchange that goes on, or a check, keeps the position alive.
    fn dead(
        &self,
        position: &Chess,
        previous: Option<(&Chess, Move)>,
        moves: usize,
        ply: u32,
    ) -> bool {
        if ply >= QPLIES || moves == 0 {
            return true;
        }
        if position.is_check() {
            return false;
        }
        let Some((before, last)) = previous else {
            return true;
        };
        let defended = last.is_capture()
            && before
                .board()
                .attacks_to(last.to(), !before.turn(), before.board().occupied())
                .any();
        !(defended || before.is_check())
    }

    fn max(
        &mut self,
        position: &Chess,
        previous: Option<(&Chess, Move)>,
        ply: u32,
        alpha: f64,
        beta: f64,
    ) -> f64 {
        self.node(position, previous, ply, alpha, beta, true)
    }

    fn min(
        &mut self,
        position: &Chess,
        previous: Option<(&Chess, Move)>,
        ply: u32,
        alpha: f64,
        beta: f64,
    ) -> f64 {
        self.node(position, previous, ply, alpha, beta, false)
    }

    /// PyTuroChamp's `searchmax` (`maximize`) or `searchmin`, fail-hard alpha-beta.
    fn node(
        &mut self,
        position: &Chess,
        previous: Option<(&Chess, Move)>,
        ply: u32,
        mut alpha: f64,
        mut beta: f64,
        maximize: bool,
    ) -> f64 {
        if ply < 2
            && position.is_check()
            && let Some(value) = result(position, &self.keys)
        {
            return value;
        }
        let moves = position.legal_moves();
        let quiescent = ply >= MAXPLIES;
        if quiescent && self.dead(position, previous, moves.len(), ply) {
            return getval(position);
        }
        let considered: Vec<Move> = moves
            .into_iter()
            .filter(|m| !quiescent || m.is_capture())
            .collect();
        if quiescent && considered.is_empty() {
            return getval(position);
        }
        for m in considered {
            let after = position.clone().play_unchecked_owned(m);
            self.keys.push(key(&after));
            let t = if maximize {
                self.min(&after, Some((position, m)), ply + 1, alpha, beta)
            } else {
                self.max(&after, Some((position, m)), ply + 1, alpha, beta)
            };
            self.keys.pop();
            if maximize {
                if t >= beta {
                    return beta;
                }
                if t > alpha {
                    alpha = t;
                }
            } else {
                if t <= alpha {
                    return alpha;
                }
                if t < beta {
                    beta = t;
                }
            }
        }
        if maximize { alpha } else { beta }
    }
}

trait PlayOwned {
    fn play_unchecked_owned(self, m: Move) -> Chess;
}

impl PlayOwned for Chess {
    fn play_unchecked_owned(mut self, m: Move) -> Chess {
        self.play_unchecked(m);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;
    use shakmaty::uci::UciMove;

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    #[test]
    fn rounds_square_roots_as_python() {
        let rounded: Vec<f64> = [0, 1, 2, 3, 8, 20, 27].map(rounded_sqrt).to_vec();
        assert_eq!(rounded, [0.0, 1.0, 1.4, 1.7, 2.8, 4.5, 5.2]);
    }

    #[test]
    fn orders_legal_moves_as_python_chess() {
        // From python-chess 1.11: list(chess.Board().legal_moves).
        let order: Vec<String> = python_order(&Chess::default())
            .iter()
            .map(|m| UciMove::from_standard(*m).to_string())
            .collect();
        assert_eq!(
            order.join(" "),
            "g1h3 g1f3 b1c3 b1a3 h2h3 g2g3 f2f3 e2e3 d2d3 c2c3 b2b3 a2a3 h2h4 g2g4 f2f4 e2e4 d2d4 c2c4 b2b4 a2a4"
        );
        // In check, the king's moves come first, then the blocks and captures.
        let order: Vec<String> = python_order(&position("4k3/8/8/8/8/1N6/3P1P2/q3K3 w - - 0 1"))
            .iter()
            .map(|m| UciMove::from_standard(*m).to_string())
            .collect();
        assert_eq!(order, ["e1e2", "b3c1", "b3a1"]);
    }
}
