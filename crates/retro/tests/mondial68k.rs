//! The Mondial 68000XL, Lang's Dallas program on a board of buttons, with the user's ROMs:
//! `$FEMTOCHESS_ROMS`, else the simulator's card (`~/.local/share/femtochess/sd/engines/retro`).
//! Without them the tests say so and pass.

use femtochess_retro::mondial68k::{self, Machine, Mondial68k};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn set() -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let zip = std::fs::read(dir.join("mondl68k.zip")).ok()?;
    rom::load_set(&zip, "mondl68k")
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first, as
/// typed after LEV.
const LEVELS: [&str; 9] = [
    "1",
    "2",
    "3",
    "4",
    "5",
    "7 00:05:00",
    "7 00:15:00",
    "7 00:30:00",
    "6",
];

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

fn game(machine: &mut Mondial68k, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
    let Some(set) = set() else {
        eprintln!("no ROM for the Mondial 68000XL: skipped");
        return;
    };
    let start = std::time::Instant::now();
    let (_, moves) = game(&mut Mondial68k::new(&set, LEVELS[0]), false, 12);
    eprintln!("as Black: {}", moves.join(" "));
    let (_, moves) = game(&mut Mondial68k::new(&set, LEVELS[0]), true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

/// Every level of the table is taken: the machine is back to its game (`PLAy`) once it is
/// typed.
#[test]
fn every_level_is_taken() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Mondial 68000XL: skipped");
        return;
    };
    let fresh = Machine::new(&mondial68k::image(&set));
    for level in LEVELS {
        let mut m = fresh.clone();
        m.run(2.0, &NEVER).expect("runs");
        m.set_level(level, &NEVER).expect("runs");
        let mut seen = Vec::new();
        for _ in 0..8 {
            m.run(0.1, &NEVER).expect("runs");
            seen.push(m.display_text());
        }
        eprintln!("level {level:12} → {}", seen.join(" "));
        assert!(seen.iter().any(|d| d == "PLAy"), "level {level}: {seen:?}");
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Mondial 68000XL: skipped");
        return;
    };
    let mut machine = Mondial68k::new(&set, "1");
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

/// The machine's own promotion, its piece asked after the move (INFO 1, `Pr d`), as Ronco's
/// interface asks it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(set) = set() else {
        eprintln!("no ROM for the Mondial 68000XL: skipped");
        return;
    };
    let game = "d2d4 d7d5 g1f3 c7c6 c2c4 g8f6 d1b3 e7e6 g2g3 d8d6 b1c3 e8d8 f3e5 b7b6 e5f7 d8e8 \
                f7d6 e8d8 d6f7 d8e8 f7h8 f8c5 d4c5 e8f8 c5b6 a7a5 b6b7 f6g8 b3a3 f8e8";
    let mut machine = Mondial68k::new(&set, LEVELS[0]);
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
    let last = machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move");
    assert_eq!(uci(last), "b7c8q");
}

/// The machine's speed while it thinks, over its first moves as Black at its second level:
/// machine seconds and instructions per second of this computer.
#[test]
#[ignore = "a measure: cargo test --release -- --ignored speed"]
fn speed() {
    use femtochess_retro::follow::Hands;
    let Some(set) = set() else {
        eprintln!("no ROM for the Mondial 68000XL: skipped");
        return;
    };
    let mut m = Machine::new(&mondial68k::image(&set));
    m.run(2.0, &NEVER).expect("runs");
    m.set_level(LEVELS[1], &NEVER).expect("runs");
    let mut position = Chess::default();
    let (mut host, mut machine, mut instructions) = (0.0, 0.0, 0);
    for ply in 0..16 {
        let mv = if ply % 2 == 0 {
            let mv = player_move(&position, ply);
            m.play(&position, mv, &NEVER).expect("runs");
            mv
        } else {
            let (seconds, count) = (m.seconds(), m.instructions());
            let start = std::time::Instant::now();
            let mv = m.answer(&position, &NEVER).expect("a move");
            host += start.elapsed().as_secs_f64();
            machine += m.seconds() - seconds;
            instructions += m.instructions() - count;
            mv
        };
        position.play_unchecked(mv);
    }
    eprintln!(
        "{:.1}× real time, {:.1} M instructions/s ({machine:.0} s of the machine)",
        machine / host,
        instructions as f64 / host / 1e6
    );
}

/// Plays a game against the machine as White until it promotes, the player's moves `$SCRIPT`
/// (UCI) while they are legal, then the first legal one in UCI order shifted by the ply;
/// prints the game.
#[test]
#[ignore = "exploration: SCRIPT"]
fn hunt_promotion() {
    let set = set().expect("the ROM");
    let script = std::env::var("SCRIPT").unwrap_or_default();
    let mut script = script.split_whitespace();
    let mut machine = Mondial68k::new(&set, LEVELS[0]);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..120 {
        if position.is_game_over() {
            break;
        }
        let m = if ply % 2 == 0 {
            machine.find(&position, &history, &NEVER).expect("a move")
        } else {
            script
                .next()
                .and_then(|s| UciMove::from_ascii(s.as_bytes()).ok())
                .and_then(|u| u.to_move(&position).ok())
                .unwrap_or_else(|| player_move(&position, ply))
        };
        moves.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
        if m.is_promotion() && ply % 2 == 0 {
            break;
        }
    }
    eprintln!("{}", moves.join(" "));
}

#[test]
#[ignore = "exploration: KEYS (LEV ENT CL INFO 0-9, *e2 presses, W2 waits)"]
fn explore() {
    use femtochess_retro::mephisto::Key;
    let set = set().expect("the ROM");
    let mut m = Machine::new(&mondial68k::image(&set));
    m.run(2.0, &NEVER).expect("runs");
    eprintln!("{:6.2} {}", m.seconds(), m.display_text());
    for k in std::env::var("KEYS").unwrap_or_default().split_whitespace() {
        if let Some(seconds) = k.strip_prefix('W') {
            for _ in 0..seconds.parse::<u32>().expect("seconds") * 4 {
                m.run(0.25, &NEVER).expect("runs");
                let (files, ranks) = m.take_lit();
                eprintln!(
                    "{:6.2} {} {files:08b} {ranks:08b}",
                    m.seconds(),
                    m.display_text()
                );
            }
            continue;
        }
        if let Some(square) = k.strip_prefix('*') {
            let square: shakmaty::Square = square.parse().expect("a square");
            m.press_square(square, 1.0, &NEVER).expect("runs");
        } else {
            let key = match k {
                "LEV" => Key::Lev,
                "ENT" => Key::Ent,
                "CL" => Key::Cl,
                "INFO" => Key::Info,
                "POS" => Key::Pos,
                "MEM" => Key::Mem,
                d => Key::digit(d.parse().expect("a digit")),
            };
            m.press(key, 0.5, &NEVER).expect("runs");
        }
        let (files, ranks) = m.take_lit();
        eprintln!(
            "{k:5} {:6.2} {} {:?} {files:08b} {ranks:08b}",
            m.seconds(),
            m.display_text(),
            m.display()
        );
    }
}
