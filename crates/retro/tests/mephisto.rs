//! The Mephisto machines with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::mephisto::{Level, Mephisto, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Move, Position};

/// The folder of the user's ROMs.
fn roms() -> Option<std::path::PathBuf> {
    std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })
}

fn rom_of(model: Model) -> Option<Vec<u8>> {
    let dir = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })?;
    let (set, _, crc) = model.rom();
    let zip = std::fs::read(dir.join(format!("{set}.zip"))).ok()?;
    rom::from_zip(&zip, crc)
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
fn game(machine: &mut Mephisto, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let machine_to_move = (position.turn() == shakmaty::Color::White) == machine_white;
        let m = if machine_to_move {
            let m = machine
                .find(&position, &history, &NEVER)
                .expect("the machine's move");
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
    for model in [Model::Rebel5, Model::Mm4, Model::Mm5] {
        let Some(rom) = rom_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Mephisto::new(model, &rom, Level::Normal(0));
        let (_, moves) = game(&mut machine, false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = Mephisto::new(model, &rom, Level::Normal(0));
        let (_, moves) = game(&mut machine, true, 6);
        eprintln!("{model:?} as White: {}", moves.join(" "));
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let Some(rom) = rom_of(Model::Mm5) else {
        eprintln!("no ROM for MM V: skipped");
        return;
    };
    let mut machine = Mephisto::new(Model::Mm5, &rom, Level::Normal(0));
    let (history, _) = game(&mut machine, false, 10);
    // Back four plies, then another move of the player's.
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

/// MM IV with its HG 440 and MM V with its HG 550 play their opening library: other moves
/// than without it.
#[test]
fn the_machines_play_from_their_opening_library_modules() {
    for (model, set) in [(Model::Mm4, "hg440"), (Model::Mm5, "hg550")] {
        let (Some(rom), Some(module)) = (
            rom_of(model),
            roms().and_then(|dir| {
                rom::load_set(&std::fs::read(dir.join(format!("{set}.zip"))).ok()?, set)
            }),
        ) else {
            eprintln!("no ROM for {model:?} or no {set}: skipped");
            continue;
        };
        // White's moves, whatever Black answers; the machine plays Black.
        let white = ["e2e4", "g1f3", "b1c3", "f1e2", "e1g1", "d2d3"];
        let answers = |machine: &mut Mephisto| {
            let mut position = Chess::default();
            let mut history = vec![position.clone()];
            let mut moves = Vec::new();
            for w in white {
                let m = w
                    .parse::<UciMove>()
                    .ok()
                    .and_then(|u| u.to_move(&position).ok())
                    .unwrap_or_else(|| player_move(&position, 0));
                position.play_unchecked(m);
                history.push(position.clone());
                let m = machine.find(&position, &history, &NEVER).expect("a move");
                moves.push(uci(m));
                position.play_unchecked(m);
                history.push(position.clone());
            }
            moves
        };
        let without = answers(&mut Mephisto::new(model, &rom, Level::Normal(1)));
        let with = answers(&mut Mephisto::new(model, &rom, Level::Normal(1)).with_module(&module));
        eprintln!("{model:?} without {set}: {}", without.join(" "));
        eprintln!("{model:?} with {set}:    {}", with.join(" "));
        assert_ne!(with, without, "the module's book is played");
    }
}

/// The machine's own promotion, read on its display after INFO 1 (`Pr d`), as Ronco's
/// interface reads it.
#[test]
fn the_machines_promotion_is_read() {
    let Some(rom) = rom_of(Model::Mm5) else {
        eprintln!("no ROM for MM V: skipped");
        return;
    };
    let game = "e2e4 a7a6 b1c3 c7c5 g1h3 d8a5 h3g5 f7f6 g5f3 a5b6 c3d5 e8d8 d5b6 g8h6 b6a8 g7g6 \
                a8b6 d7d5 b6d5 b7b5 d5f4 d8e8 f4d3 a6a5 d3c5 b8a6 f1b5 e8d8 c5a6 c8a6 b5a6 h6f5 \
                e4f5 f8h6 f3d4 h6f8 d4c6 d8e8 c6a5 h8g8 f5g6 e7e6 g6h7 e8d8";
    let mut machine = Mephisto::new(Model::Mm5, &rom, Level::Normal(0));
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
    assert_eq!(uci(last), "h7g8q");
}
