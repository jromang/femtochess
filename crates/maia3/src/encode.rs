//! The network's inputs and outputs: square tokens and move indices.
//!
//! The network always sees the board from the side to move: a position with Black to move is
//! mirrored (ranks flipped, colours swapped), position by position in the history, as the
//! reference does.

use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

/// Piece planes per position: six roles for the side to move, six for the other side.
pub const PLANES: usize = 12;
/// Policy outputs: every from–to pair, then 8 × 8 × 4 promotions from rank 7 to rank 8.
pub const POLICY: usize = 64 * 64 + 256;
/// Number of squares, which are the network's tokens.
pub const SQUARES: usize = 64;

fn role_plane(role: Role) -> usize {
    match role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    }
}

/// Writes the tokens of a history window into `out` (`64 × 12·history`, square a1 first).
///
/// `window` holds positions oldest first, the current one last; only the last `history` count.
/// A short window is padded at the front with its oldest position. A window of one position is
/// the reference's "no history" mode.
pub fn encode(window: &[Chess], history: usize, out: &mut [f32]) {
    let width = PLANES * history;
    debug_assert_eq!(out.len(), SQUARES * width);
    out.fill(0.0);
    if window.is_empty() || history == 0 {
        return;
    }
    let window = &window[window.len().saturating_sub(history)..];
    let pad = history - window.len();
    for slot in 0..history {
        let position = &window[slot.saturating_sub(pad)];
        let mirror = position.turn() == Color::Black;
        for (square, piece) in position.board().iter() {
            let (square, color) = if mirror {
                (square.flip_vertical(), !piece.color)
            } else {
                (square, piece.color)
            };
            let plane = role_plane(piece.role) + if color == Color::White { 0 } else { 6 };
            out[square.to_usize() * width + slot * PLANES + plane] = 1.0;
        }
    }
}

/// The policy index of a legal move in a position where `turn` is to move.
pub fn move_index(m: Move, turn: Color) -> Option<usize> {
    let UciMove::Normal {
        from,
        to,
        promotion,
    } = UciMove::from_standard(m)
    else {
        return None;
    };
    let (from, to): (Square, Square) = match turn {
        Color::White => (from, to),
        Color::Black => (from.flip_vertical(), to.flip_vertical()),
    };
    match promotion {
        None => Some(from.to_usize() * 64 + to.to_usize()),
        Some(role) => {
            let piece = match role {
                Role::Queen => 0,
                Role::Rook => 1,
                Role::Bishop => 2,
                Role::Knight => 3,
                _ => return None,
            };
            Some(4096 + (from.file().to_usize() * 8 + to.file().to_usize()) * 4 + piece)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    fn mv(pos: &Chess, uci: &str) -> Move {
        uci.parse::<UciMove>()
            .expect("uci")
            .to_move(pos)
            .expect("legal")
    }

    #[test]
    fn indices_follow_the_reference_vocabulary() {
        let start = Chess::default();
        // e2e4: from square 12, to square 28.
        assert_eq!(
            move_index(mv(&start, "e2e4"), Color::White),
            Some(12 * 64 + 28)
        );
        // Black's e7e5 is seen mirrored as e2e4.
        let after = position("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
        assert_eq!(
            move_index(mv(&after, "e7e5"), Color::Black),
            Some(12 * 64 + 28)
        );
        // Castling is the king's two-square move.
        let castle = position("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        assert_eq!(
            move_index(mv(&castle, "e1g1"), Color::White),
            Some(4 * 64 + 6)
        );
        // Promotions: from file, to file, then q r b n.
        let promo = position("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1");
        assert_eq!(
            move_index(mv(&promo, "a7b8n"), Color::White),
            Some(4096 + 4 + 3) // from file a, to file b, knight
        );
        let black_promo = position("4k3/8/8/8/8/8/6p1/4K2R b - - 0 1");
        assert_eq!(
            move_index(mv(&black_promo, "g2h1q"), Color::Black),
            Some(4096 + (6 * 8 + 7) * 4)
        );
    }

    #[test]
    fn tokens_are_mirrored_for_black_and_padded_with_the_oldest() {
        let start = Chess::default();
        let after = position("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
        let mut out = vec![0.0; SQUARES * PLANES * 3];
        encode(&[start, after], 3, &mut out);
        let width = PLANES * 3;
        // Slots 0 and 1 hold the start position (padding), seen from White.
        assert_eq!(out[Square::E2.to_usize() * width], 1.0);
        assert_eq!(out[Square::E2.to_usize() * width + PLANES], 1.0);
        // Slot 2 is the current position, Black to move, mirrored: White's e4 pawn becomes an
        // opponent pawn on e5, Black's e7 pawn an own pawn on e2.
        assert_eq!(out[Square::E5.to_usize() * width + 2 * PLANES + 6], 1.0);
        assert_eq!(out[Square::E2.to_usize() * width + 2 * PLANES], 1.0);
        assert_eq!(out.iter().filter(|&&v| v == 1.0).count(), 32 * 3);
    }
}
