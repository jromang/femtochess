//! A board that knows its own game (Saitek's OSA): logical diagrams, its declared draw.

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::eboard::{BoardEvent, BoardRequest};
use femtochess_core::game::GameEnd;
use femtochess_core::interrupted;
use femtochess_core::preferences::Preferences;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Chess, Color, Position};
use femtochess_eboard_proto::PieceCode;
use femtochess_platform::Store;
use femtochess_test_support::position;
use femtochess_ui_model::{Command, Language, View};
use femtochess_web::api::{self, Confirmation, Reply};

use crate::support::{Card, Device, Plain, Scripted, Setup};

fn codes(board: &Board) -> [PieceCode; 64] {
    codes_from_board(board, Orientation::WhiteBottom)
}

fn logical(board: &Board) -> BoardEvent {
    BoardEvent::LogicalPieces(codes(board))
}

#[test]
fn an_osa_castle_stays_on_screen_until_the_player_copies_it() {
    let card = Card::new("osa-castle");
    card.add_engines();
    let mut device = Setup::on(&card)
        .engines(|cast| cast.makers(|| Scripted::maia(&["e1g1"]), Plain::gaia))
        .start();
    let fen = "rnbqkbnr/pp3ppp/3pp3/2p5/4P3/2N2N2/PPPPBPPP/R1BQK2R b KQkq - 1 4";
    let mut game = position(fen);
    device.send(logical(game.board()));
    device.tick();
    let play = api::Command::Play {
        fen: fen.into(),
        moves: String::new(),
        confirmed: Confirmation { paused: false },
    };
    assert_eq!(device.order(play), Ok(Reply::Done));
    let knight: UciMove = "g8f6".parse().expect("knight move in UCI");
    game.play_unchecked(knight.to_move(&game).expect("4...Nf6 should be legal"));
    device.send(logical(game.board()));
    device.until(Device::engine_moved);
    let View::EngineMove(view) = device.view() else {
        panic!("the screen should announce the castle");
    };
    assert_eq!(view.san, "O-O");
    device.send(logical(game.board()));
    device.tick();
    assert!(device.engine_moved());
    device.send(logical(&device.session().expected_board()));
    device.until(Device::players_turn);
    assert!(
        device
            .session()
            .game()
            .moves()
            .last()
            .is_some_and(|mv| mv.is_castle())
    );
}

#[test]
fn the_osa_draw_shows_and_saves_the_last_move_of_the_repetition() {
    let card = Card::new("osa-draw");
    card.add_engines();
    let language = Language::It;
    card.prefer(&Preferences {
        language: language.code().into(),
        ..Preferences::default()
    });
    let setup =
        Setup::on(&card).engines(|cast| cast.makers(|| Scripted::maia(&["f3e3"]), Plain::gaia));
    let store = setup.store.clone();
    let mut device = setup.start();
    // The Renaissance position after 50.a4. Maia plays White.
    let start = "8/8/1p6/p1p1k2p/P1P4P/1P2K3/8/8 b - - 0 50";
    let moves = ["e5f5", "e3f3", "f5e5", "f3e3", "e5f5", "e3f3"];
    let mut position = position(start);
    let mut played = |uci: &str| {
        let uci: UciMove = uci.parse().expect("UCI");
        position.play_unchecked(uci.to_move(&position).expect("legal"));
        position.board().clone()
    };
    let shown = moves.map(&mut played);
    device.send(logical(shown.last().expect("moves")));
    device.tick();
    let go_on = api::Command::Play {
        fen: start.into(),
        moves: moves.join(" "),
        confirmed: Confirmation { paused: false },
    };
    assert_eq!(device.order(go_on), Ok(Reply::Done));
    assert_eq!(device.session().human(), Color::Black);
    device.send(logical(&played("f5e5")));
    device.until(Device::engine_moved);
    device.send(logical(&device.session().expected_board()));
    device.send(BoardEvent::Draw);
    device.tick();
    assert_eq!(device.session().phase(), Phase::Over(GameEnd::Draw));
    assert!(device.session().clock().running().is_none());
    assert!(store.get(interrupted::KEY).is_none());
    let View::Game(view) = device.view() else {
        panic!("game screen");
    };
    assert!(view.game_over);
    assert_eq!(view.detail, language.text("game-end-draw"));
    let pgn = card.game();
    assert!(pgn.contains("[Result \"1/2-1/2\"]"), "{pgn}");
    assert!(pgn.trim_end().ends_with("54. Ke3 1/2-1/2"), "{pgn}");
}

#[test]
fn flipping_an_osa_diagram_plays_black_without_rotating_the_moves() {
    let card = Card::new("osa-flip");
    card.add_engines();
    let mut device = Setup::on(&card).start();
    device.send(logical(&Board::new()));
    device.until(Device::players_turn);
    device.touch(Command::OpenSetup);
    device.touch(Command::ToggleCastling(0));
    device.touch(Command::FlipBoard);
    let View::Setup(setup) = device.view() else {
        panic!("setup view");
    };
    let white = |square: usize| setup.board.squares[square].piece.expect("a rook").white;
    assert!(white(0), "h1");
    assert!(!white(63), "a8");
    assert!(!setup.castling[0].selected);
    assert!(setup.castling[1..].iter().all(|c| c.selected));
    device.touch(Command::ToggleCastling(0));
    device.touch(Command::StartFromSetup);
    assert_eq!(device.session().human(), Color::Black);
    assert_eq!(device.session().game().current(), &Chess::default());
    device.until(Device::engine_moved);
    let Phase::EngineMoveToPlay(mv) = device.session().phase() else {
        panic!("white opening");
    };
    assert!(device.requests.try_iter().any(|request| request
        == BoardRequest::EngineMove {
            mv,
            before: Box::new(codes(&Board::new())),
            flip_opening: true,
        }));
    device.send(logical(&device.session().expected_board()));
    device.until(Device::players_turn);
    let mut position = device.session().game().current().clone();
    assert_eq!(position.turn(), Color::Black);
    position.play_unchecked(position.legal_moves()[0]);
    device.send(logical(position.board()));
    device.until(|device| device.plies() == 2);
    assert_eq!(device.session().game().current(), &position);
}
