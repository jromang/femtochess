//! Gaia's network kernels for a board (#83). gaiachess's P4-B network runs plain Rust kernels
//! (`gaiachess::net::scalar`, the reference) unless its host installs its own through
//! gaiachess's hook (`embedded`, which FemtoChess builds it with): the ESP32-P4's on its PIE,
//! in assembly (`boards/corep4x/src/ffi/pie.rs`). A board's kernels give the reference's integers to
//! the bit, on every input. Here: the hook ([`install`], [`Kernels`] and its kernels' types), the
//! reference kernels ([`mod@reference`]), what the kernels take ([`NNUEParams`], [`Color`], the
//! sizes), and what a board's check of them needs: the evaluations of many positions
//! ([`evaluations`]) and searches to a fixed depth ([`crate::Gaia::nodes_to_depth`]).
//!
//! The arrays gaiachess hands the kernels under `embedded` are 16-byte aligned: the weights, the
//! accumulators of every ply and the Finny table's (gaiachess #502).

use gaiachess::movegen::generate_legal_moves;
use gaiachess::net::Network;
use gaiachess::position::Position;
use gaiachess::types::{ArrayBuf, MAX_MOVES, Move};

pub use gaiachess::net::hook::{AddSub, AddSub2, Kernels, Output, Row, install, installed};
pub use gaiachess::net::network::NNUEParams;
pub use gaiachess::net::{A1_SIZE, GATED, L1_OUT, L1_SIZE, L2_OUT, STACKS};
pub use gaiachess::types::Color;

/// The reference kernels, gaiachess's plain Rust: what a board's give, to the bit.
pub mod reference {
    pub use gaiachess::net::scalar::{activate, add_row, add_sub, add_sub2, forward, sub_row};
}

/// Positions for a check of the kernels: every kind of move from them (quiet moves, captures,
/// both castlings, en passant, promotions with and without a capture, kings that change their
/// block), from the opening to the endgame, so every head.
pub const POSITIONS: [&str; 12] = [
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
    "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
    "r2q1rk1/pp2bppp/2n1pn2/3p4/2PP4/2N1PN2/PP3PPP/R2QKB1R w KQ - 0 9",
    "2r3k1/1q1nbppp/r3p3/3pP3/pPpP4/P1Q2N2/2RN1PPP/2R4K b - b3 0 23",
    "r3r1k1/2p2ppp/p1p1bn2/8/1q2P3/2NPQN2/PPP3PP/R4RK1 b - - 2 15",
    "n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "6k1/5p2/6p1/8/7p/8/6PP/6K1 b - - 0 1",
    "8/8/1p1k4/p2P4/P1K5/8/8/8 w - - 0 1",
    "4k3/8/8/8/8/8/8/4K2R w K - 0 1",
];

/// The evaluations of every position within `plies` moves of each of `fens` (in check or not
/// parsed: none), in the order of a walk through the tree, each move's accumulators updated
/// from its parent's as a search does: the moves' kernels and the head's, on the network in
/// service. `plies` 1 is gaiachess's `bench::run_eval` on these positions. Needs a network in
/// service (as [`crate::Gaia::new`] loads).
pub fn evaluations(fens: &[&str], plies: u32) -> Vec<i32> {
    fn walk(pos: &mut Position, net: &mut Network, plies: u32, out: &mut Vec<i32>) {
        let mut moves = ArrayBuf::<Move, MAX_MOVES>::new();
        let count = generate_legal_moves(pos, &mut moves);
        for i in 0..count {
            let m = moves[i];
            net.push(m, pos);
            pos.make_move(m);
            if pos.checkers == 0 {
                out.push(net.evaluate(pos));
            }
            if plies > 1 {
                walk(pos, net, plies - 1, out);
            }
            pos.unmake_move(m);
            net.pop();
        }
    }
    let mut net = Network::new();
    let mut out = Vec::new();
    for fen in fens {
        let Ok(mut pos) = Position::from_fen(fen) else {
            continue;
        };
        net.refresh(&pos);
        if pos.checkers == 0 {
            out.push(net.evaluate(&pos));
        }
        if plies > 0 {
            walk(&mut pos, &mut net, plies, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    use super::*;
    use crate::Gaia;

    static CALLS: [AtomicUsize; 5] = [const { AtomicUsize::new(0) }; 5];

    /// The reference's kernels, counted.
    static COUNTED: Kernels = Kernels {
        add_sub: Some(|d, s, a, r| {
            CALLS[0].fetch_add(1, Relaxed);
            reference::add_sub(d, s, a, r);
        }),
        add_sub2: Some(|d, s, a, r0, r1| {
            CALLS[1].fetch_add(1, Relaxed);
            reference::add_sub2(d, s, a, r0, r1);
        }),
        add_row: Some(|v, row| {
            CALLS[2].fetch_add(1, Relaxed);
            reference::add_row(v, row);
        }),
        sub_row: Some(|v, row| {
            CALLS[3].fetch_add(1, Relaxed);
            reference::sub_row(v, row);
        }),
        output: Some(|params, values, stm, stack| {
            CALLS[4].fetch_add(1, Relaxed);
            reference::forward(params, &reference::activate(values, stm), stack)
        }),
    };

    /// Kernels installed run in place of the reference's, in evaluations and searches (these
    /// are the reference's, counted: the same results), on a random network of gaiachess's;
    /// none installed again afterwards. The only test here with a network: it is process-wide.
    #[test]
    fn a_board_s_kernels_run_the_evaluations_and_searches() {
        // Untrained weights can drive Gaia 4.5.2 deep enough to exhaust the
        // default debug test thread's stack even with a small node budget.
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(check_kernels)
            .expect("start the kernel check")
            .join()
            .expect("kernel check failed");
    }

    fn check_kernels() {
        let dir = std::env::temp_dir().join(format!("femtochess-kernels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("random-p4b.bin");
        std::fs::write(&path, NNUEParams::random(0x5eed).to_file()).expect("written");
        let mut gaia = Gaia::new(&path).expect("the random network");
        assert!(installed().is_none());
        let rust = evaluations(&POSITIONS, 2);
        // Random weights can send Gaia into very deep searches even at depth five.
        // Give both implementations the same node budget on each position.
        let searches = |gaia: &mut Gaia| -> Vec<(String, u64)> {
            POSITIONS[..4]
                .iter()
                .map(|fen| {
                    let limits = crate::SearchLimits {
                        depth: Some(5),
                        nodes: Some(4096),
                        ..Default::default()
                    };
                    gaia.search_stats(fen, limits).expect("a search")
                })
                .collect()
        };
        let rust_searches = searches(&mut gaia);
        install(Some(&COUNTED));
        let board = evaluations(&POSITIONS, 2);
        let board_searches = searches(&mut gaia);
        install(None);
        assert!(rust.len() > 5_000, "{} evaluations", rust.len());
        assert_eq!(board, rust);
        assert_eq!(board_searches, rust_searches);
        assert!(rust_searches.iter().all(|(_, nodes)| *nodes > 100));
        for (k, calls) in CALLS.iter().enumerate() {
            assert!(calls.load(Relaxed) > 0, "kernel {k} never called");
        }
        assert!(installed().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
