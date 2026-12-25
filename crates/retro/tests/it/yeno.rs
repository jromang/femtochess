//! Yeno's 532 XL.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::roms;
use femtochess_retro::yeno::{Key, Machine, Model, Yeno};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first (his
/// analysis level, `DE 10`, left out).
const LEVELS: [&str; 7] = ["TI 1", "TI 2", "TI 3", "TI 5", "TI 7", "TI 8", "TI 9"];

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Yeno, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// The machine plays both sides, at its quickest level (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_both_sides() {
    let set = roms::load(Model::Yeno532Xl.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut Yeno::new(Model::Yeno532Xl, &set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut Yeno::new(Model::Yeno532Xl, &set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The LCD's digits for 1 to 9.
const DIGITS: [u8; 9] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

/// Every level of the table is taken: Level then shows `TI` and its number.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Yeno532Xl.set());
    let fresh = Machine::new(Model::Yeno532Xl, &set);
    for level in LEVELS {
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::Level, 0.5, &NEVER).expect("runs");
        let lcd = m.lcd();
        let n: usize = level[3..].parse().expect("a number");
        assert_eq!(lcd[3], 0x31, "{level}: {lcd:02x?}");
        assert_eq!(lcd[0] & 0x7f, DIGITS[n - 1], "{level}: {lcd:02x?}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Yeno532Xl.set());
    let mut machine = Yeno::new(Model::Yeno532Xl, &set, LEVELS[0]);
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

/// The machine's own promotion, its piece read on the LCD (`P` and the piece's letter, Ronco's
/// interface): the pawn takes on a8 and becomes a queen; the game goes on.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_read() {
    let set = roms::load(Model::Yeno532Xl.set());
    let mut machine = Yeno::new(Model::Yeno532Xl, &set, LEVELS[0]);
    let game = "c2c4 c7c6 b1c3 a7a5 e2e4 f7f6 d1h5 g7g6 h5d1 a5a4 c3a4 d7d5 c4d5 f8h6 d5c6 h6f8 \
                c6b7 d8d6";
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in game.split_whitespace().enumerate() {
        let m = if ply % 2 == 0 {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move at ply {ply}"));
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        } else {
            UciMove::from_ascii(expected.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .expect("legal")
        };
        position.play_unchecked(m);
        history.push(position.clone());
    }
    let promotion = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's promotion");
    assert_eq!(uci(promotion), "b7a8q");
    position.play_unchecked(promotion);
    history.push(position.clone());
    let reply = player_move(&position, 0);
    position.play_unchecked(reply);
    history.push(position.clone());
    let next = machine
        .find(&position, &history, &NEVER)
        .expect("a move after the promotion");
    assert!(position.is_legal(next));
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::Yeno532Xl.set());
    let mut machine = Machine::new(Model::Yeno532Xl, &set);
    let start = std::time::Instant::now();
    machine.run(1.0, &NEVER).expect("runs");
    machine.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    machine.set_level("TI 1", &NEVER).expect("runs");
    machine.press(Key::Play, 1.0, &NEVER).expect("runs");
    machine.run(60.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!(
        "{:.0} machine seconds in {host:.2} s: {:.1}× real time",
        machine.seconds(),
        machine.seconds() / host
    );
}
