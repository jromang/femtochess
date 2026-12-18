//! Kaplan and Barnes's Turbo 16K, Tandy's 1850 and the Conquistador with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::rom;
use femtochess_retro::turbo16k::{Key, Machine, Model, Turbo16k};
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
        Model::Conquistador | Model::TeamMate => &["4", "F", "5", "6", "7", "8", "E", "B"],
        _ => &["2", "F", "3", "4", "5", "6", "8", "E", "B"],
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
fn game(machine: &mut Turbo16k, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Turbo16k::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Turbo16k::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows it (a rank's LED for `1` to `8`, a
/// file's for `A` to `H`).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(model.waking(), &NEVER).expect("runs");
        let first = model.first_level();
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(first, level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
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
        let mut machine = Turbo16k::new(model, &set, levels(model)[0]);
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

/// Plays `game` (UCI moves, the machine's at even plies, playing White) and checks the
/// machine's moves; then the game goes on with a player's move and the machine's answer.
fn scripted(machine: &mut Turbo16k, machine_white: bool, game: &str) {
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

/// Castlings on the 1850, which follows the rook unseen (its squares are not pressed): the
/// machine's (as White), and the player's (the machine White, the player castling long).
#[test]
fn castlings_are_followed() {
    let Some(set) = set_of(Model::T1850) else {
        eprintln!("no ROM for the 1850: skipped");
        return;
    };
    let mut machine = Turbo16k::new(Model::T1850, &set, "1");
    scripted(
        &mut machine,
        true,
        "e2e4 a7a6 f1c4 c7c5 g1e2 a8a7 e1g1 f7f6 b1c3 h7h5 d2d4",
    );
    let mut machine = Turbo16k::new(Model::T1850, &set, "1");
    scripted(
        &mut machine,
        true,
        "e2e4 g7g5 d2d4 b8a6 f1a6 h7h5 a6e2 b7b5 c1g5 g8f6 g5f6 h8g8 f6e5 d7d6 e2b5 c8d7 b5d7 \
         d8d7 e5g3 e8c8 d1h5 d7c6 h5f5",
    );
}

/// The machine's own promotion, its piece found as Ronco's interface finds it (the square stays
/// lit until the piece's key is pressed): the machine playing Black, its pawn takes on b1 and
/// becomes a queen; the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set_of(Model::Turbo16k) else {
        eprintln!("no ROM for the Turbo 16K: skipped");
        return;
    };
    let mut machine = Turbo16k::new(Model::Turbo16k, &set, "1");
    scripted(
        &mut machine,
        false,
        "a2a3 d7d5 c2c4 d5c4 a1a2 c8e6 g2g3 e6d5 e2e3 d5h1 d1f3 h1f3 b2b3 c4b3 e3e4 b3a2 g1h3 \
         a2b1q",
    );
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
        machine.run(model.waking(), &NEVER).expect("runs");
        let first = model.first_level();
        machine
            .set_level(first, levels(model)[0], &NEVER)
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
