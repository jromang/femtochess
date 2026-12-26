//! Tries a real e-board by hand: asks for its identity and a board dump, then prints every
//! field update for a while.
//!
//! Usage: `cargo run -p femtochess-tools --bin femtochess-probe -- /dev/ttyACM0 [seconds]`

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use femtochess_eboard_proto::{Command, Decoder, Field, Message, PieceCode};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .ok_or("usage: femtochess-probe /dev/ttyACM0 [seconds]")?;
    let seconds: u64 = args.next().map_or(Ok(30), |s| s.parse())?;

    let mut port = serialport::new(&path, 9600)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(50))
        .open()?;
    println!("opened {path} at 9600 8N1");

    let commands = [
        Command::Reset,
        Command::SendTrademark,
        Command::SendVersion,
        Command::ReturnSerialNr,
        Command::SendBoard,
        Command::SendUpdateBoard,
    ];
    port.write_all(&commands.map(Command::byte))?;

    let mut decoder = Decoder::new();
    let mut buf = [0u8; 256];
    let end = Instant::now() + Duration::from_secs(seconds);
    println!("move pieces on the board; listening for {seconds} s");
    while Instant::now() < end {
        let n = match port.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => 0,
            Err(e) => return Err(e.into()),
        };
        if n > 0 {
            println!("  raw: {:02x?}", &buf[..n]);
        }
        for message in decoder.feed(&buf[..n]) {
            match message {
                Message::BoardDump(squares) => {
                    println!("board dump:");
                    for rank in squares.chunks(8) {
                        let row: String = rank.iter().map(|&p| letter(p)).collect();
                        println!("  {row}");
                    }
                }
                Message::FieldUpdate { field, piece } => {
                    println!(
                        "field {} ({}) -> {}",
                        field.index(),
                        name(field),
                        letter(piece)
                    );
                }
                other => println!("{other:?}"),
            }
        }
    }
    Ok(())
}

fn letter(piece: PieceCode) -> char {
    match piece {
        PieceCode::Empty => '.',
        PieceCode::Other(_) => '?',
        p => p.fen_char().unwrap_or('?'),
    }
}

/// The square name for the board's normal orientation.
fn name(field: Field) -> String {
    format!("{}{}", char::from(b'a' + field.file()), field.rank() + 1)
}
