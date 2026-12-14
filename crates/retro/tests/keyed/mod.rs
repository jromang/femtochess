//! What the tests of the F8 machines share: their sets on the card, the games they play.

#![allow(dead_code)]

use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Bitboard, Chess, Color, Move, Position, Role, attacks};

/// The set's ROMs in order, from `$FEMTOCHESS_ROMS`, else the simulator's card
/// (`~/.local/share/femtochess/sd/engines/retro`).
pub fn set_of(set: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

pub const NEVER: fn() -> bool = || false;

pub fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
pub fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine (`find`) plays `machine_white`'s side, the player the other, choosing
/// with `player`; the positions and the moves in UCI.
pub fn game(
    find: &mut dyn FnMut(&Chess, &[Chess]) -> Option<Move>,
    machine_white: bool,
    plies: usize,
    player: fn(&Chess, usize) -> Move,
) -> (Vec<Chess>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = find(&position, &history)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            m
        } else {
            player(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// Takes back two moves of a game the machine played as Black, plays another move instead,
/// and asks the machine again.
pub fn takeback(find: &mut dyn FnMut(&Chess, &[Chess]) -> Option<Move>) {
    let (history, _) = game(find, false, 10, player_move);
    let mut back: Vec<Chess> = history[..history.len() - 4].to_vec();
    let mut position = back.last().expect("a position").clone();
    let other = position
        .legal_moves()
        .into_iter()
        .next_back()
        .expect("a move");
    position.play_unchecked(other);
    back.push(position.clone());
    let m = find(&position, &back).expect("a move after the takeback");
    assert!(position.is_legal(m));
}

/// The player feeds the machine's most advanced pawn: a piece put where only pawns take it,
/// diagonally in front of that pawn; else a move that leaves nothing to the machine's pieces.
pub fn feeding(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    // Never into a mate in one.
    let mated = |m: &Move| {
        let mut after = position.clone();
        after.play_unchecked(*m);
        after.legal_moves().into_iter().any(|reply| {
            let mut next = after.clone();
            next.play_unchecked(reply);
            next.is_checkmate()
        })
    };
    if moves.iter().any(|m| !mated(m)) {
        moves.retain(|m| !mated(m));
    }
    let them = !position.turn();
    let board = position.board();
    let mut pawns: Vec<_> = (board.by_color(them) & board.pawns()).into_iter().collect();
    pawns.sort_by_key(|s| {
        let rank = u32::from(s.rank());
        if them == Color::White { 7 - rank } else { rank }
    });
    let safe_from_pieces = |m: &Move| {
        let Some(from) = m.from() else {
            return false;
        };
        let occupied =
            (board.occupied() & !Bitboard::from_square(from)) | Bitboard::from_square(m.to());
        (board.attacks_to(m.to(), them, occupied) & !board.pawns()).is_empty()
    };
    for pawn in pawns {
        let takes = attacks::pawn_attacks(them, pawn);
        let fed = moves
            .iter()
            .copied()
            .filter(|m| m.role() != Role::King && !m.is_capture())
            .filter(|m| takes.contains(m.to()) && safe_from_pieces(m))
            .nth(ply % 2);
        if let Some(m) = fed {
            return m;
        }
    }
    moves
        .iter()
        .copied()
        .filter(|m| !m.is_capture() && safe_from_pieces(m))
        .nth(ply % 3)
        .unwrap_or(moves[ply % moves.len()])
}

/// Games the machine plays as White against [`feeding`] (its choices shifted by one more each
/// game, four games at most), until it promotes (at most `plies` a game): the index of its
/// promotion in the moves, and the moves.
pub fn promotion(
    find: &mut dyn FnMut(&Chess, &[Chess]) -> Option<Move>,
    plies: usize,
) -> (Option<usize>, Vec<String>) {
    let mut last = (None, Vec::new());
    for shift in 0..4 {
        last = promotion_game(find, plies, shift);
        if last.0.is_some() {
            break;
        }
    }
    last
}

fn promotion_game(
    find: &mut dyn FnMut(&Chess, &[Chess]) -> Option<Move>,
    plies: usize,
    shift: usize,
) -> (Option<usize>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let machine = position.turn() == Color::White;
        let m = if machine {
            find(&position, &history)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")))
        } else {
            feeding(&position, ply + shift)
        };
        assert!(position.is_legal(m), "{}", uci(m));
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
        if machine && m.is_promotion() {
            // The game goes on: the player answers, the machine moves again.
            if !position.is_game_over() {
                let reply = player_move(&position, 0);
                moves.push(uci(reply));
                position.play_unchecked(reply);
                history.push(position.clone());
                if !position.is_game_over() {
                    let next = find(&position, &history).expect("a move after the promotion");
                    assert!(position.is_legal(next));
                    moves.push(uci(next));
                }
            }
            return (Some(ply), moves);
        }
    }
    (None, moves)
}
