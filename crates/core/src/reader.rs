//! The thread that reads the chessboard, whichever it is: the USB e-board, a Certabo, a
//! Millennium ChessLink, Saitek OSA or Chessnut ([`protocol_for`]). The application gets the same events
//! from all: who the board is, its whole positions (debounced as the board's protocol asks), what
//! is worth the log, and the link's loss. It can ask for lights or commit an engine move
//! ([`BoardRequest`]).
//!
//! A link whose IDs are a USB-serial chip's own ([`BoardLink::probe`]) is probed first, as
//! PicoChess finds its boards on serial ports: the reader listens (a Certabo talks by itself),
//! then asks each candidate in turn (a ChessLink its version, an e-board its trademark), and the
//! first board that answers is the one. A board sensing occupancy only (a Sentio, on Certabo's
//! protocol) has its game followed from the occupied fields ([`crate::sentio`]).

use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;
#[cfg(not(test))]
use std::{thread, time::Instant};

use femtochess_eboard_proto::certabo::{Certabo, is_start};
use femtochess_eboard_proto::chesslink::ChessLink;
use femtochess_eboard_proto::chessnut::Chessnut;
use femtochess_eboard_proto::{EBoardHost, Field, PieceCode, Protocol, Reading};
use femtochess_platform::{BoardKind, BoardLink, LinkError};
use shakmaty::{CastlingMode, Move};

use crate::debounce::Debouncer;
use crate::sentio::Sentio;
#[cfg(test)]
use tests::time::{Instant, thread};

pub use femtochess_eboard_proto::host::DEBOUNCE;

/// What the reader reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    /// The board said who it is (the e-board its trademark, a ChessLink its version); a board
    /// that does not say is named by its protocol as its first position comes. It may come
    /// again, changed (a Certabo calibrates first, and says so).
    Connected { trademark: String },
    /// Raw fields of an occupancy-only board, distinct from inferred pieces.
    Occupancy([bool; Field::COUNT]),
    /// A stable snapshot in physical sensor order.
    Pieces([PieceCode; Field::COUNT]),
    /// A chess computer's diagram, always a8 to h1 regardless of the player's side.
    LogicalPieces([PieceCode; Field::COUNT]),
    /// A chess computer ended the game after the preceding position.
    Draw,
    /// Something about the board worth the log: its battery, a calibration done, a probe's
    /// answer.
    Note(String),
    /// The link failed, and why. A reader started with [`spawn`] stops; one started with
    /// [`spawn_reconnecting`] opens the link again, and the board's first snapshot then is a
    /// full one.
    Disconnected(Lost),
}

/// Why the link to the board is lost: the screens say it in the player's language, the log as
/// [`Lost`] displays it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The board was unplugged, or its link closed.
    Unplugged,
    /// No board answers yet, as any of these.
    Unanswered(Vec<BoardKind>),
    /// A board whose protocol FemtoChess does not speak yet.
    NotSupported(BoardKind),
    /// The device has no link to an e-board.
    NoLink,
    /// Another failure of the link, in the system's words.
    Failed(String),
}

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Lost::Unplugged => write!(f, "board disconnected"),
            Lost::Unanswered(kinds) => {
                let names: Vec<String> = kinds.iter().map(ToString::to_string).collect();
                write!(f, "no answer as {} yet", names.join(" or "))
            }
            Lost::NotSupported(kind) => write!(f, "{kind}: not supported yet"),
            Lost::NoLink => write!(f, "no link to an e-board on this device"),
            Lost::Failed(why) => write!(f, "board link: {why}"),
        }
    }
}

impl From<LinkError> for Lost {
    fn from(e: LinkError) -> Lost {
        match e {
            LinkError::Disconnected => Lost::Unplugged,
            LinkError::Io(e) => Lost::Failed(e.to_string()),
        }
    }
}

/// What the application asks of the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardRequest {
    /// Light these fields, in the board's numbering (from, then to, for a move); none switches
    /// the lights off. Kept across the link's losses; a board without lights ignores it.
    Lights(Vec<Field>),
    /// Start tracking this diagram on an occupancy-only board.
    Follow(Box<shakmaty::Chess>),
    /// Play once, only if the board still shows this position.
    EngineMove {
        mv: Move,
        before: Box<[PieceCode; Field::COUNT]>,
        /// Start a standard game with Black facing the player on a chess computer.
        flip_opening: bool,
    },
}

/// How long a reconnecting reader waits between two tries to open the link again.
pub const RETRY: Duration = Duration::from_secs(1);

/// How long a read waits at most: the pace of the protocols' messages and of the debouncing.
const POLL: Duration = Duration::from_millis(20);

/// How long a probe listens before it asks (PicoChess reads a Certabo's port for 2 s).
pub const LISTEN: Duration = Duration::from_secs(2);

/// The protocol that speaks to a kind of board, if FemtoChess has one.
pub fn protocol_for(kind: BoardKind) -> Option<Box<dyn Protocol>> {
    match kind {
        BoardKind::EBoard => Some(Box::new(EBoardHost::new())),
        BoardKind::Certabo => Some(Box::new(Certabo::default())),
        BoardKind::Bauerino => Some(Box::new(Certabo::bauerino())),
        BoardKind::ChessLink => Some(Box::new(ChessLink::new())),
        BoardKind::SaitekOsa => Some(Box::new(femtochess_eboard_proto::saitek_osa::Osa::default())),
        BoardKind::Chessnut => Some(Box::new(Chessnut::new())),
        _ => None,
    }
}

/// Starts reading the board on its own thread. The thread ends when the link fails or the
/// receiver is dropped.
pub fn spawn(
    mut link: Box<dyn BoardLink>,
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || {
            let mut reader = Reader::new(&events, &requests);
            if let Err(e) = reader.run(link.as_mut()) {
                let _ = events.send(BoardEvent::Disconnected(e.into()));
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
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("board-reader".into())
        .spawn(move || read_reconnecting(link, reopen, &events, &requests))
}

/// [`spawn_reconnecting`]'s work, on the calling thread: for a host that starts the reader's
/// thread itself (its stack, its core, its priority). Returns when the receiver is dropped.
pub fn read_reconnecting(
    mut link: Box<dyn BoardLink>,
    mut reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError>,
    events: &Sender<BoardEvent>,
    requests: &Receiver<BoardRequest>,
) {
    let mut reader = Reader::new(events, requests);
    loop {
        match reader.run(link.as_mut()) {
            Ok(()) => return,
            Err(e) => {
                if !reader.send(BoardEvent::Disconnected(e.into())) {
                    return;
                }
            }
        }
        // A protocol timeout can leave a perfectly live USB device behind.
        // Release the exclusive handle before asking the host to open it again.
        drop(link);
        link = loop {
            thread::sleep(RETRY);
            reader.take_requests();
            if let Ok(link) = reopen() {
                break link;
            }
        };
    }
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
    events: &'a Sender<BoardEvent>,
    requests: &'a Receiver<BoardRequest>,
    origin: Instant,
    /// What the application asked to light.
    lights: Vec<Field>,
    engine_move: Option<(Move, Box<[PieceCode; Field::COUNT]>, bool)>,
    /// Keep a protocol across links to retain e.g. a Certabo's calibration.
    /// A Chessnut can change transport and model on any reopen.
    protocol: Option<(BoardKind, Box<dyn Protocol>)>,
    followed: Option<Followed>,
    diagram: Option<Box<shakmaty::Chess>>,
    /// A probe without answer has been reported.
    unanswered: bool,
}

impl<'a> Reader<'a> {
    fn new(events: &'a Sender<BoardEvent>, requests: &'a Receiver<BoardRequest>) -> Reader<'a> {
        Reader {
            events,
            requests,
            origin: Instant::now(),
            lights: Vec::new(),
            engine_move: None,
            protocol: None,
            followed: None,
            diagram: None,
            unanswered: false,
        }
    }

    fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    /// Sends an event; false once the receiver is gone.
    fn send(&self, event: BoardEvent) -> bool {
        self.events.send(event).is_ok()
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
                    self.engine_move = Some((mv, before, flip_opening));
                }
                BoardRequest::Lights(fields) => {
                    changed |= fields != self.lights;
                    self.lights = fields;
                }
            }
        }
        changed
    }

    /// Lights what the application asked, and where an occupancy-only board differs from its
    /// game.
    fn show_lights(&self, protocol: &mut dyn Protocol, now: Duration) {
        let mut fields = self.lights.clone();
        if let Some(followed) = &self.followed {
            for field in &followed.differ {
                if !fields.contains(field) {
                    fields.push(*field);
                }
            }
        }
        protocol.lights(&fields, now);
    }

    /// Reads a link until it fails (`Err`) or the receiver is gone (`Ok`).
    fn run(&mut self, link: &mut dyn BoardLink) -> Result<(), LinkError> {
        let mut kind = link.kind();
        let candidates = link.probe();
        if !candidates.is_empty() {
            match self.identify(link, candidates)? {
                Some(found) => kind = found,
                None => return Ok(()),
            }
        }
        let mut protocol: Box<dyn Protocol> = match self.protocol.take() {
            _ if kind == BoardKind::Chessnut => {
                self.followed = None;
                Box::new(
                    link.hid_output_reports()
                        .map_or_else(Chessnut::new, Chessnut::usb),
                )
            }
            Some((same, protocol)) if same == kind => protocol,
            _ => {
                self.followed = None;
                match protocol_for(kind) {
                    Some(protocol) => protocol,
                    None => return self.hold(link, kind),
                }
            }
        };
        let result = self.session(link, kind, protocol.as_mut());
        self.engine_move = None;
        self.protocol = Some((kind, protocol));
        result
    }

    /// Repeat discovery until a board answers, reporting the loss once. Only candidates
    /// on the same line hear each other's answers. Returns `None` if the receiver is gone.
    fn identify(
        &mut self,
        link: &mut dyn BoardLink,
        candidates: &[BoardKind],
    ) -> Result<Option<BoardKind>, LinkError> {
        // The FT232 opens on the e-board line. Only the protocols at 38400
        // should hear each other's replies. CH34x probes just the e-board.
        let (probe_dump, standard) = match candidates {
            [BoardKind::EBoard, rest @ ..] if !rest.is_empty() => (true, rest),
            _ => (false, candidates),
        };
        let mut buf = [0u8; 512];
        loop {
            if probe_dump {
                if self.find_eboard(link)? {
                    self.unanswered = false;
                    return Ok(self
                        .send(BoardEvent::Note(
                            "probe: e-board answers at 9600 baud".into(),
                        ))
                        .then_some(BoardKind::EBoard));
                }
                link.set_serial(38400, false)?;
            }
            let mut tried: Vec<(BoardKind, Box<dyn Protocol>)> = standard
                .iter()
                .filter(|&&kind| kind != BoardKind::SaitekOsa)
                .filter_map(|&kind| protocol_for(kind).map(|p| (kind, p)))
                .collect();
            if tried.is_empty() {
                return Ok(Some(link.kind()));
            }
            for turn in 0..=tried.len() {
                let begun = self.now();
                // First the listening, then each probe.
                let wait = match turn {
                    0 => LISTEN,
                    _ => {
                        // The Bauerino manual specifies 38400, but the Windows
                        // captures also show reports at 9600 with DTR high.
                        // Listen at both speeds without sending any commands.
                        if candidates == [BoardKind::Bauerino] {
                            link.set_serial(9600, true)?;
                        }
                        let probe = &mut tried[turn - 1].1;
                        probe.probe(begun);
                        for message in probe.outgoing(begun) {
                            link.write(&message)?;
                        }
                        probe.probe_time()
                    }
                };
                while self.now() < begun + wait {
                    self.take_requests();
                    let n = link.read(&mut buf, POLL)?;
                    let now = self.now();
                    for (_, protocol) in &mut tried {
                        if n > 0 {
                            protocol.receive(&buf[..n], now);
                        }
                    }
                    if let Some((kind, _)) = tried.iter().find(|(_, p)| p.recognised()) {
                        let kind = *kind;
                        self.unanswered = false;
                        let note = format!("probe: {kind} answers");
                        return Ok(self.send(BoardEvent::Note(note)).then_some(kind));
                    }
                }
            }
            let osa = candidates.contains(&BoardKind::SaitekOsa);
            if osa && let Some(baud) = self.find_osa(link)? {
                self.unanswered = false;
                return Ok(self
                    .send(BoardEvent::Note(format!(
                        "probe: Saitek OSA answers at {baud} baud"
                    )))
                    .then_some(BoardKind::SaitekOsa));
            }
            if probe_dump {
                link.set_serial(9600, true)?;
            } else if candidates == [BoardKind::Bauerino] {
                link.set_serial(38400, true)?;
            } else if osa {
                link.set_serial(38400, false)?;
            }
            if !self.unanswered {
                self.unanswered = true;
                let why = Lost::Unanswered(candidates.to_vec());
                if !self.send(BoardEvent::Disconnected(why)) {
                    return Ok(None);
                }
            }
        }
    }

    /// A complete dump identifies a DGT even without a trademark. Ignore noise,
    /// partial frames and replies from other protocols on the same converter.
    fn find_eboard(&mut self, link: &mut dyn BoardLink) -> Result<bool, LinkError> {
        use femtochess_eboard_proto::{Command, Decoder, Message};
        let mut decoder = Decoder::new();
        let mut buf = [0; 128];
        link.write(&[Command::SendBoard.byte()])?;
        let deadline = self.now() + Duration::from_secs(1);
        while self.now() < deadline {
            self.take_requests();
            let n = link.read(&mut buf, POLL)?;
            if decoder
                .feed(&buf[..n])
                .iter()
                .any(|m| matches!(m, Message::BoardDump(_)))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Only FTDI adapters reach this step, after the 38400 baud probes.
    /// Wait for both identification and the prompt before opening a session.
    fn find_osa(&mut self, link: &mut dyn BoardLink) -> Result<Option<u32>, LinkError> {
        use femtochess_eboard_proto::saitek_osa::{Decoder, Event, OPEN, RETRY_OPEN};
        let mut buf = [0; 512];
        for baud in [1200, 9600, 4800, 2400] {
            link.set_serial(baud, false)?;
            link.write(OPEN)?;
            let mut decoder = Decoder::default();
            let mut greeted = false;
            let mut refused = false;
            let mut retried = false;
            let mut deadline = self.now() + Duration::from_secs(1);
            while self.now() < deadline {
                let n = link.read(&mut buf, POLL)?;
                for &byte in &buf[..n] {
                    match decoder.push(byte) {
                        Some(Event::Greeting(_)) => greeted = true,
                        Some(Event::Refused) => refused = true,
                        Some(Event::Ready) if refused && !retried => {
                            // A real Renaissance can reject the first command after
                            // the baud change. Its prompt gives us a clean line.
                            link.write(RETRY_OPEN)?;
                            retried = true;
                            refused = false;
                            greeted = false;
                            // PicoChess allows 3.5 s for OPEN on slower modules.
                            deadline = self.now() + Duration::from_millis(3500);
                        }
                        Some(Event::Ready) if greeted && !refused => return Ok(Some(baud)),
                        _ => (),
                    }
                }
            }
        }
        Ok(None)
    }

    /// A session with the board: its protocol started, its readings turned into events, the
    /// application's lights sent.
    #[expect(clippy::too_many_lines, reason = "to be split by #284")]
    fn session(
        &mut self,
        link: &mut dyn BoardLink,
        kind: BoardKind,
        protocol: &mut dyn Protocol,
    ) -> Result<(), LinkError> {
        let snapshot = match kind {
            BoardKind::SaitekOsa => BoardEvent::LogicalPieces,
            _ => BoardEvent::Pieces,
        };
        let now = self.now();
        protocol.start(now);
        // The lights as the application last asked (none: off, whatever an earlier session left).
        self.take_requests();
        // Only the lights survive reconnects. A request still on the channel
        // can predate disconnection and must not run on the next board.
        self.engine_move = None;
        self.diagram = None;
        self.show_lights(protocol, now);
        let mut debouncer = Debouncer::new(protocol.debounce());
        let mut connected = false;
        let mut buf = [0u8; 512];
        loop {
            let now = self.now();
            let mut changed = self.take_requests();
            if let (Some(position), Some(followed)) = (self.diagram.take(), &mut self.followed) {
                // A pending reading belongs to the old game.
                debouncer = Debouncer::new(protocol.debounce());
                let setup = followed.sentio.setup(*position);
                followed.started = true;
                followed.differ = setup.lights.unwrap_or_default();
                changed = true;
                for codes in setup.positions {
                    if !self.send(snapshot(codes)) {
                        return Ok(());
                    }
                }
            }
            if changed {
                self.show_lights(protocol, now);
            }
            if let Some(reason) = protocol.failure(now) {
                return Err(LinkError::Io(std::io::Error::other(reason)));
            }
            if let Some((mv, before, flip_opening)) = self.engine_move.take() {
                let notation = match mv.castling_side() {
                    Some(side) if side.is_king_side() => "O-O".into(),
                    Some(_) => "O-O-O".into(),
                    None => mv.to_uci(CastlingMode::Standard).to_string(),
                };
                protocol.engine_move(&notation, &before, flip_opening);
            }
            for message in protocol.outgoing(now) {
                link.write(&message)?;
            }
            let n = link.read(&mut buf, POLL)?;
            let now = self.now();
            let readings = if n > 0 {
                protocol.receive(&buf[..n], now)
            } else {
                Vec::new()
            };
            for reading in readings {
                let mut positions = Vec::new();
                let event = match reading {
                    Reading::Identified(name) => {
                        connected = true;
                        Some(BoardEvent::Connected { trademark: name })
                    }
                    Reading::Pieces(codes) => {
                        positions.push(codes);
                        None
                    }
                    Reading::Occupancy(occupied) => {
                        let followed = self.followed.get_or_insert_with(Followed::default);
                        let out = followed.sentio.occupied(&occupied);
                        for codes in out.positions {
                            followed.started |= is_start(&codes);
                            if followed.started {
                                positions.push(codes);
                            }
                        }
                        if let Some(differ) = out.lights {
                            followed.differ = differ;
                            self.show_lights(protocol, now);
                        }
                        Some(BoardEvent::Occupancy(occupied))
                    }
                    Reading::Battery { percent, charging } => Some(BoardEvent::Note(format!(
                        "{}: battery {percent} %{}",
                        protocol.name(),
                        if charging { ", charging" } else { "" }
                    ))),
                    Reading::Draw => Some(BoardEvent::Draw),
                    Reading::Note(note) => Some(BoardEvent::Note(note)),
                };
                if let Some(event) = event
                    && !self.send(event)
                {
                    return Ok(());
                }
                for codes in positions {
                    if !connected {
                        connected = true;
                        let name = protocol.name().to_string();
                        if !self.send(BoardEvent::Connected { trademark: name }) {
                            return Ok(());
                        }
                    }
                    if let Some(codes) = debouncer.update(codes, now)
                        && !self.send(snapshot(codes))
                    {
                        return Ok(());
                    }
                }
            }
            if let Some(codes) = debouncer.due(now)
                && !self.send(snapshot(codes))
            {
                return Ok(());
            }
        }
    }

    /// A board whose protocol FemtoChess does not speak: said once, as lost, and its link kept
    /// open (nothing sent to it, what it sends dropped: the link may log it) until it fails, so
    /// that it is not opened again every [`RETRY`].
    fn hold(&mut self, link: &mut dyn BoardLink, kind: BoardKind) -> Result<(), LinkError> {
        if !self.send(BoardEvent::Disconnected(Lost::NotSupported(kind))) {
            return Ok(());
        }
        let mut buf = [0u8; 256];
        loop {
            self.take_requests();
            link.read(&mut buf, Duration::from_millis(100))?;
        }
    }
}

#[cfg(test)]
mod tests;
