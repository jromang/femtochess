//! An e-board for the firmware under Espressif's emulator (`tools/esp-emu/`, #190): the board on
//! the far end of the emulated chip's UART1, which `esp-emu --uart1-tcp HOST:PORT` serves on a TCP
//! socket. Built with the firmware's `emu` feature, the firmware reads its e-board there, in place
//! of the USB host's port, with the same 9600 8N1 bytes.
//!
//! - Emulated (the default): the simulator's emulated board (`femtochess_eboard_proto`'s
//!   `BoardEmulator`), answering the firmware's commands as a real one, its pieces moved by
//!   commands read from the standard input, one a line, so that a script plays its games:
//!   - `start`: the pieces set up for a game (`start black`: turned round, for Black);
//!   - `move e2e4` (`e7e8q` promotes): a move by hand, its piece lifted then put down, a capture's
//!     piece lifted first, castling's rook and the pawn taken en passant moved with it;
//!   - `back`: the board set back to where it was before the last `move` (a takeback by hand),
//!     the pieces that differ lifted, then put down;
//!   - `lift e2`, `put e4 Q`, `clear e4`: one piece at a time;
//!   - `setup FEN`: the board set to a position (a FEN's pieces), field by field;
//!   - `wait 500`: a pause, in milliseconds;
//!   - `unplug`, `plug`: the cable;
//!   - `print`: the board, on the standard output.
//!
//!   A hand takes [`HAND`] between a lift and a put. Each line read is echoed (`> move e2e4`), and
//!   every command the firmware sends and message the board sends is printed.
//! - `--real DEVICE`: a real e-board on a serial port (`/dev/ttyACM0`), the bytes passed both
//!   ways and printed.
//!
//! Usage: `femtochess-eboard [--real /dev/ttyACM0] [HOST:PORT]` (default `127.0.0.1:5556`).

use std::io::{BufRead, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::{Board, Square};
use femtochess_eboard_proto::{BoardEmulator, Command, Decoder, Field, Message, PieceCode};

/// How long a hand holds a piece between its lift and its put.
const HAND: Duration = Duration::from_millis(300);
/// How long the connection to the emulator is retried at the start.
const CONNECT_TRIES: u32 = 300;

type Error = Box<dyn std::error::Error>;

fn main() -> Result<(), Error> {
    let mut args = std::env::args().skip(1);
    let mut real = None;
    let mut address = "127.0.0.1:5556".to_string();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--real" => real = Some(args.next().ok_or("--real DEVICE")?),
            "-h" | "--help" => {
                println!("usage: femtochess-eboard [--real /dev/ttyACM0] [HOST:PORT]");
                return Ok(());
            }
            other => address = other.to_string(),
        }
    }
    let stream = connect(&address)?;
    println!("connected to the emulator's UART1 at {address}");
    match real {
        Some(device) => bridge(stream, &device),
        None => emulate(stream),
    }
}

/// The emulator's UART1, retried while the emulator starts.
fn connect(address: &str) -> Result<TcpStream, Error> {
    for _ in 0..CONNECT_TRIES {
        if let Ok(stream) = TcpStream::connect(address) {
            stream.set_nodelay(true)?;
            return Ok(stream);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("{address}: no emulator's UART1").into())
}

fn lock(board: &Mutex<BoardEmulator>) -> MutexGuard<'_, BoardEmulator> {
    board
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Sends what the board has to say, and prints it.
fn flush(board: &mut BoardEmulator, stream: &mut TcpStream) -> std::io::Result<()> {
    let out = board.take_output();
    if out.is_empty() {
        return Ok(());
    }
    for message in Decoder::new().feed(&out) {
        println!("board → firmware: {}", describe(&message));
    }
    stream.write_all(&out)
}

fn describe(message: &Message) -> String {
    match message {
        Message::BoardDump(squares) => format!("board dump {}", placement(squares)),
        Message::FieldUpdate { field, piece } => format!(
            "{} {}",
            name(*field),
            piece.fen_char().map_or("empty".to_string(), String::from)
        ),
        other => format!("{other:?}"),
    }
}

/// The pieces as a FEN's placement, the eighth rank first (the board's own order).
fn placement(squares: &[PieceCode; Field::COUNT]) -> String {
    let mut text = String::new();
    for (i, rank) in squares.chunks(8).enumerate() {
        if i > 0 {
            text.push('/');
        }
        let mut empty = 0;
        for piece in rank {
            match piece.fen_char() {
                Some(c) => {
                    if empty > 0 {
                        text.push_str(&empty.to_string());
                        empty = 0;
                    }
                    text.push(c);
                }
                None => empty += 1,
            }
        }
        if empty > 0 {
            text.push_str(&empty.to_string());
        }
    }
    text
}

/// A field's name, `e2`.
fn name(field: Field) -> String {
    let file = char::from(b'a' + field.file());
    format!("{file}{}", field.rank() + 1)
}

/// A field by its name.
fn field(text: &str) -> Result<Field, Error> {
    let square: Square = text.parse().map_err(|_| format!("{text}: not a square"))?;
    let (file, rank) = (u8::from(square.file()), u8::from(square.rank()));
    Field::from_file_rank(file, rank).ok_or_else(|| format!("{text}: not a field").into())
}

/// The emulated board: the firmware's commands answered from one thread, the standard input's
/// moves played from this one.
#[expect(clippy::disallowed_methods, reason = "runs on a computer only")]
fn emulate(stream: TcpStream) -> Result<(), Error> {
    let board = Arc::new(Mutex::new(BoardEmulator::new()));
    // The board before each `move`, for `back`.
    let mut history: Vec<[PieceCode; Field::COUNT]> = Vec::new();
    let mut reading = stream.try_clone()?;
    let mut writing = stream.try_clone()?;
    {
        let board = Arc::clone(&board);
        std::thread::spawn(move || {
            let mut buf = [0u8; 256];
            loop {
                let n = match reading.read(&mut buf) {
                    Ok(0) | Err(_) => {
                        println!("the emulator closed UART1");
                        #[expect(clippy::exit, reason = "nothing is left to play with")]
                        std::process::exit(0);
                    }
                    Ok(n) => n,
                };
                for &byte in &buf[..n] {
                    println!("firmware → board: {:?}", Command::from_byte(byte));
                }
                let mut board = lock(&board);
                board.receive(&buf[..n]);
                if let Err(e) = flush(&mut board, &mut writing) {
                    println!("UART1: {e}");
                }
            }
        });
    }
    let mut writing = stream;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        println!("> {line}");
        if let Err(e) = play(line, &board, &mut history, &mut writing) {
            println!("! {line}: {e}");
        }
    }
    Ok(())
}

/// One line of the standard input.
fn play(
    line: &str,
    board: &Mutex<BoardEmulator>,
    history: &mut Vec<[PieceCode; Field::COUNT]>,
    stream: &mut TcpStream,
) -> Result<(), Error> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let set = |changes: &[(Field, PieceCode)], stream: &mut TcpStream| -> Result<(), Error> {
        for (i, &(field, piece)) in changes.iter().enumerate() {
            if i > 0 {
                std::thread::sleep(HAND);
            }
            let mut board = lock(board);
            board.set(field, piece);
            flush(&mut board, stream)?;
        }
        Ok(())
    };
    match words.as_slice() {
        ["start"] | ["start", "white"] => {
            setup(&Board::new(), Orientation::WhiteBottom, board, stream)
        }
        ["start", "black"] => setup(&Board::new(), Orientation::BlackBottom, board, stream),
        ["setup", fen @ ..] => {
            let fen: Fen = fen.join(" ").parse().map_err(|e| format!("FEN: {e}"))?;
            setup(
                &fen.into_setup().board,
                Orientation::WhiteBottom,
                board,
                stream,
            )
        }
        ["move", m] => {
            let (before, changes) = {
                let board = lock(board);
                (*board.squares(), moved(m, &board)?)
            };
            history.push(before);
            set(&changes, stream)
        }
        ["back"] => {
            let before = history.pop().ok_or("no move to take back")?;
            let now = *lock(board).squares();
            // The pieces that moved lifted first, then those to put back put down.
            let mut changes: Vec<(Field, PieceCode)> = Field::all()
                .filter(|f| now[f.index()] != before[f.index()] && !now[f.index()].is_empty())
                .map(|f| (f, PieceCode::Empty))
                .collect();
            changes.extend(
                Field::all()
                    .filter(|f| {
                        now[f.index()] != before[f.index()] && !before[f.index()].is_empty()
                    })
                    .map(|f| (f, before[f.index()])),
            );
            set(&changes, stream)
        }
        ["lift" | "clear", f] => set(&[(field(f)?, PieceCode::Empty)], stream),
        ["put", f, piece] => {
            let c = piece.chars().next().ok_or("a piece letter")?;
            let piece =
                PieceCode::from_fen_char(c).ok_or_else(|| format!("{piece}: a piece letter"))?;
            set(&[(field(f)?, piece)], stream)
        }
        ["wait", ms] => {
            std::thread::sleep(Duration::from_millis(ms.parse()?));
            Ok(())
        }
        ["unplug"] => {
            lock(board).plug(false);
            Ok(())
        }
        ["plug"] => {
            lock(board).plug(true);
            Ok(())
        }
        ["print"] => {
            println!("board: {}", placement(lock(board).squares()));
            Ok(())
        }
        _ => Err("unknown command".into()),
    }
}

/// Sets the board to `position`, field by field as hands would, quickly.
fn setup(
    position: &Board,
    orientation: Orientation,
    board: &Mutex<BoardEmulator>,
    stream: &mut TcpStream,
) -> Result<(), Error> {
    let mut board = lock(board);
    board.set_all(&codes_from_board(position, orientation));
    flush(&mut board, stream)?;
    Ok(())
}

/// The fields a move by hand changes, in the order a hand changes them: a captured piece lifted,
/// the piece lifted, put down (promoted), then castling's rook or the pawn taken en passant.
fn moved(uci: &str, board: &BoardEmulator) -> Result<Vec<(Field, PieceCode)>, Error> {
    if !(4..=5).contains(&uci.len()) || !uci.is_ascii() {
        return Err(format!("{uci}: a move as e2e4 or e7e8q").into());
    }
    let (from, to) = (field(&uci[0..2])?, field(&uci[2..4])?);
    let piece = board.get(from);
    let piece = match uci.chars().nth(4) {
        Some(p) => {
            let white = matches!(piece, PieceCode::WhitePawn);
            let c = if white {
                p.to_ascii_uppercase()
            } else {
                p.to_ascii_lowercase()
            };
            PieceCode::from_fen_char(c).ok_or_else(|| format!("{uci}: its promotion"))?
        }
        None => piece,
    };
    if piece.is_empty() {
        return Err(format!("{uci}: no piece on its square").into());
    }
    let mut changes = Vec::new();
    if !board.get(to).is_empty() {
        changes.push((to, PieceCode::Empty));
    }
    changes.push((from, PieceCode::Empty));
    changes.push((to, piece));
    let king = matches!(board.get(from), PieceCode::WhiteKing | PieceCode::BlackKing);
    let pawn = matches!(board.get(from), PieceCode::WhitePawn | PieceCode::BlackPawn);
    let files = i16::from(to.file()) - i16::from(from.file());
    if king && files.abs() == 2 {
        // Castling: the rook from its corner to the king's other side.
        let (rook_from, rook_to) = if files > 0 { (7, 5) } else { (0, 3) };
        let rank = from.rank();
        let corner = Field::from_file_rank(rook_from, rank).ok_or("a corner")?;
        let beside = Field::from_file_rank(rook_to, rank).ok_or("a field")?;
        let rook = board.get(corner);
        changes.push((corner, PieceCode::Empty));
        changes.push((beside, rook));
    } else if pawn && files != 0 && board.get(to).is_empty() {
        // En passant: the pawn taken stands beside the one that took it.
        let taken = Field::from_file_rank(to.file(), from.rank()).ok_or("a field")?;
        changes.insert(0, (taken, PieceCode::Empty));
    }
    Ok(changes)
}

/// A real e-board on `device`, its bytes passed to and from the emulator.
#[expect(clippy::disallowed_methods, reason = "runs on a computer only")]
fn bridge(stream: TcpStream, device: &str) -> Result<(), Error> {
    let port = serialport::new(device, 9600)
        .data_bits(serialport::DataBits::Eight)
        .parity(serialport::Parity::None)
        .stop_bits(serialport::StopBits::One)
        .flow_control(serialport::FlowControl::None)
        .timeout(Duration::from_millis(50))
        .open()?;
    println!("{device} opened at 9600 8N1: the real board answers the firmware");
    let mut from_board = port.try_clone()?;
    let mut to_board = port;
    let mut from_firmware = stream.try_clone()?;
    let mut to_firmware = stream;
    let up = std::thread::spawn(move || -> std::io::Result<()> {
        let mut buf = [0u8; 256];
        let mut decoder = Decoder::new();
        loop {
            match from_board.read(&mut buf) {
                Ok(0) => {}
                Ok(n) => {
                    for message in decoder.feed(&buf[..n]) {
                        println!("board → firmware: {}", describe(&message));
                    }
                    to_firmware.write_all(&buf[..n])?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                Err(e) => return Err(e),
            }
        }
    });
    let mut buf = [0u8; 256];
    loop {
        let n = from_firmware.read(&mut buf)?;
        if n == 0 {
            println!("the emulator closed UART1");
            break;
        }
        for &byte in &buf[..n] {
            println!("firmware → board: {:?}", Command::from_byte(byte));
        }
        to_board.write_all(&buf[..n])?;
    }
    drop(up);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(fen: &str) -> BoardEmulator {
        let mut board = BoardEmulator::new();
        let fen: Fen = fen.parse().expect("a FEN");
        board.set_all(&codes_from_board(
            &fen.into_setup().board,
            Orientation::WhiteBottom,
        ));
        board
    }

    fn named(changes: &[(Field, PieceCode)]) -> Vec<String> {
        changes
            .iter()
            .map(|&(f, p)| format!("{}{}", name(f), p.fen_char().unwrap_or('-')))
            .collect()
    }

    #[test]
    fn a_move_by_hand_lifts_the_captured_piece_first() {
        let b = board("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1");
        let changes = moved("e4d5", &b).expect("a move");
        assert_eq!(named(&changes), ["d5-", "e4-", "d5P"]);
    }

    #[test]
    fn castling_moves_the_rook_and_en_passant_takes_the_pawn() {
        let b = board("4k3/8/8/3pP3/8/8/8/4K2R w K d6 0 1");
        assert_eq!(
            named(&moved("e1g1", &b).expect("castling")),
            ["e1-", "g1K", "h1-", "f1R"]
        );
        assert_eq!(
            named(&moved("e5d6", &b).expect("en passant")),
            ["d5-", "e5-", "d6P"]
        );
    }

    #[test]
    fn a_pawn_promotes_to_its_sides_piece() {
        let b = board("8/4P3/8/8/8/8/4p3/K6k w - - 0 1");
        assert_eq!(named(&moved("e7e8q", &b).expect("white")), ["e7-", "e8Q"]);
        assert_eq!(named(&moved("e2e1n", &b).expect("black")), ["e2-", "e1n"]);
    }
}
