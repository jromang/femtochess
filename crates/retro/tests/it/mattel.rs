//! Mattel's Computer Chess.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::roms;
use femtochess_retro::mattel::{Key, Machine, Mattel, Model};
use shakmaty::{Chess, Color, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 3] = ["1", "2", "3"];

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Mattel, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// The machine plays both sides, at its quickest level.
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_both_sides() {
    let set = roms::load(Model::ComputerChess.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(
        &mut Mattel::new(Model::ComputerChess, &set, LEVELS[0]),
        false,
        12,
    );
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(
        &mut Mattel::new(Model::ComputerChess, &set, LEVELS[0]),
        true,
        8,
    );
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of the table is taken: the LCD shows it, Level moving it on by one.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::ComputerChess.set());
    let mut fresh = Machine::new(Model::ComputerChess, &set);
    fresh.run(1.0, &NEVER).expect("runs");
    assert_eq!(fresh.shown_level(), 1);
    for (n, level) in LEVELS.iter().enumerate().skip(1) {
        let mut m = fresh.clone();
        for _ in 0..n {
            m.press(Key::Level, 0.3, &NEVER).expect("runs");
        }
        m.run(0.5, &NEVER).expect("runs");
        assert_eq!(m.shown_level().to_string(), *level);
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::ComputerChess.set());
    let mut machine = Mattel::new(Model::ComputerChess, &set, LEVELS[0]);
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

/// The machine's own promotion, its piece read in its memory (Ronco's interface): the pawn
/// takes on d1 and becomes a queen; the game goes on to a mate the machine gives with a flashing
/// piece.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let set = roms::load(Model::ComputerChess.set());
    let mut machine = Mattel::new(Model::ComputerChess, &set, LEVELS[0]);
    let (history, moves) = game(&mut machine, false, 80);
    eprintln!("{}", moves.join(" "));
    assert!(moves.iter().any(|m| m.len() == 5), "a promotion");
    assert!(
        history.last().is_some_and(shakmaty::Position::is_checkmate),
        "a mate"
    );
}

/// The machine's speed: machine seconds per host second, thinking at its third level.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::ComputerChess.set());
    let mut machine = Machine::new(Model::ComputerChess, &set);
    machine.run(1.0, &NEVER).expect("runs");
    machine.press(Key::Level, 0.3, &NEVER).expect("runs");
    machine.press(Key::Level, 0.3, &NEVER).expect("runs");
    machine.press(Key::Move, 1.0, &NEVER).expect("runs");
    let start = std::time::Instant::now();
    let before = machine.seconds();
    machine.run(120.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let seconds = machine.seconds() - before;
    eprintln!(
        "{seconds:.0} machine seconds in {host:.2} s: {:.0}× real time",
        seconds / host
    );
}
