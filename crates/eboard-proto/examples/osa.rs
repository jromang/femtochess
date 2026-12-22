//! Linux FTDI smoke test. Close Arena/BearChess first and configure the port:
//! `stty -F /dev/ttyUSB0 raw -echo 1200 cs8 -parenb -cstopb -crtscts min 0 time 5`
//! (substitute the board's baud rate). Then run
//! `cargo run -p femtochess-eboard-proto --example osa -- /dev/ttyUSB0`.
//! Start with the initial position. Play a move after the diagram appears.

use femtochess_eboard_proto::saitek_osa::{CLOSE, Decoder, Event, OPEN, POSITION};
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

fn main() -> io::Result<()> {
    let path = std::env::args_os().nth(1).expect("serial port path");
    let mut port = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    let mut decoder = Decoder::default();
    let mut greeting = false;
    let mut requested = false;
    let mut deadline = Instant::now() + Duration::from_secs(5);
    port.write_all(OPEN)?;
    let result = loop {
        if Instant::now() >= deadline {
            break Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "waiting for OSA response or move",
            ));
        }
        let mut byte = [0];
        if port.read(&mut byte)? == 0 {
            continue;
        }
        let Some(event) = decoder.push(byte[0]) else {
            continue;
        };
        println!("{event:?}");
        match event {
            Event::Greeting(_) => greeting = true,
            Event::Ready if greeting && !requested => {
                port.write_all(POSITION)?;
                requested = true;
                deadline = Instant::now() + Duration::from_secs(90);
            }
            Event::Move(_) if requested => break Ok(()),
            Event::Refused => break Err(io::Error::other("OSA command refused")),
            _ => (),
        }
    };
    if greeting {
        port.write_all(CLOSE)?;
    }
    result
}
