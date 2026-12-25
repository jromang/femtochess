//! Looks for a game in which a machine promotes a pawn: its opponent hangs its pieces one after
//! the other, then shuffles its king. Prints the game when the machine promotes, to be replayed
//! by the tests. The machine plays Black, or White with `white`; at its quickest level, or at
//! `LEVEL`. `SEEDS=n` tries n games (12); `UNDER=1` wants a promotion to another piece than a
//! queen.
//!
//!     cargo run --release -p femtochess-retro --example promotion_search -- feas [white] [LEVEL]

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

/// The set's ROMs from the simulator's card.
fn set_bytes(set: &str) -> Vec<u8> {
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let zip = std::fs::read(dir.join(format!("{set}.zip"))).expect("the set");
    rom::load_set(&zip, set).expect("the ROMs")
}

macro_rules! search {
    // A module of several models.
    ($module:ident, $engine:ident, $set:expr, $level:expr, $white:expr, $seed:expr) => {{
        use femtochess_retro::$module::{$engine, Model};
        let Some(model) = Model::of_set($set) else {
            return false;
        };
        let machine = $engine::new(model, &set_bytes($set), $level);
        search!(@play machine, $white, $seed)
    }};
    // A module of one machine.
    (single $module:ident, $engine:ident, $set:expr, $level:expr, $white:expr, $seed:expr) => {{
        use femtochess_retro::$module::{$engine, SET};
        if $set != SET {
            return false;
        }
        let machine = $engine::new(&set_bytes($set), $level);
        search!(@play machine, $white, $seed)
    }};
    (@play $machine:expr, $white:expr, $seed:expr) => {{
        let mut machine = $machine;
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
                let Some(m) = machine.find(&position, &history, &NEVER) else {
                    // Some machines show nothing that reads as a move late in such games.
                    println!("no move: {}", moves.join(" "));
                    return false;
                };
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
    }};
}

fn run(set: &str, white: bool, seed: u64, level: Option<&str>) -> bool {
    let csc = if set == "super9cc" { "a1" } else { "1" };
    let fidelity = |quickest| level.unwrap_or(quickest);
    let level = level.unwrap_or("1");
    (|| search!(elite, Elite, set, fidelity("a1"), white, seed))()
        || (|| search!(csc, Csc, set, fidelity(csc), white, seed))()
        || (|| search!(sc9, Sensory9, set, fidelity("1"), white, seed))()
        || (|| search!(sc12, Sensory12, set, fidelity("1"), white, seed))()
        || (|| search!(elegance, Elegance, set, fidelity("1"), white, seed))()
        || (|| search!(chesster, Chesster, set, fidelity("a1"), white, seed))()
        || (|| search!(single intchess, IntelligentChess, set, level, white, seed))()
        || (|| search!(single prodigy, Prodigy, set, level, white, seed))()
        || (|| search!(single companion, Companion, set, level, white, seed))()
        || (|| search!(single conic, Conic, set, level, white, seed))()
        || (|| search!(single chessmate, Chessmate, set, level, white, seed))()
        || (|| search!(stratos, Stratos, set, level, white, seed))()
        || (|| search!(superstar, Superstar, set, level, white, seed))()
        || (|| search!(mark5, Mark5, set, level, white, seed))()
        || (|| search!(scisys, SciSys, set, level, white, seed))()
        || (|| search!(ssystem3, SuperSystem, set, level, white, seed))()
        || (|| search!(conchess, Conchess, set, level, white, seed))()
        || (|| search!(mondial, Mondial, set, level, white, seed))()
        || (|| search!(dominator, Sphinx, set, level, white, seed))()
        || (|| search!(sexpert, SuperExpert, set, level, white, seed))()
        || (|| search!(cexpert, Constellation, set, level, white, seed))()
        || (|| search!(yeno, Yeno, set, level, white, seed))()
        || (|| search!(polgar, Polgar, set, level, white, seed))()
        || (|| search!(montec, MonteCarlo, set, level, white, seed))()
        || (|| search!(desdis, Designer, set, level, white, seed))()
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
        if run(&set, white, seed, level.as_deref()) {
            break;
        }
    }
}
