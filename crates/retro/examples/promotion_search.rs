//! Looks for a game in which a Fidelity machine promotes a pawn: its opponent hangs its pieces
//! one after the other, then shuffles its king. Prints the game when the machine promotes, to be
//! replayed by the tests.
//!
//!     cargo run --release -p femtochess-retro --example promotion_search -- feas [white]

use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role};

const NEVER: fn() -> bool = || false;

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

fn value(role: Role) -> u32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

/// The opponent's move: one after which the machine has no mate at once, chosen by `seed`
/// among them, captures and checks left out when it can.
fn giving(position: &Chess, seed: &mut u64) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let safe: Vec<Move> = moves
        .iter()
        .copied()
        .filter(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            !after.is_stalemate()
                && !after.legal_moves().into_iter().any(|r| {
                    let mut reply = after.clone();
                    reply.play_unchecked(r);
                    reply.is_checkmate()
                })
        })
        .collect();
    let quiet: Vec<Move> = safe
        .iter()
        .copied()
        .filter(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            !m.is_capture() && !after.is_check()
        })
        .collect();
    let pool = if !quiet.is_empty() {
        quiet
    } else if !safe.is_empty() {
        safe
    } else {
        moves
    };
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    pool[(*seed >> 33) as usize % pool.len()]
}

/// The opponent's move: the dearest piece put where the machine takes it for nothing, without
/// capturing; else a king's move away from the machine's pawns; else the first move.
#[allow(dead_code)]
fn hanging(position: &Chess) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let them = !position.turn();
    let mut best: Option<(u32, Move)> = None;
    for &m in &moves {
        if m.is_capture() || m.is_promotion() {
            continue;
        }
        let mut after = position.clone();
        after.play_unchecked(m);
        if after.is_checkmate() || after.is_stalemate() {
            continue;
        }
        let to = m.to();
        let attacked = !after
            .board()
            .attacks_to(to, them, after.board().occupied())
            .is_empty();
        let defended = !after
            .board()
            .attacks_to(to, position.turn(), after.board().occupied())
            .is_empty();
        if attacked && !defended && m.role() != Role::King {
            let v = value(m.role());
            if best.is_none_or(|(b, _)| v > b) {
                best = Some((v, m));
            }
        }
    }
    if let Some((_, m)) = best {
        return m;
    }
    // A move that neither captures nor checks, the king's first.
    moves
        .iter()
        .copied()
        .filter(|m| !m.is_capture() && !m.is_promotion())
        .filter(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            !after.is_check() && !after.is_stalemate()
        })
        .max_by_key(|m| m.role() == Role::King)
        .unwrap_or(moves[0])
}

macro_rules! search {
    ($module:ident, $engine:ident, $set:expr, $level:expr, $white:expr, $seed:expr) => {{
        use femtochess_retro::$module::{Model, $engine};
        let Some(model) = Model::of_set($set) else {
            return false;
        };
        let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
            .join(".local/share/femtochess/sd/engines/retro");
        let zip = std::fs::read(dir.join(format!("{}.zip", $set))).expect("the set");
        let bytes = rom::load_set(&zip, $set).expect("the ROMs");
        let mut machine = $engine::new(model, &bytes, $level);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let mut moves = Vec::new();
        let mut seed: u64 = $seed;
        for _ in 0..160 {
            if position.is_game_over() {
                println!("over: {}", moves.join(" "));
                break;
            }
            let m = if (position.turn() == Color::White) == $white {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
                if m.is_promotion() {
                    moves.push(uci(m));
                    println!("{}", moves.join(" "));
                    return true;
                }
                m
            } else {
                giving(&position, &mut seed)
            };
            moves.push(uci(m));
            position.play_unchecked(m);
            history.push(position.clone());
        }
        println!("none: {}", moves.join(" "));
        false
    }};
}

fn run(set: &str, white: bool, seed: u64) -> bool {
    let level = if set == "super9cc" { "a1" } else { "1" };
    (|| search!(elite, Elite, set, "a1", white, seed))()
        || (|| search!(csc, Csc, set, level, white, seed))()
        || (|| search!(sc9, Sensory9, set, "1", white, seed))()
        || (|| search!(sc12, Sensory12, set, "1", white, seed))()
        || (|| search!(elegance, Elegance, set, "1", white, seed))()
        || (|| search!(chesster, Chesster, set, "a1", white, seed))()
}

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "feas".into());
    let white = std::env::args().nth(2).is_some_and(|a| a == "white");
    for seed in 1..=12 {
        println!("seed {seed}");
        if run(&set, white, seed) {
            break;
        }
    }
}
