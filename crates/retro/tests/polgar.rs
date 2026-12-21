//! The Mephisto machines with the two-line LCD (Schröder's Polgar, Academy, Milano, Nigel Short)
//! with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::polgar::{Key, Level, Machine, Model, Polgar};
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
    let zip = std::fs::read(dir.join(format!("{}.zip", model.set()))).ok()?;
    rom::load_set(&zip, model.set())
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
const LEVELS: [&str; 10] = [
    "NORMAL 0:05",
    "NORMAL 0:10",
    "NORMAL 0:30",
    "NORMAL 1:00",
    "NORMAL 5:00",
    "BLITZ 0:05 0:05",
    "BLITZ 0:10 0:10",
    "BLITZ 0:15 0:15",
    "BLITZ 0:30 0:30",
    "TOUR 40 IN 1:30",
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

fn game(machine: &mut Polgar, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
fn the_machines_play_games() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let (_, moves) = game(&mut Polgar::new(model, &set, LEVELS[0]), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Polgar::new(model, &set, LEVELS[0]), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// The digits of a text.
fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let fresh = Machine::new(model, &set);
        for text in LEVELS {
            let level = Level::parse(text).expect("a level");
            let mut m = fresh.clone();
            m.run(2.0, &NEVER).expect("runs");
            m.set_level(&level, &NEVER).expect("runs");
            // LEV shows the level set.
            m.press(Key::Queen, 0.5, &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.lcd_text(1);
            eprintln!("{model:?} {text:16} → {shown}");
            assert_eq!(digits(&shown), digits(text), "{model:?} {text}: {shown}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Polgar, Model::Milano, Model::NigelShort20] {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Polgar::new(model, &set, LEVELS[0]);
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

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its last one is returned.
fn replay(machine: &mut Polgar, moves: &str) -> Move {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for (ply, expected) in moves.split_whitespace().enumerate() {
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
    machine
        .find(&position, &history, &NEVER)
        .expect("the machine's last move")
}

/// The machine's own promotion, against a player who gives his pieces away
/// ([`find_a_promotion`]): on the magnet board (Polgar) and on the pressure board (Milano).
#[test]
fn the_machines_promotion_is_played() {
    let games = [
        (
            Model::Polgar,
            "d2d4 g8h6 e2e4 b8a6 c1h6 a6c5 d4c5 a7a6 h6e3 b7b5 a2a4 d7d5 a4b5 c8f5 e4f5 d8d6 \
             c5d6 a8a7 d6d7 e8d8 e3a7 a6a5 d1d5 a5a4 a7b8 a4a3 b8c7 d8c7",
            "d7d8q",
        ),
        (
            Model::Milano,
            "e2e4 b8a6 d2d4 a6c5 d4c5 g8h6 c1h6 a7a6 h6f4 b7b5 c5b6 a8a7 b6a7 d7d5",
            "a7a8q",
        ),
    ];
    for (model, game, promotion) in games {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(&mut Polgar::new(model, &set, LEVELS[0]), game);
        assert_eq!(uci(last), promotion, "{model:?}");
    }
}

/// A player who gives his pieces away: a move onto a square the machine attacks, never a
/// capture.
fn giving_move(position: &Chess) -> Move {
    let them = position.turn().other();
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let score = |m: &Move| {
        let attacked = !position
            .board()
            .attacks_to(m.to(), them, position.board().occupied())
            .is_empty();
        let piece = !matches!(m.role(), shakmaty::Role::Pawn | shakmaty::Role::King);
        i32::from(attacked) * 10 + i32::from(piece) * 5 - i32::from(m.is_capture()) * 100
    };
    let best = moves.iter().map(score).max().unwrap_or(0);
    moves
        .into_iter()
        .find(|m| score(m) == best)
        .expect("a move")
}

/// Plays the machine as White against a giving player until it promotes; prints the game.
#[test]
#[ignore = "finds the games of the promotion tests"]
fn find_a_promotion() {
    let model = std::env::var("MODEL")
        .ok()
        .and_then(|s| Model::of_set(&s))
        .unwrap_or(Model::Polgar);
    let Some(set) = set_of(model) else {
        return;
    };
    let mut machine = Polgar::new(model, &set, LEVELS[0]);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for _ in 0..200 {
        if position.is_game_over() {
            break;
        }
        let m = if position.turn() == Color::White {
            machine.find(&position, &history, &NEVER).expect("a move")
        } else {
            giving_move(&position)
        };
        moves.push(uci(m));
        eprintln!("{}", moves.join(" "));
        position.play_unchecked(m);
        history.push(position.clone());
        if m.is_promotion() {
            break;
        }
    }
}
