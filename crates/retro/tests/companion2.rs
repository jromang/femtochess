//! LogiChess on the Chess Companion II, the Explorer Chess and the Enterprise "S" with the
//! user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::companion2::{Companion2, Key, Machine, Model};
use femtochess_retro::follow::Hands;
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::EnterpriseS => &["3", "4", "7", "A", "F"],
        _ => &["1", "2", "3", "4", "5", "6"],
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

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Companion2, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Companion2::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Companion2::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: the LEDs show it once set (a bar of rank LEDs for `1`
/// to `8`, all of them and a bar of file LEDs for `A` to `H`), and the machine then answers a
/// move.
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
            m.set_level(model.first_level(), level, &NEVER)
                .expect("runs");
            if *level == model.first_level() {
                // Nothing to set: Level once shows the level.
                m.press(Key::Level, 0.5, &NEVER).expect("runs");
            }
            m.leds();
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.shown_level();
            assert_eq!(shown, level.chars().next(), "{model:?}");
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
        let mut machine = Companion2::new(model, &set, levels(model)[0]);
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
}

/// The machine's own promotion, always to a queen (Ronco's interfaces): the pawn takes on d8;
/// the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::Companion2) else {
        eprintln!("no ROM for the Companion II: skipped");
        return;
    };
    let mut machine = Companion2::new(Model::Companion2, &set, "1");
    scripted(
        &mut machine,
        true,
        "d2d4 e7e5 d4e5 f8d6 e5d6 g7g6 d6c7 g8f6 c7d8q",
    );
}

/// Plays `game` (UCI moves, the machine playing White if `machine_white`) and checks the
/// machine's moves; then the game goes on with the machine's answer (after a player's move if
/// the game ends on the machine's).
fn scripted(machine: &mut Companion2, machine_white: bool, game: &str) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in game.split_whitespace().enumerate() {
        let m = if (position.turn() == Color::White) == machine_white {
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
    if (position.turn() == Color::White) != machine_white {
        let reply = player_move(&position, 0);
        position.play_unchecked(reply);
        history.push(position.clone());
    }
    let next = machine
        .find(&position, &history, &NEVER)
        .expect("a move after the game");
    assert!(position.is_legal(next));
}

/// Castlings, whose rook the program follows unseen (its squares are not pressed), on the
/// Enterprise at its first level: the player's castling long (the machine Black), the machine's
/// castling short (after its own promotion).
#[test]
fn castlings_are_followed() {
    let Some(set) = set_of(Model::EnterpriseS) else {
        eprintln!("no ROM for the Enterprise: skipped");
        return;
    };
    let mut machine = Companion2::new(Model::EnterpriseS, &set, "2");
    scripted(
        &mut machine,
        false,
        "a2a3 e7e5 c2c4 d7d5 d1c2 g8f6 b1c3 d5c4 h2h3 b8c6 g2g4 d8d7 c2e4 f6e4 b2b3 e4c3 e2e3 \
         d7d5 a3a4 d5h1 g4g5 c4b3 c1a3 c3d5 e1c1 f8a3 c1b1 h1g1",
    );
    let mut machine = Companion2::new(Model::EnterpriseS, &set, "2");
    scripted(
        &mut machine,
        true,
        "e2e4 g7g5 d2d4 b8a6 c1g5 g8h6 b1c3 h8g8 g1f3 h6f5 e4f5 f8g7 d4d5 b7b6 f1c4 f7f6 d5d6 \
         h7h6 c4g8 c7c5 g5e3 a6b8 d6e7 b8c6 e7d8q e8d8 e1g1 c6b8 g8d5",
    );
}

/// A promotion to another piece than a queen cannot be given to the program: the machine
/// refuses it (and so does not follow the game), and takes a queen's.
#[test]
fn an_underpromotion_is_refused() {
    let Some(set) = set_of(Model::Companion2) else {
        eprintln!("no ROM for the Companion II: skipped");
        return;
    };
    let mut position = Chess::default();
    for m in [
        "a2a4", "h7h6", "a4a5", "h6h5", "a5a6", "h5h4", "a6b7", "h4h3",
    ] {
        let m = UciMove::from_ascii(m.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect("legal");
        position.play_unchecked(m);
    }
    let promotion = |piece: &str| {
        UciMove::from_ascii(format!("b7a8{piece}").as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect("legal")
    };
    let mut machine = Machine::new(Model::Companion2, &set);
    assert!(machine.play(&position, promotion("n"), &NEVER).is_err());
    assert!(machine.play(&position, promotion("q"), &NEVER).is_ok());
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(1.0, &NEVER).expect("runs");
        machine
            .set_level(model.first_level(), levels(model)[0], &NEVER)
            .expect("runs");
        machine.press(Key::Play, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}
