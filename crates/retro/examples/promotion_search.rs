//! Looks for a game in which a machine promotes a pawn: its opponent hangs its pieces one after
//! the other, then shuffles its king. Prints the game when the machine promotes, to be replayed
//! by the tests. The machine plays Black, or White with `white`; at its quickest level, or at
//! `LEVEL`. `SEEDS=n` tries n games (12); `UNDER=1` wants a promotion to another piece than a
//! queen.
//!
//!     cargo run --release -p femtochess-retro --example promotion_search -- feas [white] [LEVEL]

use femtochess_core::preferences::vintage_levels;
use femtochess_engines::{Engine, Limits};
use femtochess_retro::{machines, rom};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role};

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
#[expect(dead_code, reason = "another way of looking, tried by hand")]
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

/// The machine of `set`, its ROMs from the simulator's card.
fn machine(set: &str, level: Option<&str>) -> Box<dyn Engine> {
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let archive = format!("{}.zip", rom::archive_set(set));
    let zip = std::fs::read(dir.join(archive)).expect("the set");
    let files = rom::load_set(&zip, set).expect("the ROMs");
    let mut machine = machines::engine(&files).expect("a machine's set");
    let quickest = vintage_levels(set).first().map(|level| level.option);
    if let Some(level) = level.or(quickest) {
        machine.set_option("Level", level);
    }
    machine
}

/// A game against the machine; whether it promoted a pawn as wanted.
fn search(machine: &mut dyn Engine, white: bool, mut seed: u64) -> bool {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for _ in 0..160 {
        if position.is_game_over() {
            println!("over: {}", moves.join(" "));
            break;
        }
        let m = if (position.turn() == Color::White) == white {
            let Some(found) = machine.go(&position, &history, &Limits::default()) else {
                // Some machines show nothing that reads as a move late in such games.
                println!("no move: {}", moves.join(" "));
                return false;
            };
            let m = found.best;
            if m.is_promotion() {
                moves.push(uci(m));
                if std::env::var_os("UNDER").is_some() && m.promotion() == Some(Role::Queen) {
                    println!("queen: {}", moves.join(" "));
                    return false;
                }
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
}

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "feas".into());
    let white = std::env::args().nth(2).is_some_and(|a| a == "white");
    let level = std::env::args().nth(3);
    let seeds: u64 = std::env::var("SEEDS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(12);
    for seed in 1..=seeds {
        println!("seed {seed}");
        if search(&mut *machine(&set, level.as_deref()), white, seed) {
            break;
        }
    }
}
