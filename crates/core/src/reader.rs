//! The thread that reads the chessboard.

use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use femtochess_eboard_proto::{BoardState, Decoder, Field, Message, PieceCode, host};
use femtochess_platform::{BoardLink, LinkError};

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
    /// The link failed. A reader started with [`spawn`] stops; one started with
    /// [`spawn_reconnecting`] opens the link again, and the board's first snapshot then is a
    /// full one.
    Disconnected(String),
}

/// How long a reconnecting reader waits between two tries to open the link again.
pub const RETRY: Duration = Duration::from_secs(1);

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

/// Starts reading the board on its own thread, from `link` and, whenever the link fails (a
/// board unplugged, its cable or its radio gone), from the link `reopen` gives once it can: every
/// [`RETRY`] until then. Each failure is reported once, as [`BoardEvent::Disconnected`]. The
/// thread ends when the receiver is dropped (at the next snapshot or failure).
pub fn spawn_reconnecting(
    link: Box<dyn BoardLink>,
    mut reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError> + Send + 'static,
    events: Sender<BoardEvent>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || {
            let mut link = link;
            loop {
                match run(link.as_mut(), &events) {
                    Ok(()) => return,
                    Err(e) => {
                        if events
                            .send(BoardEvent::Disconnected(e.to_string()))
                            .is_err()
                        {
                            return;
                        }
                    }
                }
                link = loop {
                    thread::sleep(RETRY);
                    if let Ok(link) = reopen() {
                        break link;
                    }
                };
            }
        })
}

fn run(link: &mut dyn BoardLink, events: &Sender<BoardEvent>) -> Result<(), LinkError> {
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use femtochess_eboard_proto::BoardEmulator;

    use super::*;

    /// A link to an emulated board, or one already unplugged.
    struct TestLink {
        board: Option<BoardEmulator>,
    }

    impl BoardLink for TestLink {
        fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
            let board = self.board.as_mut().ok_or(LinkError::Disconnected)?;
            board.receive(bytes);
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
            let board = self.board.as_mut().ok_or(LinkError::Disconnected)?;
            let out = board.take_output();
            if out.is_empty() {
                thread::sleep(timeout);
                return Ok(0);
            }
            buf[..out.len()].copy_from_slice(&out);
            Ok(out.len())
        }
    }

    /// The link fails: it is said once, the link is opened again, and the board's pieces come
    /// in full.
    #[test]
    fn a_lost_link_is_opened_again() {
        let (tx, rx) = mpsc::channel();
        let mut tries = 0;
        spawn_reconnecting(
            Box::new(TestLink { board: None }),
            move || {
                tries += 1;
                if tries < 2 {
                    return Err(LinkError::Disconnected);
                }
                let mut board = BoardEmulator::new();
                let e2 = Field::from_file_rank(4, 1).expect("e2");
                board.set(e2, PieceCode::WhitePawn);
                Ok(Box::new(TestLink { board: Some(board) }))
            },
            tx,
        )
        .expect("thread");
        let wait = Duration::from_secs(10);
        assert!(matches!(
            rx.recv_timeout(wait),
            Ok(BoardEvent::Disconnected(_))
        ));
        assert!(matches!(
            rx.recv_timeout(wait),
            Ok(BoardEvent::Connected { .. })
        ));
        match rx.recv_timeout(wait) {
            Ok(BoardEvent::Pieces(squares)) => {
                assert_eq!(
                    squares.iter().filter(|&&p| p != PieceCode::Empty).count(),
                    1
                )
            }
            other => panic!("expected the pieces, got {other:?}"),
        }
    }
}
