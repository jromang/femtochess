//! The thread that reads the chessboard.

use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use femtochess_eboard_proto::{BoardState, Decoder, Field, Message, PieceCode, host};
use femtochess_platform::{BoardKind, BoardLink, LinkError};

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
    reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError> + Send + 'static,
    events: Sender<BoardEvent>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || read_reconnecting(link, reopen, &events))
}

/// [`spawn_reconnecting`]'s work, on the calling thread: for a host that starts the reader's
/// thread itself (its stack, its core, its priority). Returns when the receiver is dropped.
pub fn read_reconnecting(
    mut link: Box<dyn BoardLink>,
    mut reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError>,
    events: &Sender<BoardEvent>,
) {
    loop {
        match run(link.as_mut(), events) {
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
}

fn run(link: &mut dyn BoardLink, events: &Sender<BoardEvent>) -> Result<(), LinkError> {
    let kind = link.kind();
    if !kind.supported() {
        return hold(link, kind, events);
    }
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

/// A board whose protocol FemtoChess does not speak yet: said once, as lost, and its link kept
/// open (nothing sent to it, what it sends dropped: the link may log it) until it fails, so that
/// it is not opened again every [`RETRY`].
fn hold(
    link: &mut dyn BoardLink,
    kind: BoardKind,
    events: &Sender<BoardEvent>,
) -> Result<(), LinkError> {
    if events
        .send(BoardEvent::Disconnected(format!(
            "{kind}: not supported yet"
        )))
        .is_err()
    {
        return Ok(());
    }
    let mut buf = [0u8; 256];
    loop {
        link.read(&mut buf, Duration::from_millis(100))?;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};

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

    /// A board of another maker, its link open until it is unplugged.
    struct OtherBoard {
        kind: BoardKind,
        reads: Arc<AtomicUsize>,
        written: Arc<AtomicUsize>,
    }

    impl BoardLink for OtherBoard {
        fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
            self.written.fetch_add(bytes.len(), Ordering::SeqCst);
            Ok(())
        }

        fn read(&mut self, buf: &mut [u8], _timeout: Duration) -> Result<usize, LinkError> {
            // A few reads of what it sends on its own, then unplugged.
            if self.reads.fetch_add(1, Ordering::SeqCst) >= 3 {
                return Err(LinkError::Disconnected);
            }
            buf[..3].copy_from_slice(b"L:0");
            Ok(3)
        }

        fn kind(&self) -> BoardKind {
            self.kind
        }
    }

    /// A board whose protocol is not spoken yet is said to be lost, once, with its name; nothing
    /// is sent to it, and its link is held until it fails, then opened again as any other.
    #[test]
    fn a_board_of_another_maker_is_not_supported_yet() {
        let (tx, rx) = mpsc::channel();
        let reads = Arc::new(AtomicUsize::new(0));
        let written = Arc::new(AtomicUsize::new(0));
        let link = OtherBoard {
            kind: BoardKind::Chessnut,
            reads: reads.clone(),
            written: written.clone(),
        };
        spawn_reconnecting(
            Box::new(link),
            || {
                Ok(Box::new(TestLink {
                    board: Some(BoardEmulator::new()),
                }))
            },
            tx,
        )
        .expect("thread");
        let wait = Duration::from_secs(10);
        match rx.recv_timeout(wait) {
            Ok(BoardEvent::Disconnected(why)) => {
                assert_eq!(why, "Chessnut board: not supported yet")
            }
            other => panic!("expected it not supported, got {other:?}"),
        }
        // Unplugged: lost again, then the e-board plugged in its place answers.
        assert!(matches!(
            rx.recv_timeout(wait),
            Ok(BoardEvent::Disconnected(_))
        ));
        assert!(matches!(
            rx.recv_timeout(wait),
            Ok(BoardEvent::Connected { .. })
        ));
        assert_eq!(reads.load(Ordering::SeqCst), 4);
        assert_eq!(written.load(Ordering::SeqCst), 0);
    }
}
