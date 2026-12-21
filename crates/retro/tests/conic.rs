//! Conic's Computer Chess with the user's ROM: `$FEMTOCHESS_ROMS`, else the
//! simulator's card (`~/.local/share/femtochess/sd/engines/retro`). Without it the tests say so
//! and pass.

use femtochess_retro::conic::{Conic, Key, MODIFIED_SET, Machine, SET};
use femtochess_retro::{machines, rom};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set(name: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let zip = std::fs::read(dir.join(format!("{name}.zip"))).ok()?;
    Some(rom::load_set(&zip, name).expect(name))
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

fn game(machine: &mut Conic, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 6] = ["1", "3", "5", "7", "9", "11"];

#[test]
fn the_two_programs_keep_distinct_identities() {
    for name in [SET, MODIFIED_SET] {
        let chip = rom::set_files(name).next().expect(name);
        assert_eq!(chip.set, name);
        assert_eq!(chip.size, 4096);
        let engine = machines::engine(name, &vec![0; chip.size]).expect(name);
        assert_eq!(engine.name(), chip.name);
    }
}

fn programs() -> impl Iterator<Item = (&'static str, Vec<u8>)> {
    [SET, MODIFIED_SET].into_iter().filter_map(|name| {
        let Some(bytes) = set(name) else {
            eprintln!("no ROM for {name}: skipped");
            return None;
        };
        Some((name, bytes))
    })
}

fn player(name: &str, bytes: &[u8]) -> Conic {
    match name {
        SET => Conic::new(bytes, LEVELS[0]),
        MODIFIED_SET => Conic::modified(bytes, LEVELS[0]),
        _ => unreachable!(),
    }
}

/// It plays both sides, at its quickest level.
#[test]
fn the_machine_plays_games() {
    for (name, set) in programs() {
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut player(name, &set), false, 12);
        eprintln!("{name} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut player(name, &set), true, 8);
        eprintln!("{name} as White: {}", moves.join(" "));
        eprintln!("{:.1?}", start.elapsed());
    }
}

/// Every level of Randy's table is taken: the machine keeps it in its memory (its LEDs draw its
/// number meanwhile).
#[test]
fn every_level_is_taken() {
    for (name, set) in programs() {
        let mut fresh = Machine::new(&set);
        fresh.run(8.0, &NEVER).expect("runs");
        fresh.press(Key::Clear, 1.0, &NEVER).expect("runs");
        for level in LEVELS {
            let mut m = fresh.clone();
            let n = level.parse().expect("a number");
            m.set_level(n, &NEVER).expect("runs");
            assert_eq!(m.level(), n, "{name} level {level}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for (name, set) in programs() {
        let mut machine = player(name, &set);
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

/// The emulation's speed, in release mode: the machine thinking as White for 30 seconds of its
/// time (`cargo test --release --test conic speed -- --ignored --nocapture`).
#[test]
#[ignore]
fn speed() {
    use femtochess_retro::follow::Hands;
    let Some(set) = set(SET) else {
        eprintln!("no ROM: skipped");
        return;
    };
    let mut m = Machine::new(&set);
    m.run(8.0, &NEVER).expect("runs");
    m.press(Key::Clear, 1.0, &NEVER).expect("runs");
    m.go(&NEVER).expect("runs");
    let start = std::time::Instant::now();
    m.run(30.0, &NEVER).expect("runs");
    let host = start.elapsed().as_secs_f64();
    eprintln!("{:.0}× real time", 30.0 / host);
}

/// Plays the game `moves` (UCI) with the machine as `side`: its moves must be the game's, and
/// its next one is returned.
fn replay(machine: &mut Conic, side: Color, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
        let m = if position.turn() == side {
            let m = machine
                .find_within(&position, &history, 120.0, &NEVER)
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
    assert_eq!(position.turn(), side);
    let reply = machine
        .find_within(&position, &history, 120.0, &NEVER)
        .expect("the machine's last move");
    assert!(position.is_legal(reply));
    reply
}

/// The machine's own promotion (always to a queen).
#[test]
fn the_machines_promotion_is_followed() {
    for (name, set) in programs() {
        let mut machine = player(name, &set);
        let game = "d2d4 e7e5 d4e5 g8f6 c1g5 f8d6 e5d6 d8e7 d6e7 h8f8";
        let m = replay(&mut machine, Color::White, game);
        assert_eq!(uci(m), "e7f8q");
    }
}

/// The rook's LEDs must not hide the castle after the king leaves e8.
/// In the first line both f8 and g8 are legal king destinations after 7.Rb1.
#[test]
fn the_machine_castles_and_continues_playing() {
    for (name, set) in programs() {
        for game in [
            "c2c4 e7e5 g1h3 b8c6 e2e3 d8f6 b1c3 f8e7 d1g4 g8h6 g4e6 f6e6 a1b1 e8g8 d2d3",
            "b1a3 d7d5 e2e4 d5e4 c2c3 d8d5 a3b1 c8e6 d1e2 b8c6 d2d4 e8c8 e2g4",
        ] {
            replay(&mut player(name, &set), Color::Black, game);
        }
    }
}
