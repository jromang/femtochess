//! Reads the chessboard, whichever it is: the USB e-board, a Certabo, a Millennium ChessLink, a
//! Saitek OSA or a Chessnut ([`protocol_for`]). The application gets the same events from all
//! ([`BoardEvent`]): who the board is, its whole positions (debounced as the board's protocol
//! asks), what is worth the log, and the link's loss. It can ask for lights or commit an engine
//! move ([`BoardRequest`]).
//!
//! A link whose IDs are a USB-serial chip's own ([`BoardLink::probe`]) is probed first, as
//! PicoChess finds its boards on serial ports: the reader listens (a Certabo talks by itself),
//! then asks each candidate in turn (a ChessLink its version, an e-board its trademark), and the
//! first board that answers is the one. A board sensing occupancy only (a Sentio, on Certabo's
//! protocol) has its game followed from the occupied fields.
//!
//! The link and the clock are the host's, and so is the thread ([`read_reconnecting`]). The orders
//! and the delays were found on real boards: `tests/it/` writes down every byte and its time.

mod debounce;
mod identify;
mod sentio;
mod session;

use std::convert::Infallible;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use femtochess_eboard_proto::certabo::Certabo;
use femtochess_eboard_proto::chesslink::ChessLink;
use femtochess_eboard_proto::chessnut::Chessnut;
use femtochess_eboard_proto::saitek_osa::Osa;
use femtochess_eboard_proto::{EBoardHost, Field, PieceCode, Protocol};
use femtochess_platform::{BoardKind, BoardLink, Clock, LinkError, SystemClock};
use shakmaty::{Chess, Move};

pub use femtochess_core::eboard::{BoardEvent, BoardRequest, Lost};

use crate::sentio::Sentio;
use crate::session::Session;

/// How long the reader waits between two tries to open a lost link again.
pub const RETRY: Duration = Duration::from_secs(1);

/// How long a probe listens before it asks (PicoChess reads a Certabo's port for 2 s).
pub const LISTEN: Duration = Duration::from_secs(2);

/// How long a read waits at most: the pace of the protocols' messages and of the debouncing.
const POLL: Duration = Duration::from_millis(20);

/// The same on a link that is only held.
const HELD_POLL: Duration = Duration::from_millis(100);

type Codes = [PieceCode; Field::COUNT];

/// The protocol that speaks to a kind of board, if FemtoChess has one.
pub fn protocol_for(kind: BoardKind) -> Option<Box<dyn Protocol>> {
    match kind {
        BoardKind::EBoard => Some(Box::new(EBoardHost::new())),
        BoardKind::Certabo => Some(Box::new(Certabo::default())),
        BoardKind::Bauerino => Some(Box::new(Certabo::bauerino())),
        BoardKind::ChessLink => Some(Box::new(ChessLink::new())),
        BoardKind::SaitekOsa => Some(Box::new(Osa::default())),
        BoardKind::Chessnut => Some(Box::new(Chessnut::new())),
        _ => None,
    }
}

/// Starts reading the board on its own thread, from `link` and, whenever the link fails (a
/// board unplugged, its cable or its radio gone), from the link `reopen` gives once it can: every
/// [`RETRY`] until then. Each failure is reported once, as [`BoardEvent::Disconnected`]. The
/// thread ends when the receiver is dropped (at the next snapshot or failure).
pub fn spawn_reconnecting(
    link: Box<dyn BoardLink>,
    reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError> + Send + 'static,
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || read_reconnecting(&SystemClock::new(), link, reopen, &events, &requests))
}

/// Reads the board from `link` and, whenever the link fails (a board unplugged, its cable or its
/// radio gone), from the link `reopen` gives once it can: every [`RETRY`] until then. Each failure
/// is reported once, as [`BoardEvent::Disconnected`]. Returns when the receiver of the events is
/// dropped, at the next event.
pub fn read_reconnecting(
    clock: &dyn Clock,
    mut link: Box<dyn BoardLink>,
    mut reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError>,
    events: &Sender<BoardEvent>,
    requests: &Receiver<BoardRequest>,
) {
    let mut reader = Reader::new(clock, events, requests);
    loop {
        let Err(ended) = reader.read(link.as_mut());
        let End::Lost(why) = ended else { return };
        if reader.send(BoardEvent::Disconnected(why.into())).is_err() {
            return;
        }
        // A protocol timeout can leave a perfectly live USB device behind.
        // Release the exclusive handle before asking the host to open it again.
        drop(link);
        link = loop {
            clock.sleep(RETRY);
            reader.take_requests();
            // Nothing there yet: the loss is said already.
            if let Ok(link) = reopen() {
                break link;
            }
        };
    }
}

/// Why the reading of a link ends.
#[derive(Debug)]
enum End {
    /// The application is gone.
    Unheard,
    /// The link failed.
    Lost(LinkError),
}

impl From<LinkError> for End {
    fn from(e: LinkError) -> End {
        End::Lost(e)
    }
}

/// A move that the application commits ([`BoardRequest::EngineMove`]).
#[derive(Debug)]
struct EngineMove {
    mv: Move,
    before: Box<Codes>,
    flip_opening: bool,
}

/// A board sensing occupancy only: its game followed, the fields where the board differs from
/// it, and whether its positions are reported yet (once the starting position was seen, as
/// Certabo's protocol does).
#[derive(Debug, Default)]
struct Followed {
    sentio: Sentio,
    differ: Vec<Field>,
    started: bool,
}

/// What the reader keeps across links.
struct Reader<'a> {
    clock: &'a dyn Clock,
    events: &'a Sender<BoardEvent>,
    requests: &'a Receiver<BoardRequest>,
    /// What the application asked to light.
    lights: Vec<Field>,
    engine_move: Option<EngineMove>,
    /// Keep a protocol across links to retain e.g. a Certabo's calibration.
    /// A Chessnut can change transport and model on any reopen.
    protocol: Option<(BoardKind, Box<dyn Protocol>)>,
    followed: Option<Followed>,
    diagram: Option<Box<Chess>>,
    /// A probe without answer has been reported.
    unanswered: bool,
}

impl<'a> Reader<'a> {
    fn new(
        clock: &'a dyn Clock,
        events: &'a Sender<BoardEvent>,
        requests: &'a Receiver<BoardRequest>,
    ) -> Reader<'a> {
        Reader {
            clock,
            events,
            requests,
            lights: Vec::new(),
            engine_move: None,
            protocol: None,
            followed: None,
            diagram: None,
            unanswered: false,
        }
    }

    fn now(&self) -> Duration {
        self.clock.now()
    }

    fn send(&self, event: BoardEvent) -> Result<(), End> {
        self.events.send(event).map_err(|_| End::Unheard)
    }

    /// Takes the application's requests; whether the lights changed.
    fn take_requests(&mut self) -> bool {
        let mut changed = false;
        while let Ok(request) = self.requests.try_recv() {
            match request {
                BoardRequest::Follow(position) => self.diagram = Some(position),
                BoardRequest::EngineMove {
                    mv,
                    before,
                    flip_opening,
                } => {
                    self.engine_move = Some(EngineMove {
                        mv,
                        before,
                        flip_opening,
                    });
                }
                BoardRequest::Lights(fields) => {
                    changed |= fields != self.lights;
                    self.lights = fields;
                }
            }
        }
        changed
    }

    /// Reads a link until it fails or the application is gone.
    fn read(&mut self, link: &mut dyn BoardLink) -> Result<Infallible, End> {
        let candidates = link.probe();
        let kind = if candidates.is_empty() {
            link.kind()
        } else {
            self.identify(link, candidates)?
        };
        let mut protocol = match self.protocol.take() {
            Some((same, protocol)) if same == kind && kind != BoardKind::Chessnut => protocol,
            _ => {
                self.followed = None;
                let protocol = match link.hid_output_reports() {
                    Some(outputs) if kind == BoardKind::Chessnut => {
                        Some(Box::new(Chessnut::usb(outputs)) as Box<dyn Protocol>)
                    }
                    _ => protocol_for(kind),
                };
                match protocol {
                    Some(protocol) => protocol,
                    None => return self.hold(link, kind),
                }
            }
        };
        let ended = Session::start(self, link, kind, protocol.as_mut()).read();
        self.engine_move = None;
        self.protocol = Some((kind, protocol));
        ended
    }

    /// A board whose protocol FemtoChess does not speak: said once, as lost, and its link kept
    /// open (nothing sent to it, what it sends dropped: the link may log it) until it fails, so
    /// that it is not opened again every [`RETRY`].
    fn hold(&mut self, link: &mut dyn BoardLink, kind: BoardKind) -> Result<Infallible, End> {
        self.send(BoardEvent::Disconnected(Lost::NotSupported(kind)))?;
        let mut buf = [0u8; 256];
        loop {
            self.take_requests();
            link.read(&mut buf, HELD_POLL)?;
        }
    }
}
