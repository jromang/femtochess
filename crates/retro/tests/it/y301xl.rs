//! Yeno's 301 XL.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::roms;
use femtochess_retro::y301xl::{self, Machine, Model, Yeno301};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Position, Square};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 7] = ["1", "3", "6", "8", "10", "12", "14"];

/// A game: the machine plays `machine_white`'s side, the player the other, the player's move
/// the first of `wanted` that is legal (else [`player_move`]); the moves in UCI.
fn game(
    machine: &mut Yeno301,
    machine_white: bool,
    plies: usize,
    wanted: &[&str],
) -> (Vec<Chess>, Vec<String>) {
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
            wanted
                .iter()
                .find_map(|w| {
                    UciMove::from_ascii(w.as_bytes())
                        .ok()?
                        .to_move(&position)
                        .ok()
                })
                .unwrap_or_else(|| player_move(&position, ply))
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
    let set = roms::load(Model::Yeno301Xl.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(
        &mut Yeno301::new(Model::Yeno301Xl, &set, LEVELS[0]),
        false,
        12,
        &[],
    );
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(
        &mut Yeno301::new(Model::Yeno301Xl, &set, LEVELS[0]),
        true,
        8,
        &[],
    );
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The player castles (the rook moved unseen, as Ronco's interface moves it) and the machine
/// goes on.
#[test]
#[ignore = "needs the ROMs"]
fn the_players_castling_is_followed() {
    let set = roms::load(Model::Yeno301Xl.set());
    let wanted = ["e1g1", "e2e3", "g1f3", "f1e2", "f1d3", "g1h3", "d2d3"];
    let (_, moves) = game(
        &mut Yeno301::new(Model::Yeno301Xl, &set, LEVELS[0]),
        false,
        14,
        &wanted,
    );
    eprintln!("{}", moves.join(" "));
    assert!(moves.iter().any(|m| m == "e1g1"), "{}", moves.join(" "));
}

/// Every level of the table is taken: Level then shows it as a row of rank LEDs (9 to 16 as 1
/// to 8).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    let set = roms::load(Model::Yeno301Xl.set());
    let mut fresh = Machine::new(Model::Yeno301Xl, &set);
    fresh.run(y301xl::WAKING, &NEVER).expect("runs");
    for level in LEVELS {
        let mut m = fresh.clone();
        m.set_level(level, &NEVER).expect("runs");
        m.leds();
        m.run(1.0, &NEVER).expect("runs");
        let n: u8 = level.parse().expect("a number");
        assert_eq!(m.shown_level(), (n - 1) % 8 + 1, "{level}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::Yeno301Xl.set());
    let mut machine = Yeno301::new(Model::Yeno301Xl, &set, LEVELS[0]);
    let (history, _) = game(&mut machine, false, 10, &[]);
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

/// The machine's own promotion (to a queen, the only piece it makes); the game goes on. The
/// player offers pawns that lead a white pawn to the last rank.
#[test]
#[ignore = "needs the ROMs"]
fn the_machines_promotion_is_followed() {
    let set = roms::load(Model::Yeno301Xl.set());
    let mut machine = Yeno301::new(Model::Yeno301Xl, &set, LEVELS[0]);
    let game = "c2c4 b7b5 c4b5 a7a6 b1c3 c7c6 b5c6 a8a7 c6d7 d8d7 g1f3 a7c7 c3e4 b8c6 d2d4 e7e5 \
                d4e5 f7f6 e4d6 d7d6 e5d6 c6d8 d6c7 d8b7 d1a4 c8d7";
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
    assert_eq!(uci(promotion), "c7c8q");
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

/// The machine's speed: machine seconds per host second while it thinks (a minute a move).
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::Yeno301Xl.set());
    let mut machine = Machine::new(Model::Yeno301Xl, &set);
    machine.run(y301xl::WAKING, &NEVER).expect("runs");
    machine.set_level("8", &NEVER).expect("runs");
    machine.press_square(Square::H2, 1.0, &NEVER).expect("runs");
    machine.run(0.5, &NEVER).expect("runs");
    machine.press_square(Square::H4, 1.0, &NEVER).expect("runs");
    let (start, seconds) = (std::time::Instant::now(), machine.seconds());
    machine.run(40.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    let thought = machine.seconds() - seconds;
    eprintln!(
        "{thought:.0} machine seconds in {host:.2} s: {:.1}× real time",
        thought / host
    );
}
