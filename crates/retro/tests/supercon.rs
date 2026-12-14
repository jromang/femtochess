//! The Novag machines with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::novag::{Key, Machine, Model, Novag};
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

fn rom() -> Option<Vec<u8>> {
    set_of(Model::SuperConstellation)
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

const NEVER: fn() -> bool = || false;

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Novag, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

#[test]
fn the_machine_plays_games() {
    let Some(rom) = rom() else {
        eprintln!("no ROM for the Super Constellation: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let mut machine = Novag::new(Model::SuperConstellation, &rom, 1);
    let (_, moves) = game(&mut machine, false, 16);
    eprintln!("as Black: {}", moves.join(" "));
    let mut machine = Novag::new(Model::SuperConstellation, &rom, 1);
    let (_, moves) = game(&mut machine, true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(rom) = rom() else {
        eprintln!("no ROM for the Super Constellation: skipped");
        return;
    };
    let mut machine = Novag::new(Model::SuperConstellation, &rom, 1);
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

/// Every model plays both sides, at its quickest level.
#[test]
fn every_model_plays() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Novag::new(model, &set, 1), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Novag::new(model, &set, 1), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the Constellation 3.6 (1986)'s table (Randy's for PicoChess,
/// RandyR99/mame_for_picochess, GPL-3.0: 5 s a move to 40 moves in 2 hours) is taken: Set Level
/// then lights as many rank LEDs.
#[test]
fn every_level_of_the_constellation_36a_is_taken() {
    let model = Model::Constellation36a;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let fresh = Machine::new(model, &set);
    for level in 1..=7u8 {
        let mut m = fresh.clone();
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::NewGame, 1.0, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        m.run(1.0, &NEVER).expect("runs");
        m.press(Key::SetLevel, 0.5, &NEVER).expect("runs");
        m.leds();
        m.run(0.5, &NEVER).expect("runs");
        assert_eq!(m.leds().ranks().len(), usize::from(level), "level {level}");
    }
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn the_constellation_36as_speed() {
    let model = Model::Constellation36a;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Machine::new(model, &set);
    let start = std::time::Instant::now();
    machine.run(1.0, &NEVER).expect("runs");
    machine.press(Key::NewGame, 1.0, &NEVER).expect("runs");
    machine.set_level(1, &NEVER).expect("runs");
    machine.press(Key::Go, 1.0, &NEVER).expect("runs");
    machine.run(60.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!(
        "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
        machine.seconds(),
        machine.seconds() / host
    );
}

/// Super Sensor IV moves a castling's rook by itself: only the king's squares are pressed,
/// and it follows the game on.
#[test]
fn the_super_sensor_follows_a_castling() {
    let Some(set) = set_of(Model::SuperSensor4) else {
        eprintln!("no ROM for the Super Sensor IV: skipped");
        return;
    };
    let mut machine = Novag::new(Model::SuperSensor4, &set, 1);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    let plan = ["e2e4", "g1f3", "f1c4", "e1g1", "d2d3", "b1c3"];
    for ours in plan {
        let wanted = UciMove::from_ascii(ours.as_bytes())
            .ok()
            .and_then(|u| u.to_move(&position).ok());
        let m = wanted.unwrap_or_else(|| player_move(&position, moves.len()));
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
        let reply = machine
            .find(&position, &history, &NEVER)
            .unwrap_or_else(|| panic!("the machine's move after {}", moves.join(" ")));
        moves.push(uci(reply));
        position.play_unchecked(reply);
        history.push(position.clone());
    }
    eprintln!("{}", moves.join(" "));
    assert!(moves.iter().any(|m| m == "e1g1"), "castled: {moves:?}");
}
