//! The thread that reads the chessboard.

use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use femtochess_eboard_proto::{BoardState, Decoder, Field, Message, PieceCode, host};
use femtochess_platform::BoardLink;

/// A snapshot is sent once the pieces have not changed for this long, so that sliding a piece
/// or the two halves of a capture do not show up as separate positions.
pub const DEBOUNCE: Duration = Duration::from_millis(200);

/// What the reader reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    /// The board answered with its trademark.
    Connected { trademark: String },
    /// A stable snapshot of the pieces.
    Pieces([PieceCode; Field::COUNT]),
    /// The link failed; the reader stops.
    Disconnected(String),
}

/// Starts reading the board on its own thread. The thread ends when the link fails or the
/// receiver is dropped.
pub fn spawn(
    mut link: Box<dyn BoardLink>,
    events: Sender<BoardEvent>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || {
            if let Err(e) = run(link.as_mut(), &events) {
                let _ = events.send(BoardEvent::Disconnected(e.to_string()));
            }
        })
}

fn run(
    link: &mut dyn BoardLink,
    events: &Sender<BoardEvent>,
) -> Result<(), femtochess_platform::LinkError> {
    let mut start = vec![femtochess_eboard_proto::Command::SendTrademark.byte()];
    start.extend(host::start_bytes());
    link.write(&start)?;

    let mut decoder = Decoder::new();
    let mut state = BoardState::new();
    let mut changed_at: Option<Instant> = None;
    let mut buf = [0u8; 256];
    loop {
        let n = link.read(&mut buf, Duration::from_millis(20))?;
        for message in decoder.feed(&buf[..n]) {
            if let Message::Trademark(trademark) = &message
                && events
                    .send(BoardEvent::Connected {
                        trademark: trademark.clone(),
                    })
                    .is_err()
            {
                return Ok(());
            }
            if state.apply(&message) {
                changed_at = Some(Instant::now());
            }
        }
        if let (Some(at), Some(squares)) = (changed_at, state.squares())
            && at.elapsed() >= DEBOUNCE
        {
            changed_at = None;
            if events.send(BoardEvent::Pieces(*squares)).is_err() {
                return Ok(());
            }
        }
    }
}
