use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::openings::Openings;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Effect, Phase, Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Square};

use crate::{Command, Found, Language, Mark, Ui, View, figurine, format_clock, text, view};

const EN: Language = Language::En;

/// A game a power cut interrupted, the board showing something else: its screen, Resume
/// (the corrections then), or New game (the board read again: a game ready, under Home).
#[test]
fn an_interrupted_game_is_offered() {
    let t = Duration::from_secs;
    let mut s = Session::new(Settings::default());
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        t(0),
    );
    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).expect("pawn");
    board.set_piece_at(Square::E4, pawn);
    s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(1));
    let kept = s.interrupted().expect("a game in progress");

    let fix: fn(&View) -> bool = |v| matches!(v, View::FixBoard(_));
    let home: fn(&View) -> bool = |v| matches!(v, View::Home(_));
    for (choice, expected) in [(0, fix), (1, home)] {
        let mut s = Session::new(Settings::default());
        s.offer_interrupted(kept.clone());
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(10),
        );
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let View::Interrupted(v) = view(&s, &ui, "Maia", t(11)) else {
            panic!("the interrupted game's screen")
        };
        assert_eq!(v.detail, text::interrupted_detail(EN, 1, Color::White));
        let commands: Vec<Command> = v.actions.iter().map(|a| a.command).collect();
        assert_eq!(
            commands,
            [Command::ResumeInterrupted, Command::ForgetInterrupted]
        );
        ui.apply(&mut s, v.actions[choice].command, t(12));
        assert!(expected(&view(&s, &ui, "Maia", t(13))), "choice {choice}");
        if choice == 1 {
            assert_eq!(s.phase(), Phase::HumanToMove, "a game ready");
        }
    }
}

#[test]
fn figurines_and_clocks() {
    assert_eq!(figurine("Nf3", Color::White), "♘f3");
    assert_eq!(figurine("exd8=Q+", Color::Black), "exd8=♛+");
    assert_eq!(figurine("O-O", Color::White), "O-O");
    assert_eq!(format_clock(Duration::from_secs(872)), "14:32");
    assert_eq!(format_clock(Duration::from_secs(3723)), "1:02:03");
}

#[test]
fn screens_follow_the_session() {
    let mut s = Session::new(Settings::default());
    let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let t = Duration::from_millis;
    assert!(matches!(view(&s, &ui, "Maia", t(0)), View::Home(_)));

    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        t(0),
    );
    let View::Game(g) = view(&s, &ui, "Maia", t(10)) else {
        panic!("game view")
    };
    // Ready: no clock runs before the first move.
    assert_eq!(
        (g.you.detail, g.you.clock.as_str(), g.you.running),
        (
            format!("{} · {}", text::white(EN), text::to_move(EN)),
            "15:00",
            false
        )
    );

    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).expect("pawn");
    board.set_piece_at(Square::E4, pawn);
    let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(5000));
    let Some(Effect::Search { id, position, .. }) = effects.first() else {
        panic!("search")
    };
    let reply = "g8f6"
        .parse::<UciMove>()
        .expect("uci")
        .to_move(position)
        .expect("legal");
    s.on_engine_move(*id, reply, t(6000));

    let View::EngineMove(e) = view(&s, &ui, "Maia", t(6000)) else {
        panic!("engine move view")
    };
    assert_eq!(
        (e.san.as_str(), e.from_to.as_str(), e.spoken),
        ("♞f6", "g8 → f6", text::spoken(EN, position, reply))
    );
    assert_eq!(e.board.arrow, Some(((6.5, 0.5), (5.5, 2.5))));
    let g8 = &e.board.squares[6];
    assert_eq!(
        (g8.mark, g8.piece.map(|p| p.solid)),
        (Mark::Target, Some('♞'))
    );
}

#[test]
fn the_game_screen_names_the_opening() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 9);
    let (openings, _) = Openings::from_tsv("C20\tKing's Pawn Game\t1. e4 e5\n");
    ui.found(Found::Openings(openings));
    let t = Duration::from_millis;
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        t(0),
    );
    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).expect("pawn");
    board.set_piece_at(Square::E4, pawn);
    let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(10));
    let Some(Effect::Search { id, position, .. }) = effects.first() else {
        panic!("search")
    };
    let reply = "e7e5"
        .parse::<UciMove>()
        .expect("uci")
        .to_move(position)
        .expect("legal");
    s.on_engine_move(*id, reply, t(20));
    let pawn = board.remove_piece_at(Square::E7).expect("pawn");
    board.set_piece_at(Square::E5, pawn);
    s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(9000));
    let View::Game(g) = view(&s, &ui, "Maia", t(9000)) else {
        panic!("game view")
    };
    assert_eq!(g.detail, "King's Pawn Game");
    assert_eq!(ui.opening(&s).map(|o| o.eco.as_str()), Some("C20"));
}
