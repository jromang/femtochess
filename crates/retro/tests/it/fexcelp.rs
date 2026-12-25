//! The Excellence family.

use crate::support::keyed::{NEVER, player_move, uci};
use crate::support::roms;
use femtochess_retro::fidelity::{Fidelity, Model};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Position};

/// A game: the machine plays `machine_white`'s side, the player the other; the moves in UCI.
fn game(machine: &mut Fidelity, machine_white: bool, plies: usize) -> (Vec<Chess>, Vec<String>) {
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
#[ignore = "needs the ROMs"]
fn the_machine_plays_games() {
    let rom = roms::load("fexcelp");
    let start = std::time::Instant::now();
    let mut machine = Fidelity::new(Model::ParExcellence, &rom, 6);
    let (_, moves) = game(&mut machine, false, 16);
    eprintln!("as Black: {}", moves.join(" "));
    let mut machine = Fidelity::new(Model::ParExcellence, &rom, 6);
    let (_, moves) = game(&mut machine, true, 8);
    eprintln!("as White: {}", moves.join(" "));
    eprintln!("{:.1?}", start.elapsed());
}

#[test]
#[ignore = "needs the ROMs"]
fn a_takeback_goes_back_to_the_machine_as_it_was() {
    let rom = roms::load("fexcelp");
    let mut machine = Fidelity::new(Model::ParExcellence, &rom, 6);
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

/// A mate found is announced: the c-file LED flashes and the machine waits for Clear before it
/// plays (without Clear it would wait for ever). Here after 1.f3 e5 2.g4: ...Qh4#.
#[test]
#[ignore = "needs the ROMs"]
fn an_announcement_is_cleared() {
    let rom = roms::load("fexcelp");
    let mut machine = Fidelity::new(Model::ParExcellence, &rom, 6);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    let mut replies = Vec::new();
    for ours in ["f2f3", "g2g4"] {
        let m = UciMove::from_ascii(ours.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect("legal");
        position.play_unchecked(m);
        history.push(position.clone());
        let reply = machine
            .find(&position, &history, &NEVER)
            .expect("the machine's reply");
        replies.push(uci(reply));
        position.play_unchecked(reply);
        history.push(position.clone());
    }
    assert_eq!(replies, ["e7e5", "d8h4"]);
    assert!(position.is_checkmate());
}

/// Every model plays both sides at its quickest level of the menu (5 s a move).
#[test]
#[ignore = "needs the ROMs"]
fn every_model_plays() {
    for model in Model::ALL {
        let set = roms::load(model.set());
        let start = std::time::Instant::now();
        let quickest = match model {
            Model::Excellence => 1,
            Model::ExcellenceEp12 | Model::ExcellenceEp12a => 2,
            _ => 6,
        };
        let (_, moves) = game(&mut Fidelity::new(model, &set, quickest), false, 12);
        eprintln!("{model:?} as Black: {}", moves.join(" "));
        let (_, moves) = game(&mut Fidelity::new(model, &set, quickest), true, 8);
        eprintln!("{model:?} as White: {}", moves.join(" "));
        eprintln!("{model:?}: {:.1?}", start.elapsed());
    }
}
