use crate::support::{Card, Setup};
use femtochess_core::eboard::{BoardEvent, Lost};
use femtochess_core::shakmaty::Board;
use femtochess_web::api::{Command, Confirmation, Reply, WebError};
use std::time::Duration;

fn enter(notation: &str) -> Command {
    Command::EnterMove {
        notation: notation.into(),
    }
}

#[test]
fn one_source_plays_until_a_matching_board_is_explicitly_chosen() {
    let card = Card::new("web-keyboard");
    card.add_engines();
    let mut device = Setup::on(&card).play();
    assert_eq!(device.state().keyboard, Some(false));
    assert_eq!(device.state_for(true).keyboard, None);
    assert_eq!(device.order(enter("e4")), Err(WebError::NotNow));
    assert_eq!(device.order(Command::UseKeyboard), Ok(Reply::Done));
    device.play("d2d4");
    device.tick();
    assert_eq!(device.plies(), 0);
    assert_eq!(
        device.order(Command::UseBoard),
        Err(WebError::BoardMismatch)
    );
    assert_eq!(device.order(enter("e5")), Err(WebError::IllegalMove));
    let before = device.anchor();
    assert_eq!(device.order(enter("e4")), Ok(Reply::Done));
    assert_eq!(
        device.order_for(&before, enter("e4")),
        Err(WebError::StaleGame)
    );
    device.until(|d| d.plies() == 2);
    assert!(device.players_turn());
    let pgn = device.game_pgn();
    device.send(BoardEvent::Disconnected(Lost::Unplugged));
    device.tick();
    assert_eq!(
        device.order(Command::UseBoard),
        Err(WebError::BoardDisconnected)
    );
    device.show(&Board::new());
    device.tick();
    assert_eq!(
        device.order(Command::UseBoard),
        Err(WebError::BoardMismatch)
    );
    device.show(&device.session().expected_board());
    device.tick();
    assert_eq!(device.state().keyboard, Some(true));
    assert_eq!(device.order(Command::UseBoard), Ok(Reply::Done));
    assert_eq!(device.state().keyboard, Some(false));
    assert_eq!(device.game_pgn(), pgn);
}

#[test]
fn start_without_a_board_pause_resume_and_play_by_coordinates() {
    let card = Card::new("web-no-board");
    card.add_engines();
    let mut device = Setup::without_board(&card).start();
    device.tick();
    assert_eq!(device.order(Command::UseKeyboard), Ok(Reply::Done));
    assert_eq!(device.order(Command::Pause), Ok(Reply::Done));
    assert_eq!(device.order(enter("g1f3")), Err(WebError::GamePaused));
    assert_eq!(device.order(Command::Resume), Ok(Reply::Done));
    assert_eq!(device.order(enter("g1f3")), Ok(Reply::Done));
    device.until(|d| d.plies() == 2);
    assert!(device.players_turn());
    assert!(!device.session().board_lost());
}

#[test]
fn keyboard_mate_saves_the_same_pgn_as_the_electronic_board() {
    let physical = Card::new("web-mate-physical");
    let typed = Card::new("web-mate-typed");
    let mut board = Setup::on(&physical).start();
    let mut keyboard = Setup::without_board(&typed).start();
    for device in [&mut board, &mut keyboard] {
        device.tick();
        let position = Command::Play {
            fen: "7k/8/5KQ1/8/8/8/8/8 w - - 0 1".into(),
            moves: String::new(),
            confirmed: Confirmation { paused: false },
        };
        assert_eq!(device.order(position), Ok(Reply::Done));
    }
    board.show(&board.session().expected_board());
    board.pass(Duration::ZERO);
    assert_eq!(keyboard.order(Command::UseKeyboard), Ok(Reply::Done));
    board.tick();
    keyboard.tick();
    board.play("g6g7");
    board.pass(Duration::ZERO);
    assert_eq!(keyboard.order(enter("Qg7#")), Ok(Reply::Done));
    assert_eq!(physical.game(), typed.game());
}
