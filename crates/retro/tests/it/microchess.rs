//! MicroChess through the adapter plays as on a KIM-1 driven at its keypad, as the manual says.

use crate::support::keyed::uci;
use femtochess_engines::StopFlag;
use femtochess_retro::microchess::{
    KEY_C, KEY_E, KEY_F, KEY_PC, Kim1, Level, MicroChess, from_micro, to_micro,
};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

/// The keys of a move: from and to, two octal digits each, then F.
fn keys(m: Move, computer: Color) -> Vec<u8> {
    let (from, to) = (
        to_micro(m.from().expect("a board move"), computer),
        to_micro(m.to(), computer),
    );
    vec![from >> 4, from & 7, to >> 4, to & 7, KEY_F]
}

/// The player's move: the first plain legal move in UCI order after a little shuffling by the
/// ply, so that the game wanders (no castling, en passant or promotion, which the keypad enters
/// in several steps).
fn player_move(position: &Chess, ply: usize) -> Move {
    let mut moves: Vec<Move> = position
        .legal_moves()
        .into_iter()
        .filter(|m| {
            matches!(
                m,
                Move::Normal {
                    promotion: None,
                    ..
                }
            )
        })
        .collect();
    moves.sort_by_key(|m| UciMove::from_standard(*m).to_string());
    moves[(ply * 7) % moves.len()]
}

/// The same game through the keypad and through the adapter, `computer` playing one side, the
/// player's moves from `player` (UCI), else shuffled.
fn same_game(computer: Color, plies: usize, player: &[&str]) -> Vec<String> {
    let mut played = Vec::new();
    let mut theirs = player.iter();
    let mut kim = Kim1::new();
    kim.press(if computer == Color::White {
        &[KEY_C][..]
    } else {
        &[KEY_C, KEY_E][..]
    });
    kim.run(&StopFlag::new()).expect("waits for a key");
    let mut adapter = MicroChess::new(Level::Normal);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for ply in 0..plies {
        if position.is_game_over() {
            break;
        }
        let m = if position.turn() == computer {
            kim.press(&[KEY_PC]);
            kim.run(&StopFlag::new()).expect("a move");
            let [_, from, to] = kim.display();
            let (from, to) = (
                from_micro(from, computer).expect("from"),
                from_micro(to, computer).expect("to"),
            );
            // A castling shows the king's move.
            let target = |m: &Move| match *m {
                Move::Castle { king, rook } => shakmaty::Square::from_coords(
                    shakmaty::CastlingSide::from_queen_side(rook < king).king_to_file(),
                    computer.backrank(),
                ),
                _ => m.to(),
            };
            let by_keys = position
                .legal_moves()
                .into_iter()
                .find(|m| m.from() == Some(from) && target(m) == to)
                .expect("a legal move");
            let by_adapter = adapter
                .find(&position, &history, &StopFlag::new())
                .expect("no failure")
                .expect("the adapter's move");
            assert_eq!(uci(by_adapter), uci(by_keys), "ply {ply}");
            // The program moves only its king when it castles: the rook is moved for it.
            if let Move::Castle { king, rook } = by_keys {
                let side = shakmaty::CastlingSide::from_queen_side(rook < king);
                let rook_to =
                    shakmaty::Square::from_coords(side.rook_to_file(), computer.backrank());
                let (from, to) = (to_micro(rook, computer), to_micro(rook_to, computer));
                kim.press(&[from >> 4, from & 7, to >> 4, to & 7, KEY_F]);
                kim.run(&StopFlag::new()).expect("waits for a key");
            }
            by_keys
        } else {
            let m = match theirs.next() {
                Some(text) => text
                    .parse::<UciMove>()
                    .expect("uci")
                    .to_move(&position)
                    .expect("legal"),
                None => player_move(&position, ply),
            };
            kim.press(&keys(m, computer));
            kim.run(&StopFlag::new()).expect("waits for a key");
            m
        };
        played.push(uci(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    played
}

#[test]
fn plays_as_at_the_keypad_with_white() {
    same_game(Color::White, 24, &[]);
}

#[test]
fn plays_as_at_the_keypad_with_black() {
    same_game(Color::Black, 24, &[]);
}

#[test]
fn follows_its_opening_book_as_at_the_keypad() {
    // The book of the binary: a Giuoco Piano, the program castling in it.
    let game = same_game(
        Color::White,
        24,
        &[
            "e7e5", "b8c6", "f8c5", "g8f6", "e5d4", "c5b4", "f6e4", "e4c3",
        ],
    );
    assert_eq!(
        game[..17].join(" "),
        "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 c2c3 g8f6 d2d4 e5d4 c3d4 c5b4 b1c3 f6e4 e1g1 e4c3 b2c3"
    );
}

#[test]
fn plays_a_whole_game_against_itself() {
    let mut micro = MicroChess::new(Level::SuperBlitz);
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for _ in 0..120 {
        if position.is_game_over() {
            break;
        }
        let found = micro.find(&position, &history, &StopFlag::new());
        let Some(m) = found.expect("no failure") else {
            // It resigns, or proposes a move the rules forbid: the session ends the game.
            break;
        };
        assert!(position.is_legal(m));
        position.play_unchecked(m);
        history.push(position.clone());
    }
    assert!(
        history.len() > 20,
        "a real game: {} plies",
        history.len() - 1
    );
}
