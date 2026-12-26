//! A desk: the board plugged in, what happens to it and when, and a clock that moves only while
//! the reader waits. [`Desk::run`] has the reader read it, and writes down all that the reader does
//! and says, with the time of each.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use femtochess_eboard_proto::{Field, PieceCode, chesslink};
use femtochess_platform::{BoardKind, BoardLink, LinkError};

use super::super::{BoardEvent, BoardRequest, read_reconnecting};
use crate::board::{Orientation, board_from_codes};

/// How long a board takes to answer, and between two parts of its answer.
const ANSWERS_IN: Duration = Duration::from_millis(10);
const BETWEEN_PARTS: Duration = Duration::from_millis(5);

/// A serial line as the host sets it: its speed, and DTR.
pub(crate) type Line = (u32, bool);

/// A board: the parts of its answer to what it hears.
pub(crate) type Hears = Box<dyn FnMut(&[u8], Line) -> Vec<Vec<u8>> + Send>;

/// How a trace shows the bytes written to a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Hex,
    /// Text with a parity bit on each character (ChessLink), each of which is checked.
    OddParity,
    Text,
}

/// What is plugged in.
#[derive(Clone)]
pub(crate) struct Device {
    pub kind: BoardKind,
    pub probe: &'static [BoardKind],
    /// The line it is opened with; none for a report or a radio.
    pub line: Option<Line>,
    /// The output reports it declares; a write of another is refused, as Windows does.
    pub hid: Option<&'static [u8]>,
    /// The speed at which it is understood, when only one is right.
    pub baud: Option<u32>,
    pub shown: Shown,
    pub hears: Arc<Mutex<Hears>>,
}

impl Device {
    pub(crate) fn new(
        kind: BoardKind,
        hears: impl FnMut(&[u8], Line) -> Vec<Vec<u8>> + Send + 'static,
    ) -> Device {
        Device {
            kind,
            probe: &[],
            line: None,
            hid: None,
            baud: None,
            shown: Shown::Hex,
            hears: Arc::new(Mutex::new(Box::new(hears))),
        }
    }

    /// Behind these USB IDs, opened as the platform's table says.
    pub(crate) fn usb(
        (vid, pid): (u16, u16),
        baud: u32,
        hears: impl FnMut(&[u8], Line) -> Vec<Vec<u8>> + Send + 'static,
    ) -> Device {
        let known = femtochess_platform::usb::known(vid, pid).expect("IDs of the table");
        let line = known.transport.serial().expect("a serial line");
        Device {
            probe: known.probe,
            line: Some((line.baud, line.dtr)),
            baud: Some(baud),
            ..Device::new(known.kind, hears)
        }
    }

    pub(crate) fn shown(self, shown: Shown) -> Device {
        Device { shown, ..self }
    }
}

enum Step {
    Plug(Box<Device>),
    Unplug,
    /// Something is done on the board, which says this of it.
    Touch(Box<dyn FnOnce() -> Vec<Vec<u8>> + Send>),
    Ask(BoardRequest),
}

/// What a trace waits for.
struct World {
    now: Duration,
    ends: Duration,
    ended: bool,
    script: VecDeque<(Duration, Step)>,
    plugged: Option<Device>,
    /// The link open, by its number.
    link: Option<usize>,
    links: usize,
    line: Line,
    /// What the board sent, and when it is there.
    wire: VecDeque<(Duration, Vec<u8>)>,
    events: Option<Receiver<BoardEvent>>,
    requests: Sender<BoardRequest>,
    waits: BTreeSet<Duration>,
    trace: String,
}

thread_local! {
    static DESK: RefCell<Option<Arc<Mutex<World>>>> = const { RefCell::new(None) };
}

fn lock(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world.lock().expect("the desk")
}

/// The time on this thread's desk.
pub(crate) fn now() -> Option<Duration> {
    DESK.with_borrow(|desk| desk.as_ref().map(|world| lock(world).now))
}

/// Lets the time pass on this thread's desk, if it has one.
pub(crate) fn sleep(wait: Duration) -> bool {
    DESK.with_borrow(|desk| {
        let Some(world) = desk else { return false };
        let mut world = lock(world);
        let until = world.now + wait;
        while world.now < until && !world.ended {
            world.pass(until);
        }
        true
    })
}

fn placement(codes: &[PieceCode; Field::COUNT]) -> String {
    board_from_codes(codes, Orientation::WhiteBottom)
        .board_fen()
        .to_string()
}

pub(crate) fn names(fields: &[Field]) -> String {
    let names = fields
        .iter()
        .map(|&f| Orientation::WhiteBottom.square(f).to_string());
    names.collect::<Vec<_>>().join(" ")
}

impl Shown {
    fn text(self, bytes: &[u8]) -> String {
        // A byte said many times over is counted: a frame of lights is 247 bytes long.
        let hex = || {
            let runs = bytes.chunk_by(|a, b| a == b).map(|run| match run.len() {
                n @ 0..4 => vec![format!("{:02x}", run[0]); n].join(" "),
                n => format!("{:02x}×{n}", run[0]),
            });
            runs.collect::<Vec<_>>().join(" ")
        };
        match self {
            Shown::Hex => hex(),
            Shown::Text => format!("{:?}", String::from_utf8_lossy(bytes)),
            Shown::OddParity => {
                assert!(bytes.iter().all(|&b| b == chesslink::odd_parity(b)));
                bytes.iter().map(|&b| char::from(b & 0x7F)).collect()
            }
        }
    }
}

fn event_text(event: BoardEvent) -> String {
    match event {
        BoardEvent::Connected { trademark } => format!("connected: {trademark}"),
        BoardEvent::Occupancy(occupied) => {
            let ranks = occupied.chunks(8).map(|rank| {
                let mark = |&full: &bool| if full { 'x' } else { '.' };
                rank.iter().map(mark).collect::<String>()
            });
            format!("occupied: {}", ranks.collect::<Vec<_>>().join("/"))
        }
        BoardEvent::Pieces(codes) => format!("pieces: {}", placement(&codes)),
        BoardEvent::LogicalPieces(codes) => format!("diagram: {}", placement(&codes)),
        BoardEvent::Draw => "draw".into(),
        BoardEvent::Note(note) => format!("note: {note}"),
        BoardEvent::Disconnected(why) => format!("lost: {why}"),
    }
}

impl World {
    fn note(&mut self, what: &str) {
        let ms = self.now.as_millis();
        writeln!(self.trace, "{ms:>7}  {what}").expect("a string");
    }

    /// Writes down what the reader has said by now.
    fn listen(&mut self) {
        let said: Vec<BoardEvent> = self.events.iter().flat_map(Receiver::try_iter).collect();
        for event in said {
            self.note(&event_text(event));
        }
    }

    /// Lets the time pass until `until`, or the next thing that happens.
    fn pass(&mut self, until: Duration) {
        self.listen();
        let happens = [self.script.front().map(|s| s.0), Some(self.ends)];
        let arrives = self.wire.front().map(|w| w.0).filter(|&at| at > self.now);
        let next = happens.into_iter().flatten().chain(arrives).min();
        self.now = until.min(next.unwrap_or(until)).max(self.now);
        while self.script.front().is_some_and(|s| s.0 <= self.now) {
            let (_, step) = self.script.pop_front().expect("a step");
            self.happens(step);
        }
        if self.now >= self.ends {
            self.ended = true;
            self.events = None;
        }
    }

    fn happens(&mut self, step: Step) {
        match step {
            Step::Plug(device) => {
                self.note("-- plugged in");
                self.plugged = Some(*device);
            }
            Step::Unplug => {
                self.note("-- unplugged");
                self.plugged = None;
                self.link = None;
                self.wire.clear();
            }
            Step::Touch(touch) => {
                let says = touch();
                let baud = self.plugged.as_ref().and_then(|device| device.baud);
                if self.link.is_some() && baud.is_none_or(|baud| baud == self.line.0) {
                    self.board_says(says, Duration::ZERO);
                }
            }
            Step::Ask(request) => {
                self.note(&match &request {
                    BoardRequest::Lights(fields) => format!("-- asked: lights {}", names(fields)),
                    BoardRequest::Follow(_) => "-- asked: follow a diagram".into(),
                    BoardRequest::EngineMove { mv, .. } => format!("-- asked: play {mv}"),
                });
                // The reader may have ended.
                let _ = self.requests.send(request);
            }
        }
    }

    fn board_says(&mut self, parts: Vec<Vec<u8>>, after: Duration) {
        for (part, i) in parts.into_iter().zip(0..) {
            let last = self.wire.back().map_or(Duration::ZERO, |w| w.0);
            let at = self.now + after + BETWEEN_PARTS * i;
            self.wire.push_back((at.max(last), part));
        }
    }

    fn open(&mut self) -> Result<usize, LinkError> {
        self.listen();
        if !self.ended {
            let Some(device) = &self.plugged else {
                self.note("open: nothing there");
                return Err(LinkError::Disconnected);
            };
            let line = device.line;
            self.note(&match line {
                Some((baud, dtr)) => format!("open at {baud}, DTR {dtr}"),
                None => "open".into(),
            });
            self.line = line.unwrap_or_default();
        }
        self.wire.clear();
        self.links += 1;
        self.link = Some(self.links);
        Ok(self.links)
    }

    /// The device at the end of the link `id`.
    fn reached(&self, id: usize) -> Result<&Device, LinkError> {
        let there = self.link == Some(id) && !self.ended;
        let device = self.plugged.as_ref().filter(|_| there);
        device.ok_or(LinkError::Disconnected)
    }

    fn write(&mut self, id: usize, bytes: &[u8]) -> Result<(), LinkError> {
        self.listen();
        let device = self.reached(id)?;
        let shown = device.shown.text(bytes);
        let refused = device.hid.is_some_and(|ids| !ids.contains(&bytes[0]));
        let understood = device.baud.is_none_or(|baud| baud == self.line.0);
        let hears = device.hears.clone();
        if refused {
            self.note(&format!("> {shown}: refused"));
            return Err(std::io::Error::from_raw_os_error(87).into());
        }
        self.note(&format!("> {shown}"));
        if understood {
            let answer = hears.lock().expect("a board")(bytes, self.line);
            self.board_says(answer, ANSWERS_IN);
        }
        Ok(())
    }

    fn set_serial(&mut self, id: usize, line: Line) -> Result<(), LinkError> {
        self.listen();
        if self.reached(id)?.line.is_none() {
            return Err(LinkError::Io(std::io::ErrorKind::Unsupported.into()));
        }
        self.line = line;
        self.note(&format!("line {} baud, DTR {}", line.0, line.1));
        Ok(())
    }

    /// What has come, a part at a time and no more than fits, or nothing after `timeout`.
    fn read(&mut self, id: usize, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        self.waits.insert(timeout);
        let until = self.now + timeout;
        loop {
            self.listen();
            self.reached(id)?;
            if let Some((_, part)) = self.wire.front_mut().filter(|w| w.0 <= self.now) {
                let n = part.len().min(buf.len());
                buf[..n].copy_from_slice(&part[..n]);
                part.drain(..n);
                if part.is_empty() {
                    self.wire.pop_front();
                }
                return Ok(n);
            }
            if self.now >= until {
                return Ok(0);
            }
            self.pass(until);
        }
    }

    fn close(&mut self, id: usize) {
        self.listen();
        if !self.ended {
            self.note("close");
        }
        if self.link == Some(id) {
            self.link = None;
        }
    }
}

/// The host's end of a cable.
struct DeskLink {
    world: Arc<Mutex<World>>,
    id: usize,
    kind: BoardKind,
    probe: &'static [BoardKind],
    hid: Option<&'static [u8]>,
}

impl DeskLink {
    fn open(world: &Arc<Mutex<World>>) -> Result<Box<dyn BoardLink>, LinkError> {
        let mut state = lock(world);
        let id = state.open()?;
        let device = state.plugged.as_ref();
        Ok(Box::new(DeskLink {
            world: world.clone(),
            id,
            kind: device.map_or(BoardKind::EBoard, |d| d.kind),
            probe: device.map_or(&[], |d| d.probe),
            hid: device.and_then(|d| d.hid),
        }))
    }
}

impl Drop for DeskLink {
    fn drop(&mut self) {
        lock(&self.world).close(self.id);
    }
}

impl BoardLink for DeskLink {
    fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
        lock(&self.world).set_serial(self.id, (baud, dtr))
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        lock(&self.world).write(self.id, bytes)
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        lock(&self.world).read(self.id, buf, timeout)
    }

    fn kind(&self) -> BoardKind {
        self.kind
    }

    fn hid_output_reports(&self) -> Option<&[u8]> {
        self.hid
    }

    fn probe(&self) -> &'static [BoardKind] {
        self.probe
    }
}

/// What is on the desk, and what will happen there.
pub(crate) struct Desk {
    device: Device,
    script: Vec<(Duration, Step)>,
}

impl Desk {
    pub(crate) fn with(device: Device) -> Desk {
        Desk {
            device,
            script: Vec::new(),
        }
    }

    fn at(mut self, ms: u64, step: Step) -> Desk {
        self.script.push((Duration::from_millis(ms), step));
        self
    }

    /// Something is done on the board after `ms` milliseconds; what the board says of it.
    pub(crate) fn touch(
        self,
        ms: u64,
        touch: impl FnOnce() -> Vec<Vec<u8>> + Send + 'static,
    ) -> Desk {
        self.at(ms, Step::Touch(Box::new(touch)))
    }

    /// The board says this by itself.
    pub(crate) fn says(self, ms: u64, bytes: impl Into<Vec<u8>>) -> Desk {
        let bytes = bytes.into();
        self.touch(ms, move || vec![bytes])
    }

    /// The board says this again and again, every 100 ms.
    pub(crate) fn repeats(mut self, from: u64, until: u64, bytes: &[u8]) -> Desk {
        for ms in (from..until).step_by(100) {
            self = self.says(ms, bytes);
        }
        self
    }

    pub(crate) fn asks(self, ms: u64, request: BoardRequest) -> Desk {
        self.at(ms, Step::Ask(request))
    }

    pub(crate) fn lights(self, ms: u64, squares: &[&str]) -> Desk {
        let field = |name: &&str| {
            let square = name.parse().expect("a square");
            Orientation::WhiteBottom.field(square)
        };
        let fields = squares.iter().map(field).collect();
        self.asks(ms, BoardRequest::Lights(fields))
    }

    pub(crate) fn unplugged(self, ms: u64) -> Desk {
        self.at(ms, Step::Unplug)
    }

    pub(crate) fn plugged(self, ms: u64, device: &Device) -> Desk {
        self.at(ms, Step::Plug(Box::new(device.clone())))
    }

    /// All that the reader did and said until `ms` milliseconds.
    pub(crate) fn run(mut self, ms: u64) -> String {
        self.script.sort_by_key(|(at, _)| *at);
        let (events, seen) = mpsc::channel();
        let (requests, asked) = mpsc::channel();
        let world = Arc::new(Mutex::new(World {
            now: Duration::ZERO,
            ends: Duration::from_millis(ms),
            ended: false,
            script: self.script.into(),
            plugged: Some(self.device),
            link: None,
            links: 0,
            line: (0, false),
            wire: VecDeque::new(),
            events: Some(seen),
            requests,
            waits: BTreeSet::new(),
            trace: String::new(),
        }));
        DESK.set(Some(world.clone()));
        let link = DeskLink::open(&world).expect("a board on the desk");
        read_reconnecting(link, || DeskLink::open(&world), &events, &asked);
        DESK.set(None);
        let world = lock(&world);
        format!("each read waits {:?}\n{}", world.waits, world.trace)
    }
}
