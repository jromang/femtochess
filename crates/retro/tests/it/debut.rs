//! Energopribor's Debut-M.

use crate::support::keyed::{NEVER, uci};
use crate::support::play::{game, replay, takeback};
use crate::support::roms;
use femtochess_retro::debut::{Debut, Key, Machine, Model};
use femtochess_retro::follow::Clocked;
use shakmaty::{Move, Position};

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): 40 moves in 3, 5, 10,
/// 15, 30, 45, 60, 90, 120, 150 minutes.
const LEVELS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];

/// The machine's move after `moves` ([`replay`]); `None` if it has none to give.
fn move_after(machine: &mut Debut, white: bool, moves: &str) -> Option<Move> {
    let (position, history) = replay(machine, white, moves);
    let m = machine.find(&position, &history, &NEVER)?;
    assert!(position.is_legal(m));
    Some(m)
}

#[test]
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    let set = roms::load(Model::DebutM.set());
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut Debut::new(Model::DebutM, &set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut Debut::new(Model::DebutM, &set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// The level key shows the level in the last digit (`УР0n`).
#[test]
#[ignore = "needs the ROMs"]
fn every_level_is_taken() {
    const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let set = roms::load(Model::DebutM.set());
    let fresh = Machine::new(Model::DebutM, &set);
    for level in LEVELS {
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        m.press(Key::Level, 0.5, &NEVER).expect("runs");
        m.run(0.25, &NEVER).expect("runs");
        let shown = m.lcd();
        eprintln!("level {level} → {shown:02x?}");
        let n: usize = level.parse().expect("a number");
        assert_eq!(shown[3] & 0x7f, DIGITS[n], "level {level}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let set = roms::load(Model::DebutM.set());
    let mut machine = Debut::new(Model::DebutM, &set, "0");
    takeback(&mut machine);
}

/// The machine's own promotion (a queen: it shows no piece), and the player's (a queen: the
/// program asks for none), the game going on. Found by playing the machine at level 0.
#[test]
#[ignore = "needs the ROMs"]
fn promotions() {
    let set = roms::load(Model::DebutM.set());
    let machine_promotes = "d2d4 e7e5 d4e5 g8f6 e5f6 f8e7 f6e7 g7g6";
    let m = move_after(
        &mut Debut::new(Model::DebutM, &set, "0"),
        true,
        machine_promotes,
    );
    assert_eq!(m.map(uci).as_deref(), Some("e7d8q"));
    let player_promotes = "h2h4 d7d5 e2e4 d5e4 b2b3 e7e5 h4h5 f8c5 h5h6 c5f2 e1f2 d8d4 f2g3 \
                           d4a1 h6g7 c8g4 g7h8q g4d1 d2d4 a1b1 d4e5";
    assert!(
        move_after(
            &mut Debut::new(Model::DebutM, &set, "0"),
            false,
            player_promotes
        )
        .is_some()
    );
    // An underpromotion cannot be told to the machine: it cannot follow the game.
    let player_underpromotes = "h2h4 d7d5 e2e4 d5e4 b2b3 e7e5 h4h5 f8c5 h5h6 c5f2 e1f2 d8d4 \
                                f2g3 d4a1 h6g7 c8g4 g7h8n";
    assert!(
        move_after(
            &mut Debut::new(Model::DebutM, &set, "0"),
            false,
            player_underpromotes
        )
        .is_none()
    );
}

/// En passant captures, the machine's (it takes the pawn off itself) and the player's (the
/// taken pawn's square pressed), and castlings, the game going on.
#[test]
#[ignore = "needs the ROMs"]
fn en_passant_and_castling() {
    let set = roms::load(Model::DebutM.set());
    let games = [
        // The machine takes en passant (f4e3).
        "h2h4 d7d5 h4h5 e7e5 h5h6 g8h6 g2g4 h6g4 f2f4 e5f4 b1c3 f8c5 e2e4 f4e3 d2d4",
        // The player takes en passant (d5e6); the machine castles long (e8c8).
        "d2d4 d7d5 e2e4 d5e4 d4d5 e7e5 d5e6 d8d1 e1d1 c8e6 c1e3 b8c6 d1e2 e8c8 e3g5",
        // The player castles (e1g1).
        "e2e4 c7c5 g1f3 d7d6 f1e2 e7e5 e1g1 g8f6 b1c3 b8c6 d2d3 c8e6 a2a4",
    ];
    for game in games {
        let m = move_after(&mut Debut::new(Model::DebutM, &set, "0"), false, game);
        assert!(m.is_some(), "{game}");
    }
}

/// Machine seconds per host second while the machine thinks (`--release -- --nocapture`).
#[test]
#[ignore = "needs the ROMs"]
fn speed() {
    let set = roms::load(Model::DebutM.set());
    let mut machine = Machine::new(Model::DebutM, &set);
    machine.run(1.0, &NEVER).expect("runs");
    machine.set_level("9", &NEVER).expect("runs");
    machine
        .press_square(shakmaty::Square::H2, 1.0, &NEVER)
        .expect("runs");
    machine
        .press_square(shakmaty::Square::H4, 1.0, &NEVER)
        .expect("runs");
    let (from, start) = (machine.seconds(), std::time::Instant::now());
    machine.run(60.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!(
        "60 machine seconds in {host:.3} s: {:.0}× real time",
        (machine.seconds() - from) / host
    );
}
