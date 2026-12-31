//! Saitek OSA serial link. The board reports moves, unlike the position-based
//! boards in [`crate::protocol`]. Use 8N1 at the board's configured baud rate.

use crate::{Debounce, Field, PieceCode, Protocol, Reading};
use std::collections::VecDeque;
use std::time::Duration;

pub const OPEN: &[u8] = b"o\r";
/// A previous probe at the wrong speed can leave junk on the command line.
/// Retry once on a clean line after the board refuses the short form.
pub const RETRY_OPEN: &[u8] = b"OPEN\r";
pub const CLOSE: &[u8] = b"CLOSE\r";
pub const POSITION: &[u8] = b"POSITION\r";

const TIMEOUT: Duration = Duration::from_secs(5);
// Allow a slow BOARD ON prompt to follow a stray byte before retrying.
const BOARD_ON_GRACE: Duration = Duration::from_secs(2);
const IDLE_POLL: Duration = Duration::from_secs(15);
// Like PicoChess, allow the board to finish a physical NEW GAME reset.
// The Renaissance can repeat the line and silently drop commands in between.
const NEW_GAME_SETTLE: Duration = Duration::from_millis(1500);
// Give the source time to light. After PLAY, Analyst D can acknowledge a
// key within 350 ms of ANALYSIS without displaying the destination.
const SOURCE_LIGHT: Duration = Duration::from_millis(600);
// The Renaissance keeps flashing the last move even after it has been
// copied. Give it several cycles, then restore normal sensor guidance.
const SHOW_MOVE: Duration = Duration::from_secs(4);

/// UCI coordinates or explicit castling (O-O or O-O-O).
fn move_command(mv: &str) -> Option<String> {
    let notation = match mv {
        "O-O" | "O-O-O" => mv.to_owned(),
        _ => {
            let [
                b'a'..=b'h',
                b'1'..=b'8',
                b'a'..=b'h',
                b'1'..=b'8',
                suffix @ ..,
            ] = mv.as_bytes()
            else {
                return None;
            };
            let mut s = format!("{}-{}", mv.get(..2)?, mv.get(2..4)?);
            match suffix {
                [] => (),
                [p @ (b'q' | b'n' | b'b' | b'r')] => {
                    s.push('/');
                    s.push(*p as char);
                }
                _ => return None,
            }
            s.to_ascii_uppercase()
        }
    };
    Some(format!("MOVE {notation}\r"))
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Open,
    RetryOpen,
    BoardOff,
    Move { line: String, expected: String },
    Guide,
    BoardOn,
    RetryBoardOn,
    New,
    Play,
    Analysis,
    Game { empty: bool },
    Position,
}

impl Command {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Open => OPEN,
            Self::RetryOpen => RETRY_OPEN,
            Self::BoardOff => b"BOARD OFF\r",
            Self::Move { line, .. } => line.as_bytes(),
            // The first minus key shows the last move. A serial TAKEBACK
            // would undo it and flash the player's preceding move.
            Self::Guide => b"-\r",
            Self::BoardOn | Self::RetryBoardOn => b"BOARD ON\r",
            Self::New => b"NEW\r",
            Self::Play => b"PLAY\r",
            Self::Analysis => b"ANALYSIS\r",
            Self::Game { .. } => b"GAME\r",
            Self::Position => POSITION,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event<M = String> {
    Greeting(String),
    Ready,
    Refused,
    NewGame,
    Takeback,
    /// Lowercase coordinate move including optional promotion, or O-O / O-O-O.
    Move(M),
    Draw,
    /// Includes position rows, clocks and decisive results.
    Line(String),
    Overflow,
}

/// A prompt ends in ETB. The board also uses ETB after White's move,
/// which must not acknowledge an outstanding command.
#[derive(Debug, Default)]
pub struct Decoder {
    line: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, byte: u8) -> Option<Event> {
        self.decode(byte, |mv| mv.notation)
    }

    // The session needs the piece and capture marker as well as coordinates.
    fn decode<M>(&mut self, byte: u8, report: impl FnOnce(ReportedMove) -> M) -> Option<Event<M>> {
        match byte {
            b'\r' | b'\n' | 0x17 => {
                let line = std::mem::take(&mut self.line);
                if line.len() > 128 {
                    return Some(Event::Overflow);
                }
                let raw = String::from_utf8_lossy(&line);
                let text = raw.trim();
                match text {
                    "" => None,
                    ">" if byte == 0x17 => Some(Event::Ready),
                    "New Game" => Some(Event::NewGame),
                    "Takeback" => Some(Event::Takeback),
                    ".5-.5" | "1/2-1/2" => Some(Event::Draw),
                    _ if text.ends_with("???") => Some(Event::Refused),
                    _ if text.starts_with("- Saitek OSA (")
                        || text.starts_with("- Leonardo Chess System -") =>
                    {
                        Some(Event::Greeting(text.into()))
                    }
                    _ => Some(parse_move(text).map_or_else(
                        || Event::Line(raw.into_owned()),
                        |mv| Event::Move(report(mv)),
                    )),
                }
            }
            0x11 | 0x13 => None,
            _ => {
                if self.line.len() <= 128 {
                    self.line.push(byte);
                }
                None
            }
        }
    }
}

/// Keep the board's capture marker and the side of a castle. Only White's
/// column has a move number, even with the sensors flipped by PLAY.
#[derive(Debug, PartialEq, Eq)]
struct ReportedMove {
    notation: String,
    piece: char,
    capture: bool,
    en_passant: bool,
}

fn parse_move(line: &str) -> Option<ReportedMove> {
    let mut fields = line.split_ascii_whitespace();
    let first = fields.next()?;
    let white = first
        .strip_suffix('.')
        .is_some_and(|s| s.parse::<u16>().is_ok());
    let token = if white { fields.next()? } else { first };
    let notation = parse_token(token)?;
    let role = match token.chars().next()? {
        'O' => 'K',
        c if c.is_ascii_uppercase() => c,
        _ => 'P',
    };
    Some(ReportedMove {
        notation,
        piece: if white {
            role
        } else {
            role.to_ascii_lowercase()
        },
        capture: token.contains('x'),
        en_passant: token.trim_end_matches('+').ends_with("ep"),
    })
}

fn parse_token(token: &str) -> Option<String> {
    let token = token.trim_end_matches('+');
    if matches!(token, "O-O" | "O-O-O") {
        return Some(token.into());
    }
    let token = token
        .strip_prefix(['K', 'Q', 'R', 'B', 'N', 'P'])
        .unwrap_or(token);
    let token = token.strip_suffix("ep").unwrap_or(token);
    let [
        a @ b'a'..=b'h',
        b @ b'1'..=b'8',
        b'-' | b'x',
        c @ b'a'..=b'h',
        d @ b'1'..=b'8',
        rest @ ..,
    ] = token.as_bytes()
    else {
        return None;
    };
    let mut uci = format!("{}{}{}{}", *a as char, *b as char, *c as char, *d as char);
    match rest {
        [] => (),
        [b'/', piece @ (b'Q' | b'R' | b'B' | b'N')] => uci.push(piece.to_ascii_lowercase() as char),
        _ => return None,
    }
    Some(uci)
}

type Pieces = [PieceCode; Field::COUNT];

impl ReportedMove {
    /// The Saitek already accepted this move. Update its logical diagram
    /// only when the pieces agree. The session still checks legality.
    fn apply(&self, mut codes: Pieces) -> Option<Pieces> {
        let white = self.piece.is_ascii_uppercase();
        if matches!(self.notation.as_str(), "O-O" | "O-O-O") {
            let (base, king, rook) = if white {
                (56, PieceCode::WhiteKing, PieceCode::WhiteRook)
            } else {
                (0, PieceCode::BlackKing, PieceCode::BlackRook)
            };
            let (from, to, dest) = if self.notation == "O-O" {
                (7, 5, 6)
            } else {
                (0, 3, 2)
            };
            if codes[base + 4] != king
                || codes[base + from] != rook
                || !codes[base + to].is_empty()
                || !codes[base + dest].is_empty()
            {
                return None;
            }
            codes.swap(base + 4, base + dest);
            codes.swap(base + from, base + to);
            return Some(codes);
        }
        let [a, b, c, d, suffix @ ..] = self.notation.as_bytes() else {
            return None;
        };
        let from = Field::from_file_rank(a - b'a', b - b'1')?;
        let to = Field::from_file_rank(c - b'a', d - b'1')?;
        let pawn = self.piece.eq_ignore_ascii_case(&'p');
        if codes[from.index()].fen_char()? != self.piece
            || (pawn && (a != c) != self.capture)
            || (self.piece.eq_ignore_ascii_case(&'k') && a.abs_diff(*c) > 1)
        {
            return None;
        }
        let target = codes[to.index()];
        if self.en_passant {
            let victim = Field::from_file_rank(to.file(), from.rank())?;
            let (rank, next, enemy) = if white {
                (4, 5, PieceCode::BlackPawn)
            } else {
                (3, 2, PieceCode::WhitePawn)
            };
            if !pawn
                || !self.capture
                || !target.is_empty()
                || a.abs_diff(*c) != 1
                || from.rank() != rank
                || to.rank() != next
                || codes[victim.index()] != enemy
            {
                return None;
            }
            codes[victim.index()] = PieceCode::Empty;
        } else if self.capture {
            let taken = target.fen_char()?;
            if taken.is_ascii_uppercase() == white || taken.eq_ignore_ascii_case(&'k') {
                return None;
            }
        } else if !target.is_empty() {
            return None;
        }
        let promotion_rank = if white { 7 } else { 0 };
        codes[to.index()] = match suffix {
            [p] if pawn && to.rank() == promotion_rank => {
                PieceCode::from_fen_char(if white { p.to_ascii_uppercase() } else { *p } as char)?
            }
            [] if !pawn || !matches!(to.rank(), 0 | 7) => codes[from.index()],
            _ => return None,
        };
        codes[from.index()] = PieceCode::Empty;
        Some(codes)
    }
}

#[derive(Debug, Default)]
enum Transfer {
    #[default]
    Idle,
    Awaiting {
        command: Command,
        sent: Duration,
    },
    Resetting {
        until: Duration,
    },
    ShowingSource {
        until: Duration,
    },
    ShowingMove {
        until: Duration,
    },
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Firmware {
    #[default]
    Unknown,
    Renaissance,
    Other,
}

/// One command in flight. A diagram is authoritative on connection, on
/// takeback and when a move is uncertain. Never retry a MOVE.
#[derive(Debug, Default)]
pub struct Osa {
    decoder: Decoder,
    firmware: Firmware,
    queue: VecDeque<Command>,
    transfer: Transfer,
    diagram: Vec<PieceCode>,
    retrying_position: bool,
    check_orientation: bool,
    position: Option<Pieces>,
    last_move: Option<ReportedMove>,
    echo: Option<ReportedMove>,
    poll_moves: Vec<ReportedMove>,
    draw_pending: bool,
    poll_at: Option<Duration>,
    fault: Option<&'static str>,
    paused_until: Option<Duration>,
}

impl Osa {
    fn refresh(&mut self) {
        if !self.queue.contains(&Command::Position) {
            self.queue.push_back(Command::Position);
        }
    }

    fn cancel_guidance(&mut self) {
        if matches!(
            self.transfer,
            Transfer::ShowingSource { .. } | Transfer::ShowingMove { .. }
        ) {
            self.transfer = Transfer::Idle;
        }
    }

    fn clear_position(&mut self, check_orientation: bool) {
        self.cancel_guidance();
        self.check_orientation = check_orientation;
        self.position = None;
        self.last_move = None;
        self.echo = None;
        self.poll_moves.clear();
        self.draw_pending = false;
        self.queue.clear();
    }

    /// Restore the board even if the previous link broke after BOARD OFF.
    fn synchronise(&mut self, check_orientation: bool) {
        self.clear_position(check_orientation);
        self.queue
            .extend([Command::BoardOn, Command::Analysis, Command::Position]);
    }

    fn physical_reset(&mut self, now: Duration) {
        // A button press can interrupt a command without returning its prompt.
        // Discard the partial reply and silence the engine before enabling input.
        self.transfer = Transfer::Resetting {
            until: now + NEW_GAME_SETTLE,
        };
        self.diagram.clear();
        self.retrying_position = false;
        self.clear_position(false);
        self.queue
            .extend([Command::Analysis, Command::BoardOn, Command::Position]);
    }

    fn awaiting(&self) -> Option<&Command> {
        match &self.transfer {
            Transfer::Awaiting { command, .. } => Some(command),
            _ => None,
        }
    }

    fn ready(&mut self, now: Duration, out: &mut Vec<Reading>) {
        let Transfer::Awaiting { command: cmd, .. } = std::mem::take(&mut self.transfer) else {
            return;
        };
        if cmd == Command::Open && self.queue.front() == Some(&Command::RetryOpen) {
            return;
        }
        if !self.recognised() {
            self.fault = Some("OSA prompt without identification");
            return;
        }
        if cmd == Command::Guide && self.queue.is_empty() && !self.draw_pending {
            self.transfer = Transfer::ShowingMove {
                until: now + SHOW_MOVE,
            };
        }
        // Only show a confirmed engine move. If its echo is absent or
        // inconsistent the last move may still be the player's.
        if cmd == Command::Analysis
            && self.queue.front() == Some(&Command::Position)
            && let Some(mv) = self.echo.take()
            && self.apply_move(mv, now, out)
        {
            self.queue.pop_front();
            if self.firmware == Firmware::Renaissance && !self.draw_pending {
                self.transfer = Transfer::ShowingSource {
                    until: now + SOURCE_LIGHT,
                };
            }
        }
        if let Command::Game { empty } = cmd {
            // GAME lists the moves up to the current ply. A repetition of
            // the starting position must not erase the game on reconnect.
            if self.queue.is_empty() {
                if empty {
                    self.queue
                        .extend([Command::New, Command::Analysis, Command::BoardOn]);
                }
                self.refresh();
            }
            return;
        }
        if cmd != Command::Position {
            return;
        }
        self.finish_position(now, out);
    }

    fn finish_position(&mut self, now: Duration, out: &mut Vec<Reading>) {
        let Ok(codes) = std::mem::take(&mut self.diagram).try_into() else {
            // The FTDI trace occasionally has a stray byte and/or ???
            // instead of a diagram. Retry this read once after the prompt.
            if self.retrying_position {
                self.fault = Some("OSA incomplete position");
            } else {
                self.retrying_position = true;
                self.queue.push_front(Command::Position);
            }
            return;
        };
        self.retrying_position = false;
        // A takeback can interrupt a poll. Wait for the new diagram.
        if self.position.is_none() && !self.queue.is_empty() {
            return;
        }
        // PLAY can leave the sensors reversed even after undoing ply one.
        // POSITION is always logical, so check the history before NEW.
        if std::mem::take(&mut self.check_orientation) && codes == crate::certabo::start_position()
        {
            if self.poll_moves.is_empty() {
                self.queue.push_back(Command::Game { empty: true });
            } else {
                self.poll_moves.clear();
                self.refresh();
            }
            return;
        }
        self.poll_at = Some(now + IDLE_POLL);
        // Two moves can both precede the prompt.
        // The diagram may already include either ply. Deliver both in
        // order only if the diagram agrees with the reported sequence.
        let moves = std::mem::take(&mut self.poll_moves);
        if !moves.is_empty() && self.matches_poll(&moves, &codes) {
            for mv in moves {
                if !self.apply_move(mv, now, out) {
                    self.refresh();
                    break;
                }
            }
            return;
        }
        if self.position != Some(codes) {
            self.last_move = None;
            // A poll can already be in progress when the engine answers.
            // If the player changed the position, discard the stale reply.
            if matches!(self.queue.front(), Some(Command::BoardOff | Command::New)) {
                self.queue.clear();
            }
            self.position = Some(codes);
            out.push(Reading::Pieces(codes));
        }
    }

    fn matches_poll(&self, moves: &[ReportedMove], codes: &Pieces) -> bool {
        let mut position = self.position;
        if position.as_ref() == Some(codes) {
            return true;
        }
        moves.iter().any(|mv| {
            position = position.and_then(|before| mv.apply(before));
            position.as_ref() == Some(codes)
        })
    }

    fn apply_move(&mut self, mv: ReportedMove, now: Duration, out: &mut Vec<Reading>) -> bool {
        let Some(codes) = self.position.and_then(|before| mv.apply(before)) else {
            return false;
        };
        self.position = Some(codes);
        self.last_move = Some(mv);
        self.poll_at = Some(now + IDLE_POLL);
        out.push(Reading::Pieces(codes));
        true
    }

    fn reported_move(&mut self, mv: ReportedMove, now: Duration, out: &mut Vec<Reading>) {
        // A Renaissance can repeat a line within 64 ms. In particular,
        // sending POSITION here can collide with the repeated Black move
        // and leave us waiting for a prompt that never comes.
        if self.last_move.as_ref() == Some(&mv) || self.echo.as_ref() == Some(&mv) {
            return;
        }
        self.cancel_guidance();
        if self.queue.iter().any(|cmd| {
            matches!(
                cmd,
                Command::Move { .. } | Command::Game { .. } | Command::New
            )
        }) {
            self.synchronise(false);
        } else if let Some(Command::Move { expected, .. }) = self.awaiting() {
            self.echo = (*expected == mv.notation).then_some(mv);
        } else if self.awaiting() == Some(&Command::Position) && self.queue.is_empty() {
            if self.poll_moves.last() != Some(&mv) {
                // Bound notifications to one pair of moves per diagram.
                if self.poll_moves.len() == 2 {
                    self.poll_moves.clear();
                    self.refresh();
                } else {
                    self.poll_moves.push(mv);
                }
            }
        } else if self.awaiting().is_some()
            || !self.queue.is_empty()
            || !self.apply_move(mv, now, out)
        {
            self.echo = None;
            self.refresh();
        }
    }

    // On the FTDI link an isolated non-ASCII byte can replace the whole
    // BOARD ON reply. Enabling sensors is idempotent. Never retry a key or MOVE.
    fn damaged_board_on(&self) -> bool {
        self.awaiting() == Some(&Command::BoardOn)
            && matches!(self.decoder.line.as_slice(), [0x80..=0xff])
    }

    fn row(&mut self, line: &str) {
        let mut row = [PieceCode::Empty; 8];
        let mut tokens = line.split_ascii_whitespace();
        for code in &mut row {
            let Some(token) = tokens.next() else { return };
            if token.len() != 1 {
                return;
            }
            if token != "-" {
                let Some(piece) = PieceCode::from_fen_char(token.as_bytes()[0] as char) else {
                    return;
                };
                *code = piece;
            }
        }
        if tokens.next().is_none() && self.diagram.len() <= 64 {
            self.diagram.extend(row);
        }
    }
}

impl Protocol for Osa {
    fn name(&self) -> &'static str {
        "Saitek OSA"
    }
    fn start(&mut self, _: Duration) {
        *self = Self::default();
        self.synchronise(true);
        self.queue.push_front(Command::Open);
    }

    fn recognised(&self) -> bool {
        self.firmware != Firmware::Unknown
    }

    fn debounce(&self) -> Debounce {
        Debounce::None
    }

    fn lights(&mut self, _: &[Field], _: Duration) {}

    fn engine_move(&mut self, mv: &str, before: &[PieceCode; Field::COUNT], flip_opening: bool) {
        if self.position.as_ref() != Some(before)
            || !self.poll_moves.is_empty()
            || !self.queue.is_empty()
            || matches!(self.awaiting(), Some(cmd) if cmd != &Command::Position)
        {
            return;
        }
        if let Some(line) = move_command(mv) {
            self.cancel_guidance();
            // PicoChess's OSA driver flips the sensors with PLAY just after NEW.
            // Analyst D needs ANALYSIS before the first MOVE to stop its own
            // engine. NORMAL would undo the flip on the next reply.
            if flip_opening && crate::certabo::is_start(before) {
                self.queue.extend([
                    Command::New,
                    Command::BoardOff,
                    Command::Play,
                    Command::Analysis,
                ]);
            } else {
                self.queue.push_back(Command::BoardOff);
            }
            self.queue.extend([
                Command::Move {
                    line,
                    expected: mv.into(),
                },
                Command::BoardOn,
                Command::Analysis,
                Command::Position,
            ]);
        }
    }

    fn failure(&self, now: Duration) -> Option<&'static str> {
        if self.paused_until.is_some_and(|deadline| now >= deadline)
            || matches!(self.transfer, Transfer::Awaiting { sent, .. }
                if now.saturating_sub(sent) >= TIMEOUT && !self.damaged_board_on())
        {
            return Some("OSA response timed out");
        }
        self.fault
    }

    fn outgoing(&mut self, now: Duration) -> Vec<Vec<u8>> {
        if self.fault.is_some() || self.paused_until.is_some() {
            return vec![];
        }
        match self.transfer {
            Transfer::Awaiting { sent, .. }
                if now.saturating_sub(sent) >= BOARD_ON_GRACE && self.damaged_board_on() =>
            {
                self.decoder.line.clear();
                self.queue.push_front(Command::RetryBoardOn);
            }
            Transfer::Awaiting { .. } => return vec![],
            Transfer::Resetting { until }
            | Transfer::ShowingSource { until }
            | Transfer::ShowingMove { until }
                if now < until =>
            {
                return vec![];
            }
            Transfer::ShowingSource { .. } => self.queue.push_front(Command::Guide),
            Transfer::ShowingMove { .. } => self.queue.push_front(Command::Analysis),
            Transfer::Resetting { .. } | Transfer::Idle => (),
        }
        // Unplugging the DIN cable leaves the FTDI USB device connected.
        if self.queue.is_empty() && self.poll_at.is_some_and(|deadline| now >= deadline) {
            self.refresh();
        }
        let Some(command) = self.queue.pop_front() else {
            return vec![];
        };
        let bytes = command.bytes().to_vec();
        self.transfer = Transfer::Awaiting { command, sent: now };
        vec![bytes]
    }

    fn receive(&mut self, data: &[u8], now: Duration) -> Vec<Reading> {
        let mut out = Vec::new();
        for &byte in data {
            match byte {
                0x13 => self.paused_until = Some(now + TIMEOUT),
                0x11 => self.paused_until = None,
                _ => (),
            }
            let Some(event) = self.decoder.decode(byte, std::convert::identity) else {
                continue;
            };
            match event {
                Event::Greeting(name) => {
                    self.firmware = if name.starts_with("- Saitek OSA (")
                        && name.ends_with(" baud), Version 1.5 -")
                    {
                        Firmware::Renaissance
                    } else {
                        Firmware::Other
                    };
                    out.push(Reading::Identified(name));
                }
                // A stray prompt cannot shorten a reset or the move display.
                Event::Ready | Event::Refused
                    if matches!(
                        self.transfer,
                        Transfer::Resetting { .. }
                            | Transfer::ShowingSource { .. }
                            | Transfer::ShowingMove { .. }
                    ) => {}
                Event::Ready => self.ready(now, &mut out),
                // History lines look like live moves. Any non-empty reply,
                // including a refusal, rules out a safe reset.
                Event::Move(_) | Event::Line(_) | Event::Draw | Event::Refused
                    if let Transfer::Awaiting {
                        command: Command::Game { empty },
                        ..
                    } = &mut self.transfer =>
                {
                    *empty = false;
                }
                Event::Line(line) if self.awaiting() == Some(&Command::Position) => self.row(&line),
                Event::Move(mv) => self.reported_move(mv, now, &mut out),
                Event::Draw => {
                    // The result can follow the prompt in the same read.
                    self.cancel_guidance();
                    self.draw_pending = self.position.is_some();
                }
                // Buffered notifications must not displace a queued OPEN.
                Event::Takeback | Event::NewGame if !self.recognised() => (),
                Event::NewGame if self.awaiting() == Some(&Command::New) => (),
                Event::NewGame => self.physical_reset(now),
                Event::Takeback => self.synchronise(true),
                Event::Refused => {
                    if self.awaiting() == Some(&Command::Open) {
                        if self.queue.front() != Some(&Command::RetryOpen) {
                            self.queue.push_front(Command::RetryOpen);
                        }
                    } else if self.awaiting() == Some(&Command::Position) {
                        self.diagram.clear();
                    } else if self.awaiting() == Some(&Command::Guide) {
                        self.refresh();
                        out.push(Reading::Note("OSA refused move guidance".into()));
                    } else if let Transfer::Awaiting {
                        command: Command::Move { line, expected },
                        ..
                    } = &mut self.transfer
                    {
                        // A late echo cannot confirm a refused command.
                        out.push(Reading::Note(format!("OSA refused {}", line.trim())));
                        expected.clear();
                        self.echo = None;
                    } else {
                        self.fault = Some("OSA command refused");
                    }
                }
                Event::Overflow => self.fault = Some("OSA response too long"),
                Event::Line(_) => (),
            }
            // Analyst D sends ".5-.5" between the MOVE echo and its prompt.
            // Commit the last ply first, including any fallback diagram.
            if self.draw_pending && self.awaiting().is_none() && self.queue.is_empty() {
                self.draw_pending = false;
                out.push(Reading::Draw);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
