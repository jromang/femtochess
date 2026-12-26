//! The board's side: pairing with a bridge, and its engine as one of the board's
//! ([`RemoteEngine`]), with the board's own engine taking over when the computer cannot be
//! reached ([`RemoteOrLocal`]).

use std::io;
use std::time::{Duration, Instant};

use femtochess_engines::uci::{self, InfoReader};
use femtochess_engines::{Analysis, Engine, EngineError, Limits, SearchResult, StopFlag};
use femtochess_platform::Connection;
use log::{info, warn};
use shakmaty::{Chess, Position};
use subtle::ConstantTimeEq;

use crate::secret::{BoardOffer, Meeting, Side, Token, Visit};
use crate::{BOARD_OPTIONS, GREETING, LineReader, Refusal, VERSION, is_word};

/// Reads give up after this, so that a stop is heard at once.
const SLICE: Duration = Duration::from_millis(20);
/// The bridge greets and answers within this.
const ANSWER: Duration = Duration::from_secs(5);
/// The computer's owner has this long to accept a pairing.
const PAIRING: Duration = Duration::from_secs(120);
/// After a stop, the engine's move comes within this, or the computer is deemed gone.
const AFTER_STOP: Duration = Duration::from_secs(5);
/// After the computer failed, it is tried again after this; the board's engine plays meanwhile.
const RETRY: Duration = Duration::from_secs(30);
/// And when there is no engine here to play meanwhile.
const RETRY_ALONE: Duration = Duration::from_secs(4);
/// A computer's engine that has not said its name yet.
pub const UNNAMED: &str = "Engine";

/// What went wrong with a computer's engine.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RemoteError {
    /// The network: the computer is off, asleep or gone.
    #[error("the connection: {0}")]
    Io(#[from] io::Error),
    /// No bridge of that computer is heard.
    #[error("not found on the network")]
    NotFound,
    /// The token kept for the computer is not one.
    #[error("the token kept for it cannot be read")]
    Token,
    #[error("refused: {0}")]
    Refused(#[source] Refusal),
    /// The pairing was given up on the board.
    #[error("cancelled")]
    Cancelled,
    /// The other side does not speak the protocol: what it said.
    #[error("not a FemtoChess bridge: {0:?}")]
    Protocol(String),
    /// The bridge speaks another version of it.
    #[error("version {0} of the bridge, the board speaks {VERSION}")]
    Version(u32),
    /// The computer that answers is not the one the board paired with.
    #[error("not the computer the board paired with")]
    Impostor,
}

/// The board, as the bridges know it: its id and its name ("FemtoChess-1A2B").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub id: String,
    pub name: String,
}

/// A pairing: the bridge's id, and the token the board keeps for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paired {
    pub bridge: String,
    pub token: Token,
}

fn send(conn: &mut dyn Connection, line: &str) -> io::Result<()> {
    conn.write_all(format!("{line}\n").as_bytes())?;
    conn.flush()
}

/// The bridge's greeting: its id and its nonce.
fn greeting(
    conn: &mut dyn Connection,
    reader: &mut LineReader,
) -> Result<(String, String), RemoteError> {
    let line = reader.wait_line(conn, ANSWER)?;
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        [GREETING, version, id, nonce]
            if version.parse() == Ok(VERSION) && is_word(id) && is_word(nonce) =>
        {
            Ok((id.to_string(), nonce.to_string()))
        }
        [GREETING, version, ..] => match version.parse() {
            Ok(other) if other != VERSION => Err(RemoteError::Version(other)),
            _ => Err(RemoteError::Protocol(line)),
        },
        ["refused", ..] => Err(refusal(&line)),
        _ => Err(RemoteError::Protocol(line)),
    }
}

/// What a line that is not the one awaited means.
fn refusal(line: &str) -> RemoteError {
    match line.strip_prefix("refused ") {
        Some(why) => RemoteError::Refused(Refusal::read(why)),
        None => RemoteError::Protocol(line.to_string()),
    }
}

/// Asks the bridge on `conn` to pair with `board`. `show` receives the code to put on the screen:
/// the computer's owner accepts there if it is the one the computer shows. `stop` gives up.
pub fn pair(
    mut conn: Box<dyn Connection>,
    board: &Board,
    show: &mut dyn FnMut(&str),
    stop: &StopFlag,
) -> Result<Paired, RemoteError> {
    conn.set_read_timeout(Some(SLICE))?;
    let mut reader = LineReader::default();
    let (bridge, nonce) = greeting(conn.as_mut(), &mut reader)?;
    send(conn.as_mut(), &format!("pair {} {}", board.id, board.name))?;
    let line = reader.wait_line(conn.as_mut(), ANSWER)?;
    let committed = line.strip_prefix("commit ").ok_or_else(|| refusal(&line))?;
    let offer = BoardOffer::new()?;
    send(conn.as_mut(), &format!("key {}", offer.key()))?;
    let line = reader.wait_line(conn.as_mut(), ANSWER)?;
    let (key, salt) = line
        .strip_prefix("open ")
        .and_then(|rest| rest.split_once(' '))
        .ok_or_else(|| refusal(&line))?;
    let meeting = Meeting {
        bridge: &bridge,
        bridge_nonce: &nonce,
        board: &board.id,
    };
    let agreement = offer
        .agree(meeting, committed, key, salt)
        .ok_or(RemoteError::Impostor)?;
    show(&agreement.code);
    let started = Instant::now();
    loop {
        if stop.is_stopped() {
            return Err(RemoteError::Cancelled);
        }
        if started.elapsed() > PAIRING {
            return Err(RemoteError::Refused(Refusal::NotInTime));
        }
        let Some(line) = reader.read_line(conn.as_mut())? else {
            continue;
        };
        return match line.strip_prefix("paired ") {
            Some(receipt) if same(receipt, &agreement.receipt) => Ok(Paired {
                bridge,
                token: agreement.token,
            }),
            Some(_) => Err(RemoteError::Impostor),
            None => Err(refusal(&line)),
        };
    }
}

fn same(given: &str, expected: &str) -> bool {
    given.as_bytes().ct_eq(expected.as_bytes()).into()
}

/// The engine of a computer, over UCI.
pub struct RemoteEngine {
    conn: Box<dyn Connection>,
    reader: LineReader,
    /// The engine's name ("Gaia") and the computer's ("Study PC").
    name: String,
    computer: String,
    lines: usize,
    /// Why the connection failed, once it has.
    broken: Option<EngineError>,
}

impl std::fmt::Debug for RemoteEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteEngine")
            .field("name", &self.name)
            .field("computer", &self.computer)
            .field("broken", &self.broken)
            .finish_non_exhaustive()
    }
}

/// How long a search with limits may last before it is stopped: its own limits, and a margin.
fn budget(position: &Chess, limits: &Limits) -> Duration {
    let margin = Duration::from_secs(10);
    if let Some(movetime) = limits.movetime {
        return movetime + margin;
    }
    if let Some(clock) = limits.clock {
        let own = position.turn().fold_wb(clock.white, clock.black);
        return own / 4 + clock.increment + margin;
    }
    Duration::from_secs(600)
}

impl RemoteEngine {
    /// Connects as `board`, which holds `token` for the bridge on `conn`, and readies its
    /// engine. The computer proves that it is the one the board paired with before anything else
    /// is said to it.
    pub fn connect(
        mut conn: Box<dyn Connection>,
        board: &Board,
        token: &Token,
    ) -> Result<RemoteEngine, RemoteError> {
        conn.set_read_timeout(Some(SLICE))?;
        let mut reader = LineReader::default();
        let (bridge, bridge_nonce) = greeting(conn.as_mut(), &mut reader)?;
        let board_nonce = femtochess_random::secret::hex::<16>()?;
        let visit = Visit {
            bridge: &bridge,
            bridge_nonce: &bridge_nonce,
            board: &board.id,
            board_nonce: &board_nonce,
        };
        let proof = visit.proof(Side::Board, token);
        send(
            conn.as_mut(),
            &format!("auth {} {board_nonce} {proof}", board.id),
        )?;
        let answer = reader.wait_line(conn.as_mut(), ANSWER)?;
        let (proof, computer) = answer
            .strip_prefix("ok ")
            .and_then(|rest| rest.split_once(' '))
            .ok_or_else(|| refusal(&answer))?;
        if !visit.proves(Side::Bridge, token, proof) {
            return Err(RemoteError::Impostor);
        }
        let computer = computer.to_string();
        send(conn.as_mut(), "uci")?;
        let mut name = String::from(UNNAMED);
        loop {
            let line = reader.wait_line(conn.as_mut(), ANSWER * 2)?;
            if let Some(given) = line.strip_prefix("id name ") {
                name = given.trim().to_string();
            }
            if line.trim() == "uciok" {
                break;
            }
        }
        let mut engine = RemoteEngine {
            conn,
            reader,
            name,
            computer,
            lines: 1,
            broken: None,
        };
        engine.ready()?;
        Ok(engine)
    }

    /// The computer's name, as its bridge gives it.
    pub fn computer(&self) -> &str {
        &self.computer
    }

    /// The connection failed: the engine answers no more.
    pub fn is_broken(&self) -> bool {
        self.broken.is_some()
    }

    fn send(&mut self, line: &str) -> io::Result<()> {
        send(self.conn.as_mut(), line)
    }

    /// The connection is lost: the first cause counts, what comes after only follows from it.
    fn fail(&mut self, e: io::Error) {
        if self.broken.is_none() {
            self.broken = Some(EngineError::unreachable(RemoteError::Io(e)));
        }
    }

    fn ready(&mut self) -> io::Result<()> {
        self.send("isready")?;
        loop {
            if self
                .reader
                .wait_line(self.conn.as_mut(), ANSWER * 6)?
                .trim()
                == "readyok"
            {
                return Ok(());
            }
        }
    }

    fn search(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut dyn FnMut(Analysis),
    ) -> Option<SearchResult> {
        if self.is_broken() {
            return None;
        }
        match self.try_search(position, history, limits, lines, report) {
            Ok(result) => result,
            Err(e) => {
                self.fail(e);
                None
            }
        }
    }

    fn try_search(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut dyn FnMut(Analysis),
    ) -> io::Result<Option<SearchResult>> {
        let lines = lines.max(1);
        if lines != self.lines {
            self.send(&format!("setoption name MultiPV value {lines}"))?;
            self.lines = lines;
        }
        self.send(&uci::position_command(position, history))?;
        self.send(&uci::go_command(limits))?;
        let deadline = (!limits.infinite).then(|| Instant::now() + budget(position, limits));
        let mut info = InfoReader::default();
        let mut last: Option<Analysis> = None;
        let mut stopped: Option<Instant> = None;
        loop {
            let late = deadline.is_some_and(|d| Instant::now() > d);
            if stopped.is_none() && (limits.stop.is_stopped() || late) {
                self.send("stop")?;
                stopped = Some(Instant::now());
            }
            if stopped.is_some_and(|t| t.elapsed() > AFTER_STOP) {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let Some(line) = self.reader.read_line(self.conn.as_mut())? else {
                continue;
            };
            if let Some(rest) = line.strip_prefix("bestmove") {
                let mut words = rest.split_whitespace();
                let best = words.next().and_then(|w| uci::read_move(position, w));
                let ponder = match (best, words.next(), words.next()) {
                    (Some(best), Some("ponder"), Some(text)) => {
                        let mut after = position.clone();
                        after.play_unchecked(best);
                        uci::read_move(&after, text)
                    }
                    _ => None,
                };
                let score = last
                    .as_ref()
                    .and_then(|a| a.lines.first())
                    .and_then(|l| l.score);
                return Ok(best.map(|best| SearchResult {
                    best,
                    ponder,
                    score,
                }));
            }
            if let Some(analysis) = info.read(&line, position) {
                last = Some(analysis.clone());
                report(analysis.clone());
            }
        }
    }
}

impl Engine for RemoteEngine {
    fn name(&self) -> &str {
        &self.name
    }

    /// Only the options a board may set reach the computer's engine.
    fn set_option(&mut self, name: &str, value: &str) {
        if BOARD_OPTIONS.contains(&name) {
            let sent = self.send(&format!("setoption name {name} value {value}"));
            if let Err(e) = sent {
                self.fail(e);
            }
        }
    }

    fn new_game(&mut self) {
        if let Err(e) = self.send("ucinewgame").and_then(|()| self.ready()) {
            self.fail(e);
        }
    }

    fn failure(&self) -> Option<EngineError> {
        self.broken.clone()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.search(position, history, limits, 1, &mut |_| {})
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.search(position, history, limits, 1, report)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.search(position, history, limits, lines, report)
    }
}

impl Drop for RemoteEngine {
    fn drop(&mut self) {
        if !self.is_broken() {
            // The bridge ends the engine as well when the connection closes.
            let _ = send(self.conn.as_mut(), "quit");
        }
    }
}

/// Connects to the computer's engine.
pub type Connect = Box<dyn FnMut() -> Result<RemoteEngine, RemoteError> + Send>;

/// The computer's engine while it answers, else the board's own (if it has one): the computer
/// is tried again a little later.
pub struct RemoteOrLocal {
    connect: Connect,
    remote: Option<RemoteEngine>,
    local: Option<Box<dyn Engine>>,
    retry: Option<Instant>,
    name: String,
    /// What went wrong last with the computer, while it is not the one playing.
    trouble: Option<EngineError>,
}

impl std::fmt::Debug for RemoteOrLocal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RemoteOrLocal")
            .field("name", &self.name)
            .field("remote", &self.remote)
            .field("trouble", &self.trouble)
            .finish_non_exhaustive()
    }
}

impl RemoteOrLocal {
    pub fn new(connect: Connect, local: Option<Box<dyn Engine>>) -> RemoteOrLocal {
        let name = local.as_ref().map_or(UNNAMED, |e| e.name()).to_string();
        RemoteOrLocal {
            connect,
            remote: None,
            local,
            retry: None,
            name,
            trouble: None,
        }
    }

    /// The computer's engine is the one playing.
    pub fn is_remote(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| !r.is_broken())
    }

    /// What went wrong last with the computer, if it is not the one playing.
    pub fn trouble(&self) -> Option<&EngineError> {
        self.trouble.as_ref()
    }

    /// How long until the computer is tried again.
    fn wait(&self) -> Duration {
        if self.local.is_some() {
            RETRY
        } else {
            RETRY_ALONE
        }
    }

    /// The computer does not play: it is tried again a little later. Said once, however many
    /// tries fail.
    fn lost(&mut self, why: EngineError, now: Instant) {
        if self.trouble.is_none() {
            warn!("the computer's engine: {why}");
        }
        self.trouble = Some(why);
        self.retry = Some(now + self.wait());
    }

    /// The computer's engine, connected if it can be now.
    fn remote(&mut self) -> Option<&mut RemoteEngine> {
        let now = Instant::now();
        if self.remote.as_ref().is_some_and(RemoteEngine::is_broken) {
            let broken = self.remote.take().and_then(|remote| remote.broken.clone());
            if let Some(broken) = broken {
                self.lost(broken, now);
            }
        }
        if self.remote.is_none() && self.retry.is_none_or(|at| now >= at) {
            match (self.connect)() {
                Ok(remote) => {
                    info!("{}: its {} plays", remote.computer(), remote.name());
                    self.trouble = None;
                    self.remote = Some(remote);
                }
                Err(e) => self.lost(EngineError::unreachable(e), now),
            }
        }
        self.name = match &self.remote {
            Some(remote) => remote.name().to_string(),
            None => self
                .local
                .as_ref()
                .map_or(UNNAMED, |e| e.name())
                .to_string(),
        };
        self.remote.as_mut()
    }

    fn run(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        if let Some(remote) = self.remote() {
            let result = remote.analyze(position, history, limits, lines, report);
            if !remote.is_broken() {
                return result;
            }
            self.remote();
        }
        self.local
            .as_mut()?
            .analyze(position, history, limits, lines, report)
    }
}

impl Engine for RemoteOrLocal {
    fn name(&self) -> &str {
        &self.name
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if let Some(remote) = self.remote.as_mut() {
            remote.set_option(name, value);
        }
        if let Some(local) = self.local.as_mut() {
            local.set_option(name, value);
        }
    }

    fn new_game(&mut self) {
        if let Some(remote) = self.remote() {
            remote.new_game();
        }
        if let Some(local) = self.local.as_mut() {
            local.new_game();
        }
    }

    /// The engine here failed, or the computer did and there is none here to play in its place.
    fn failure(&self) -> Option<EngineError> {
        if self.is_remote() {
            return None;
        }
        match &self.local {
            Some(local) => local.failure(),
            None => self.trouble.clone(),
        }
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.run(position, history, limits, 1, &mut |_| {})
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.run(position, history, limits, 1, report)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.run(position, history, limits, lines, report)
    }
}
