//! The browser supplies a line. No tournament command plays it on the board.

use std::time::{Duration, Instant};

use femtochess_web::api::{
    Answer, Command, Reply, VintageMachine, VintageReply, VintageTurn, WebError,
};

use crate::support::{Card, Device, HANG, Setup};

fn request(device: &mut Device, machine: VintageMachine, moves: &str) -> Command {
    Command::VintageTurn(VintageTurn {
        machine,
        fen: device.anchor().fen,
        moves: moves.into(),
        opening_plies: 0,
    })
}

fn start(device: &mut Device, command: Command) -> u32 {
    match device.order(command) {
        Ok(Reply::Answer(Answer::VintageTurn(ticket))) => ticket,
        other => panic!("missing ticket: {other:?}"),
    }
}

fn result(device: &mut Device, ticket: u32) -> Result<VintageReply, WebError> {
    let begun = Instant::now();
    loop {
        match device.order(Command::VintageStatus { ticket })? {
            Reply::Answer(Answer::VintageStatus(Some(reply))) => return Ok(reply),
            Reply::Answer(Answer::VintageStatus(None)) => {
                assert!(begun.elapsed() < HANG);
                device.pass(Duration::ZERO);
                std::thread::yield_now();
            }
            other => panic!("missing answer: {other:?}"),
        }
    }
}

#[test]
fn a_replayed_line_survives_worker_expiry_without_playing_on_the_device() {
    let card = Card::new("web-duel");
    let mut device = Setup::on(&card).start();
    let before = device.anchor();
    for machine in [VintageMachine::Microchess, VintageMachine::Turochamp] {
        let turn = request(&mut device, machine, "e2e4 e7e5");
        let first = start(&mut device, turn.clone());
        let reply = result(&mut device, first).expect("a legal turn");
        assert!(reply.best.is_some());
        assert_eq!(result(&mut device, first), Ok(reply.clone()));
        device.pass(Duration::from_secs(30));
        assert_eq!(result(&mut device, first), Err(WebError::StaleTrial));
        let next = start(&mut device, turn);
        assert_ne!(first, next);
        assert_eq!(result(&mut device, first), Err(WebError::StaleTrial));
        assert_eq!(result(&mut device, next).expect("replay").best, reply.best);
        assert_eq!(device.anchor(), before);
    }
}

#[test]
fn an_illegal_line_does_not_score_as_a_resignation() {
    let card = Card::new("web-duel-line");
    let mut device = Setup::on(&card).start();
    let turn = request(&mut device, VintageMachine::Microchess, "e2e5");
    let ticket = start(&mut device, turn);
    assert_eq!(result(&mut device, ticket), Err(WebError::InvalidMoves));
}

#[test]
fn a_game_on_the_board_has_priority() {
    let card = Card::new("web-duel-play");
    let mut device = Setup::on(&card).play();
    device.play("e2e4");
    device.until(|d| d.session().game().ply_count() > 0);
    let turn = request(&mut device, VintageMachine::Turochamp, "");
    assert_eq!(device.order(turn), Err(WebError::GameInProgress));
}
