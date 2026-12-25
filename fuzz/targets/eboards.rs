//! What an electronic chessboard sends. The first byte says which board; then pieces of what it
//! sent, each after its length, as a link cuts them.
#![no_main]

use std::time::Duration;

use femtochess_eboard_proto::certabo::Certabo;
use femtochess_eboard_proto::chesslink::ChessLink;
use femtochess_eboard_proto::chessnut::Chessnut;
use femtochess_eboard_proto::pegasus::PegasusBoard;
use femtochess_eboard_proto::saitek_osa::Osa;
use femtochess_eboard_proto::{EBoardHost, Field, Protocol, Reading};
use femtochess_platform::usb::hid_output_reports;
use libfuzzer_sys::fuzz_target;

/// The pieces of `data`.
fn cut(mut data: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let (&length, rest) = data.split_first()?;
        let (piece, rest) = rest.split_at(rest.len().min(length.into()));
        data = rest;
        Some(piece)
    })
}

fn follow(board: &mut dyn Protocol, data: &[u8]) {
    let ends: Vec<Field> = [0, 63].into_iter().filter_map(Field::new).collect();
    let mut now = Duration::ZERO;
    board.start(now);
    for piece in cut(data) {
        now += Duration::from_millis(150);
        for reading in board.receive(piece, now) {
            if let Reading::Pieces(pieces) = reading {
                board.engine_move("e2e4", &pieces, true);
            }
        }
        board.lights(&ends, now);
        board.outgoing(now);
        board.failure(now);
    }
}

fuzz_target!(|data: &[u8]| {
    let Some((&which, data)) = data.split_first() else {
        return;
    };
    match which {
        b'0' => follow(&mut EBoardHost::new(), data),
        b'1' => follow(&mut Certabo::default(), data),
        b'2' => follow(&mut Certabo::bauerino(), data),
        b'3' => follow(&mut ChessLink::new(), data),
        b'4' => follow(&mut Chessnut::new(), data),
        b'5' => follow(&mut Osa::default(), data),
        b'6' => follow(&mut Chessnut::usb(&hid_output_reports(data)), data),
        b'7' => {
            let mut board = PegasusBoard::new(*b"12345", *b"1234567890");
            for piece in cut(data) {
                board.receive(piece);
                board.take_notifications();
            }
        }
        _ => {}
    }
});
