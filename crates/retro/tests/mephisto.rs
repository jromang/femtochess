//! The Mephisto modular machines (B&P, MM II, Nona, Rebel 5.0, MM IV, MM V) with the user's
//! ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::mephisto::{Key, Level, Machine, Mephisto, Model};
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
    let set = model.set();
    let zip = std::fs::read(roms()?.join(format!("{set}.zip"))).ok()?;
    rom::load_set(&zip, set)
}

/// Randy's levels for PicoChess (RandyR99/mame_for_picochess, GPL-3.0), quickest first.
fn levels(model: Model) -> &'static [&'static str] {
    match model {
        Model::Bup | Model::BupA | Model::BupB | Model::BupP | Model::Bup25 => &[
            "bl 3", "bl 4", "bl 5", "bl 6", "pl 1", "pl 2", "pl 4", "pl 5", "pl 3",
        ],
        Model::Mm2
        | Model::Mm2a
        | Model::Mm2b
        | Model::Mm2c
        | Model::Mm2d
        | Model::Mm2e
        | Model::Mm2f => &["2", "3", "4", "5", "6", "9", "7", "8"],
        Model::Mm2Nona | Model::Rebel5 | Model::Rebel5a | Model::Rebel5b => {
            &["1", "2", "3", "4", "5", "7", "8", "6"]
        }
        Model::Mm4Rebel => &["1", "2", "8 030", "4", "5", "8 300", "8 600", "6"],
        _ => &[
            "le 1", "le 2", "le 3", "le 4", "le 5", "le 7", "bl 1", "bl 4", "bl 6", "bl 7", "le 6",
        ],
    }
}

fn level(text: &str) -> Level {
    Level::parse(text).expect("a level")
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
        let Some(rom) = rom_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let start = std::time::Instant::now();
        let quickest = level(levels(model)[0]);
        let mut machine = Mephisto::new(model, &rom, quickest);
        let (_, moves) = game(&mut machine, false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let mut machine = Mephisto::new(model, &rom, quickest);
        let (_, moves) = game(&mut machine, true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// LEV shows the level set: `LE 3`, `bL 4`, `PL 2` (MM IV's and MM V's blitz levels: LEV
/// twice).
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(rom) = rom_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let bup = levels(model)[0].starts_with("bl");
        let fresh = Machine::new(model, &rom);
        for &text in levels(model) {
            let mut m = fresh.clone();
            m.run(1.0, &NEVER).expect("runs");
            m.set_level(level(text), &NEVER).expect("runs");
            m.run(0.5, &NEVER).expect("runs");
            m.press(Key::Lev, 1.0, &NEVER).expect("runs");
            if !bup && matches!(level(text), Level::Blitz(_)) {
                m.press(Key::Lev, 1.0, &NEVER).expect("runs");
            }
            let shown = m.display_text();
            eprintln!("{model:?} {text:6} → {shown}");
            let expected = match level(text) {
                Level::Normal(n) => format!("LE {n}"),
                Level::Blitz(n) => format!("bL {n}"),
                Level::Play(n) => format!("PL {n}"),
                Level::Seconds(_) => "LE 8".to_string(),
            };
            assert_eq!(shown, expected, "{model:?} {text}");
        }
    }
}

#[test]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    for model in [Model::Mm5, Model::Mm2, Model::Bup] {
        let Some(rom) = rom_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Mephisto::new(model, &rom, level(levels(model)[0]));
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

/// Plays the game `moves` (UCI) with the machine as White: its moves must be the game's, and
/// its last one is returned.
fn replay(machine: &mut Mephisto, moves: &str) -> Move {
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
    let last = replay(&mut Mephisto::new(Model::Mm5, &rom, Level::Normal(0)), game);
    assert_eq!(uci(last), "h7g8q");
}

/// The promotion of the B&P and MM II, which show it on the display (`Pr d`) and its two
/// squares on the board, against a player who gives his pieces away ([`find_a_promotion`]).
#[test]
fn the_promotion_shown_on_the_display_is_read() {
    let game = "c2c4 b7b5 c4b5 b8a6 b5a6 c8b7 a6b7 a8c8";
    for model in [Model::Mm2, Model::Bup] {
        let Some(rom) = rom_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let last = replay(
            &mut Mephisto::new(model, &rom, level(levels(model)[0])),
            game,
        );
        assert_eq!(uci(last), "b7c8q", "{model:?}");
    }
}

/// A player who gives his pieces away to the machine's pawns (never a check that would stop
/// them), else onto a square it attacks; never a capture.
fn giving_move(position: &Chess) -> Move {
    let them = position.turn().other();
    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
    moves.sort_by_key(|m| uci(*m));
    let score = |m: &Move| {
        let attackers = position
            .board()
            .attacks_to(m.to(), them, position.board().occupied());
        let attacked = !attackers.is_empty();
        let king = position.board().king_of(position.turn());
        let check = king.is_some_and(|k| shakmaty::attacks::pawn_attacks(them, m.to()).contains(k));
        let to_pawn = !(attackers & position.board().pawns()).is_empty() && !check;
        let piece = !matches!(m.role(), shakmaty::Role::Pawn | shakmaty::Role::King);
        i32::from(to_pawn) * 20 + i32::from(attacked) * 10 + i32::from(piece) * 5
            - i32::from(m.is_capture()) * 100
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
        .unwrap_or(Model::Mm2);
    let Some(rom) = rom_of(model) else {
        return;
    };
    let mut machine = Mephisto::new(model, &rom, level(levels(model)[0]));
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut moves = Vec::new();
    for _ in 0..200 {
        if position.is_game_over() {
            break;
        }
        let m = if position.turn() == shakmaty::Color::White {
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
