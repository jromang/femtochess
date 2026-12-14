//! Chess King's Triomphe with the user's ROM: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::triomphe::{Key, Machine, Model, Triomphe};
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 8] = ["1", "2", "3", "4", "5", "6", "7", "8"];

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Triomphe, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// The machine plays both sides, at its quickest level (10 s a move).
#[test]
fn the_machine_plays_both_sides() {
    let Some(set) = set_of(Model::Triomphe) else {
        eprintln!("no ROM for the Triomphe: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (_, moves) = game(
        &mut Triomphe::new(Model::Triomphe, &set, LEVELS[0]),
        false,
        12,
    );
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(
        &mut Triomphe::new(Model::Triomphe, &set, LEVELS[0]),
        true,
        8,
    );
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of the table is taken: Level then shows as many rank LEDs.
#[test]
fn every_level_is_taken() {
    let Some(set) = set_of(Model::Triomphe) else {
        eprintln!("no ROM for the Triomphe: skipped");
        return;
    };
    let mut fresh = Machine::new(Model::Triomphe, &set);
    fresh.run(1.0, &NEVER).expect("runs");
    fresh.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    fresh.run(0.5, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        m.set_level(level, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        let n: usize = level.parse().expect("a number");
        // The rank LEDs still show it.
        m.leds();
        m.run(0.25, &NEVER).expect("runs");
        assert_eq!(m.shown_level(), n, "level {level}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set_of(Model::Triomphe) else {
        eprintln!("no ROM for the Triomphe: skipped");
        return;
    };
    let mut machine = Triomphe::new(Model::Triomphe, &set, LEVELS[0]);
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
    assert!(position.is_legal(m));
}

/// The machine's speed: machine seconds per host second, thinking at 6 minutes a move (out of
/// its book: 1. h4).
#[test]
fn speed() {
    let Some(set) = set_of(Model::Triomphe) else {
        eprintln!("no ROM for the Triomphe: skipped");
        return;
    };
    let mut machine = Machine::new(Model::Triomphe, &set);
    machine.run(1.0, &NEVER).expect("runs");
    machine.press(Key::NewGame, 0.5, &NEVER).expect("runs");
    machine.set_level("8", &NEVER).expect("runs");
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
    assert_eq!(machine.shown_square(), None, "still thinking");
    eprintln!(
        "{:.0} machine seconds in {host:.2} s: {:.1}× real time",
        machine.seconds() - from,
        (machine.seconds() - from) / host
    );
}
