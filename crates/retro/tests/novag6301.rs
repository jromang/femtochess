//! Kittinger's Constellation Junior, Accord and Mentor 16 with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::novag6301::{Machine, Model, Novag6301};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let set = model.set();
    rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
}

const NEVER: fn() -> bool = || false;

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first (the
/// Constellation Junior's 40 moves in 90 minutes, `6`, before its 10 minutes a move, `7`; the
/// Accord's `a8` left out: Set Level ignores the eighth rank).
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::ConstellationJr => &["2", "3", "4", "5", "6", "7"],
        Model::Accord => &["a1", "a2", "a3", "a4", "a5", "a6", "a7"],
        Model::Mentor16 => &["d2", "d3", "d5", "d6", "d8", "c1", "c2", "c3", "c5", "b4"],
    }
}

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A player who helps the machine to a queen: it offers its pawns' captures and clears their
/// way (the pawn move furthest up the board the machine could answer with), and never lets
/// itself be mated at once.
fn helping_move(position: &Chess, variant: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let machine = !position.turn();
    let score = |m: &Move| {
        let mut after = position.clone();
        after.play_unchecked(*m);
        let mut best = 0;
        let mut checks = 0;
        for r in after.legal_moves() {
            let mut next = after.clone();
            next.play_unchecked(r);
            if next.is_checkmate() {
                return -1000;
            }
            if next.is_check() {
                checks = 20;
            }
            if r.role() == shakmaty::Role::Pawn {
                let rank = r.to().rank() as i32;
                let advance = if machine == Color::White {
                    rank
                } else {
                    7 - rank
                };
                best = best.max(10 * advance + if r.is_capture() { 5 } else { 0 });
            }
        }
        best - checks
    };
    let scores: Vec<i32> = moves.iter().map(score).collect();
    let best = scores.iter().copied().max().unwrap_or(0);
    let equal: Vec<Move> = moves
        .into_iter()
        .zip(scores)
        .filter(|&(_, s)| s == best)
        .map(|(m, _)| m)
        .collect();
    equal[variant % equal.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Novag6301, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            m
        } else {
            player_move(&position, ply)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    (history, moves)
}

/// Each machine plays both sides, at its quickest level (5 s a move).
#[test]
fn the_machines_play_both_sides() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let first = levels(model)[0];
        let (_, moves) = game(&mut Novag6301::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Novag6301::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Set Level then shows it.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(1.0, &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            let shown = m.shown_level(&NEVER).expect("runs");
            assert_eq!(shown.as_deref(), Some(*level), "{model:?}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Novag6301::new(model, &set, levels(model)[0]);
        let (history, _) = game(&mut machine, false, 10);
        let mut back: Vec<Chess> = history[..history.len() - 4].to_vec();
        let mut position = back.last().expect("a position").clone();
        let other = position
            .legal_moves()
            .into_iter()
            .next_back()
            .expect("a move");
        position.play_unchecked(other);
        back.push(position.clone());
        let m = machine
            .find(&position, &back, &NEVER)
            .expect("a move after the takeback");
        assert!(position.is_legal(m), "{model:?}");
    }
}

/// The machine's speed: machine seconds per host second, thinking at its slowest level (out of
/// its book: 1. h4).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(1.0, &NEVER).expect("runs");
        let slowest = levels(model)[levels(model).len() - 1];
        machine.set_level(slowest, &NEVER).expect("runs");
        machine.run(1.0, &NEVER).expect("runs");
        machine
            .press_square(shakmaty::Square::H2, 1.0, &NEVER)
            .expect("runs");
        machine.run(0.5, &NEVER).expect("runs");
        machine
            .press_square(shakmaty::Square::H4, 1.0, &NEVER)
            .expect("runs");
        let (start, from) = (std::time::Instant::now(), machine.seconds());
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        assert_eq!(machine.shown_square(), None, "{model:?}: still thinking");
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds() - from,
            (machine.seconds() - from) / host
        );
    }
}

/// A game against the helping player (choosing its `variant`-th best move) until the machine
/// promotes (and two plies more): the positions, the ply of the promotion and its move; `None`
/// if it never does.
fn promotion_game(
    machine: &mut Novag6301,
    machine_white: bool,
    variant: usize,
    plies: usize,
) -> Option<(Vec<Chess>, usize, Move)> {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut promoted = None;
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() || promoted.is_some_and(|(p, _)| ply > p + 2) {
            break;
        }
        let m = if (position.turn() == Color::White) == machine_white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
            assert!(position.is_legal(m), "{}", uci(m));
            if m.is_promotion() && promoted.is_none() {
                promoted = Some((ply, m));
            }
            m
        } else {
            helping_move(&position, variant)
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    promoted.map(|(ply, m)| (history, ply, m))
}

/// The machine's own promotion, to a queen (the only piece these machines promote to): a
/// helping player lets one of its pawns through; the game goes on after it.
#[test]
fn the_machines_promotion_is_a_queen() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let level = levels(model)[0];
        let (history, ply, m) = (0..8)
            .find_map(|attempt| {
                let mut machine = Novag6301::new(model, &set, level);
                promotion_game(&mut machine, attempt % 2 == 1, attempt / 2, 200)
            })
            .unwrap_or_else(|| panic!("{model:?}: no promotion"));
        eprintln!("{model:?}: {} at ply {ply}", uci(m));
        assert_eq!(m.promotion(), Some(shakmaty::Role::Queen), "{model:?}");
        assert!(
            history.len() > ply + 2 || history[ply + 1].is_game_over(),
            "{model:?}: the game goes on"
        );
    }
}
