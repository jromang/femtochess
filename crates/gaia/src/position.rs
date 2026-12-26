//! A game and a search's limits, in Gaia's terms.

use std::time::Duration;

use femtochess_engines::Limits;
use femtochess_engines::uci::move_between;
use gaiachess::movegen::generate_legal_moves;
use gaiachess::position::Position as GaiaPosition;
use gaiachess::timeman::SearchLimits;
use gaiachess::types::{ArrayBuf, MAX_MOVES, Move as GaiaMove};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, EnPassantMode, Position};

use crate::GaiaError;

/// The game in Gaia's terms: its first position, then its moves, so that Gaia sees the
/// repetitions; the position alone if `history` does not lead to it.
pub(crate) fn gaia_position(
    position: &Chess,
    history: &[Chess],
) -> Result<GaiaPosition, GaiaError> {
    let fen = |p: &Chess| Fen::from_position(p, EnPassantMode::Legal).to_string();
    let game = history.last().is_some_and(|last| last == position);
    let Some(first) = history.first().filter(|_| game) else {
        return GaiaPosition::from_fen(&fen(position)).map_err(GaiaError::Position);
    };
    let mut gaia = GaiaPosition::from_fen(&fen(first)).map_err(GaiaError::Position)?;
    for pair in history.windows(2) {
        let m = move_between(&pair[0], &pair[1]).ok_or(GaiaError::Game)?;
        let uci = UciMove::from_standard(m).to_string();
        gaia.make_move(gaia_move(&gaia, &uci).ok_or(GaiaError::Game)?);
        gaia.rebase_history();
    }
    Ok(gaia)
}

/// Gaia's legal move written `uci`.
fn gaia_move(position: &GaiaPosition, uci: &str) -> Option<GaiaMove> {
    let mut moves = ArrayBuf::<GaiaMove, MAX_MOVES>::new();
    let count = generate_legal_moves(position, &mut moves);
    (0..count).map(|i| moves[i]).find(|m| m.to_uci() == uci)
}

/// FemtoChess's limits in Gaia's terms.
pub(crate) fn search_limits(position: &Chess, limits: &Limits) -> SearchLimits {
    let ms = |d: Duration| d.as_millis() as u64;
    if limits.infinite {
        return SearchLimits {
            infinite: true,
            ..SearchLimits::default()
        };
    }
    let mut gaia = SearchLimits {
        depth: limits.depth.map(|d| i32::try_from(d).unwrap_or(i32::MAX)),
        nodes: limits.nodes,
        movetime: limits.movetime.map(ms),
        ..SearchLimits::default()
    };
    if let Some(clock) = limits.clock {
        let own = match position.turn() {
            Color::White => clock.white,
            Color::Black => clock.black,
        };
        gaia.time = Some(ms(own));
        gaia.inc = ms(clock.increment);
        gaia.movestogo = clock.moves_to_go.map(u64::from);
    }
    if gaia.depth.is_none()
        && gaia.nodes.is_none()
        && gaia.movetime.is_none()
        && gaia.time.is_none()
    {
        // Nothing to go by: a few seconds, as a player would take.
        gaia.movetime = Some(3000);
    }
    gaia
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with every kind of move FemtoChess and Gaia must agree on: castling, en passant,
    /// a promotion.
    #[test]
    fn the_game_is_the_same_on_gaias_side() {
        let moves = [
            "e2e4", "d7d5", "e4e5", "f7f5", "e5f6", "g8f6", "g1f3", "e7e6", "f1e2", "f8e7", "e1g1",
            "e8g8", "d2d4", "b8c6", "b1c3", "a7a5", "c1f4", "a5a4", "b2b4", "a4b3", "a2a4", "b3b2",
            "e2d3", "b2a1q",
        ];
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for uci in moves {
            let m = UciMove::from_ascii(uci.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .unwrap_or_else(|e| panic!("{uci}: {e}"));
            position.play_unchecked(m);
            history.push(position.clone());
            let gaia = gaia_position(&position, &history).expect("Gaia's position");
            let ours = Fen::from_position(&position, EnPassantMode::Legal).to_string();
            assert_eq!(gaia.to_fen(), ours, "after {uci}");
        }
        // A position alone, when the history does not lead to it.
        let alone = gaia_position(&position, &history[..3]).expect("the position alone");
        assert_eq!(
            alone.to_fen(),
            Fen::from_position(&position, EnPassantMode::Legal).to_string()
        );
    }
}
