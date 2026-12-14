//! Frans Morsch's single-chip program (Mephisto Europa, Sphinx Chess Professor, Yeno 416 XL)
//! with the user's ROMs: `$FEMTOCHESS_ROMS`, else the simulator's card
//! (`~/.local/share/femtochess/sd/engines/retro`). Without them the tests say so and pass.

use femtochess_retro::europa::{self, Key, Machine, Model, Morsch};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position, Square};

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
        Model::Europa => &["a2", "a3", "a4", "a5", "a6", "a7", "a8"],
        Model::Professor => &["a4", "a5", "a7", "a8", "b2"],
        Model::Yeno416Xl => &["a4", "a5", "a7", "a8", "b3", "b4"],
    }
}

/// The level of a minute a move.
fn minute_level(model: Model) -> &'static str {
    match model {
        Model::Europa => "a5",
        _ => "a8",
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
fn game(machine: &mut Morsch, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
        let (_, moves) = game(&mut Morsch::new(model, &set, first), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Morsch::new(model, &set, first), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}

/// Every level of the table is taken: Level then shows its square on the LEDs.
#[test]
fn every_level_is_taken() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut fresh = Machine::new(model, &set);
        fresh.run(europa::WAKING, &NEVER).expect("runs");
        for level in levels(model) {
            let mut m = fresh.clone();
            m.set_level(level, &NEVER).expect("runs");
            m.run(1.0, &NEVER).expect("runs");
            m.press(Key::Level, 0.5, &NEVER).expect("runs");
            m.leds();
            m.run(0.5, &NEVER).expect("runs");
            let shown = m.shown_level().map(|s| s.to_string());
            assert_eq!(shown.as_deref(), Some(*level), "{model:?}");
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
        let mut machine = Morsch::new(model, &set, levels(model)[0]);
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

/// The game up to the machine's promotion (its moves as it plays them at its quickest level):
/// the player offers pawns that lead a white pawn to the last rank.
fn promotion_game(model: Model) -> (&'static str, &'static str) {
    match model {
        Model::Professor => (
            "d2d4 c7c5 g1f3 e7e5 d4e5 d7d6 e2e4 d6d5 e4d5 f7f6 e5e6 g8e7 f1b5 e7c6 d5c6 h8g8 \
             c6b7 d8d7",
            "b7c8q",
        ),
        _ => ("e2e4 d7d5 e4d5 c7c6 d5c6 g8f6 c6b7 b8d7", "b7a8q"),
    }
}

/// The machine's own promotion, its piece read (Europa: its status LED; Professor: its LCD;
/// 416 XL: its piece keys tried); the game goes on.
#[test]
fn the_machines_promotion_is_read() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Morsch::new(model, &set, levels(model)[0]);
        let (game, promotion) = promotion_game(model);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for (ply, expected) in game.split_whitespace().enumerate() {
            let m = if ply % 2 == 0 {
                let m = machine
                    .find(&position, &history, &NEVER)
                    .unwrap_or_else(|| panic!("{model:?}: the machine's move at ply {ply}"));
                assert_eq!(uci(m), expected, "{model:?}: ply {ply}");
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
        let m = machine
            .find(&position, &history, &NEVER)
            .expect("the machine's promotion");
        assert_eq!(uci(m), promotion, "{model:?}");
        position.play_unchecked(m);
        history.push(position.clone());
        let reply = player_move(&position, 0);
        position.play_unchecked(reply);
        history.push(position.clone());
        let next = machine
            .find(&position, &history, &NEVER)
            .unwrap_or_else(|| panic!("{model:?}: a move after the promotion"));
        assert!(position.is_legal(next));
    }
}

/// The machine's speed: machine seconds per host second while it thinks (a minute a move).
#[test]
fn speed() {
    for model in Model::ALL {
        let Some(set) = set_of(model) else {
            eprintln!("no ROM for {model:?}: skipped");
            continue;
        };
        let mut machine = Machine::new(model, &set);
        machine.run(europa::WAKING, &NEVER).expect("runs");
        machine
            .set_level(minute_level(model), &NEVER)
            .expect("runs");
        machine.run(0.5, &NEVER).expect("runs");
        machine.press_square(Square::H2, 1.0, &NEVER).expect("runs");
        machine.run(0.5, &NEVER).expect("runs");
        machine.press_square(Square::H4, 1.0, &NEVER).expect("runs");
        let (start, seconds) = (std::time::Instant::now(), machine.seconds());
        machine.run(40.0, &NEVER).expect("runs");
        let host = start.elapsed().as_secs_f64();
        let thought = machine.seconds() - seconds;
        eprintln!(
            "{model:?}: {thought:.0} machine seconds in {host:.2} s: {:.1}× real time",
            thought / host
        );
    }
}
