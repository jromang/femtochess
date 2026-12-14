//! Novag's Super Expert and Super Forte with the user's ROMs: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say
//! so and pass.

use femtochess_retro::follow::Hands;
use femtochess_retro::rom;
use femtochess_retro::sexpert::{Key, Machine, Model, SuperExpert};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Role, Square};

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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0): the square pressed
/// after Set Level, quickest first.
const LEVELS: [&str; 11] = [
    "d2", "d3", "d5", "d6", "d8", "c1", "c2", "c3", "c4", "c5", "a6",
];

fn uci(m: Move) -> String {
    UciMove::from_standard(m).to_string()
}

fn parse(position: &Chess, m: &str) -> Move {
    UciMove::from_ascii(m.as_bytes())
        .expect("UCI")
        .to_move(position)
        .expect("legal")
}

/// The player's move: the first legal one in UCI order, shifted by the ply.
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    moves[(ply * 5) % moves.len()]
}

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut SuperExpert, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Every model plays both sides, at its quickest level (5 s a move).
#[test]
fn every_model_plays() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let mut machine = SuperExpert::new(model, &set, LEVELS[0]);
        let (_, moves) = game(&mut machine, false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = SuperExpert::new(model, &set, LEVELS[0]);
        let (_, moves) = game(&mut machine, true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Set Level then shows its number (`d2` is level 26).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for level in LEVELS {
            let mut m = fresh.clone();
            m.run(5.0, &NEVER).expect("runs");
            m.press(Key::NewGame, 0.6, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level, &NEVER).expect("runs");
            m.press(Key::SetLevel, 0.6, &NEVER).expect("runs");
            let shown = m.lcd_text();
            let bytes = level.as_bytes();
            let number = usize::from(bytes[0] - b'a') * 8 + usize::from(bytes[1] - b'0');
            assert!(
                shown.starts_with(&format!(" _level {number:2}")),
                "{model:?} level {level}: {shown:?}"
            );
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::SuperExpertC, Model::SuperForteC] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = SuperExpert::new(model, &set, LEVELS[0]);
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

/// Plays the game `moves` (UCI) with the machine as White if `white`: its moves must be the
/// game's, and its last one is returned.
fn replay(machine: &mut SuperExpert, white: bool, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let moves: Vec<&str> = moves.split_whitespace().collect();
    for (ply, &expected) in moves.iter().enumerate() {
        let m = if (ply % 2 == 0) == white {
            let m = machine
                .find(&position, &history, &NEVER)
                .unwrap_or_else(|| panic!("the machine's move at ply {ply}"));
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        } else {
            parse(&position, expected)
        };
        position.play_unchecked(m);
        history.push(position.clone());
    }
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion, its piece read in its board in RAM (Ronco's interface): the
/// pawn takes on g1 and becomes a queen.
#[test]
fn the_machines_promotion_is_read() {
    for model in [Model::SuperExpertC, Model::SuperForteC] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let game = "a2a3 g7g6 g1h3 f8g7 e2e3 d7d5 e3e4 c8h3 b1c3 h3e6 c3a4 d5e4 a1a2 e6a2 \
                    f2f4 e4f3 h1g1 f3f2 e1e2";
        let last = replay(&mut SuperExpert::new(model, &set, "a1"), false, game);
        assert_eq!(uci(last), "f2g1q", "{model:?}");
    }
}

/// The player's underpromotion, told with the knight's key: the program's board has a knight.
#[test]
fn the_players_underpromotion_is_told() {
    let model = Model::SuperExpertC;
    let Some(set) = set_of(model) else {
        eprintln!("no ROM for {model:?}: skipped");
        return;
    };
    let mut machine = Machine::new(model, &set);
    machine.run(5.0, &NEVER).expect("runs");
    machine.press(Key::NewGame, 0.6, &NEVER).expect("runs");
    machine.run(1.0, &NEVER).expect("runs");
    let game = "h2h4 d7d5 h4h5 c8g4 g1f3 g8f6 h5h6 e7e6 h6g7 f8g7 b2b4 b8a6 b4b5 f6e4 b5b6 \
                g7a1 f3e5 a1e5 b6c7 d8f6 c7c8n";
    let mut position = Chess::default();
    for (ply, expected) in game.split_whitespace().enumerate() {
        let m = if ply % 2 == 0 {
            let m = parse(&position, expected);
            machine.play(&position, m, &NEVER).expect("runs");
            m
        } else {
            let m = machine
                .answer(&position, &NEVER)
                .expect("the machine's move");
            assert_eq!(uci(m), expected, "ply {ply}");
            m
        };
        position.play_unchecked(m);
    }
    machine.run(1.0, &NEVER).expect("runs");
    assert_eq!(machine.program_piece(Square::C8), Some(Role::Knight));
}

/// The machine's speed: machine seconds per host second, thinking at 5 s a move.
#[test]
fn speed() {
    for model in [Model::SuperExpertA, Model::SuperExpertC, Model::SuperForteC] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        let start = std::time::Instant::now();
        machine.run(5.0, &NEVER).expect("runs");
        machine.press(Key::NewGame, 0.6, &NEVER).expect("runs");
        machine.set_level("d2", &NEVER).expect("runs");
        machine.press(Key::Go, 1.0, &NEVER).expect("runs");
        machine.run(60.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        eprintln!(
            "{model:?}: {:.0} machine seconds in {host:.2} s: {:.1}× real time",
            machine.seconds(),
            machine.seconds() / host
        );
    }
}
