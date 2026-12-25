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
const IDLE_POLL: Duration = Duration::from_secs(15);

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
            let mut s = format!("{}-{}", &mv[..2], &mv[2..4]);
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
    BoardOn,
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
            Self::BoardOn => b"BOARD ON\r",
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

/// One command in flight. A diagram is authoritative on connection, on
/// takeback and when a move is uncertain. Never retry a MOVE.
#[derive(Debug, Default)]
pub struct Osa {
    decoder: Decoder,
    identified: bool,
    queue: VecDeque<Command>,
    pending: Option<(Command, Duration)>,
    diagram: Vec<PieceCode>,
    retrying_position: bool,
    check_orientation: bool,
    position: Option<Pieces>,
    last_move: Option<ReportedMove>,
    echo: Option<ReportedMove>,
    poll_move: Option<ReportedMove>,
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

    /// Restore the board even if the previous link broke after BOARD OFF.
    fn synchronise(&mut self, check_orientation: bool) {
        self.check_orientation = check_orientation;
        self.position = None;
        self.last_move = None;
        self.echo = None;
        self.poll_move = None;
        self.draw_pending = false;
        self.queue.clear();
        self.queue
            .extend([Command::BoardOn, Command::Analysis, Command::Position]);
    }

    fn awaiting(&self) -> Option<&Command> {
        self.pending.as_ref().map(|(command, _)| command)
    }

    fn ready(&mut self, now: Duration, out: &mut Vec<Reading>) {
        let Some((cmd, _)) = self.pending.take() else {
            return;
        };
        if cmd == Command::Open && self.queue.front() == Some(&Command::RetryOpen) {
            return;
        }
        if !self.identified {
            self.fault = Some("OSA prompt without identification");
            return;
        }
        // Like PicoChess, finish a confirmed engine move after BOARD ON
        // and ANALYSIS. Keep the queued diagram if its echo is absent or
        // inconsistent. Never count the echo itself as a player move.
        if cmd == Command::Analysis
            && self.queue.front() == Some(&Command::Position)
            && let Some(mv) = self.echo.take()
            && self.apply_move(mv, now, out)
        {
            self.queue.pop_front();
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
            if self.poll_move.take().is_some() {
                self.refresh();
            } else {
                self.queue.push_back(Command::Game { empty: true });
            }
            return;
        }
        self.poll_at = Some(now + IDLE_POLL);
        // The firmware can append a move to an idle diagram before its
        // prompt. Use it if the diagram still shows the previous position.
        if let Some(mv) = self.poll_move.take()
            && self.position == Some(codes)
        {
            if !self.apply_move(mv, now, out) {
                self.refresh();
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
            self.poll_move = Some(mv);
        } else if self.pending.is_some() || !self.queue.is_empty() || !self.apply_move(mv, now, out)
        {
            self.echo = None;
            self.refresh();
        }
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
        self.identified
    }

    fn debounce(&self) -> Debounce {
        Debounce::None
    }

    fn lights(&mut self, _: &[Field], _: Duration) {}

    fn engine_move(&mut self, mv: &str, before: &[PieceCode; Field::COUNT], flip_opening: bool) {
        if self.position.as_ref() != Some(before)
            || self.poll_move.is_some()
            || !self.queue.is_empty()
            || matches!(self.awaiting(), Some(cmd) if cmd != &Command::Position)
        {
            return;
        }
        if let Some(line) = move_command(mv) {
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
            || self
                .pending
                .as_ref()
                .is_some_and(|(_, deadline)| now >= *deadline)
        {
            return Some("OSA response timed out");
        }
        self.fault
    }

    fn outgoing(&mut self, now: Duration) -> Vec<Vec<u8>> {
        if self.pending.is_some() || self.fault.is_some() || self.paused_until.is_some() {
            return vec![];
        }
        // Unplugging the DIN cable leaves the FTDI USB device connected.
        if self.queue.is_empty() && self.poll_at.is_some_and(|deadline| now >= deadline) {
            self.refresh();
        }
        let Some(command) = self.queue.pop_front() else {
            return vec![];
        };
        let bytes = command.bytes().to_vec();
        self.pending = Some((command, now + TIMEOUT));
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
                    self.identified = true;
                    out.push(Reading::Identified(name));
                }
                Event::Ready => self.ready(now, &mut out),
                // History lines look like live moves. Any non-empty reply,
                // including a refusal, rules out a safe reset.
                Event::Move(_) | Event::Line(_) | Event::Draw | Event::Refused
                    if let Some((Command::Game { empty }, _)) = &mut self.pending =>
                {
                    *empty = false;
                }
                Event::Line(line) if self.awaiting() == Some(&Command::Position) => self.row(&line),
                Event::Move(mv) => self.reported_move(mv, now, &mut out),
                Event::Draw => self.draw_pending = self.position.is_some(),
                // Buffered notifications must not displace a queued OPEN.
                Event::Takeback | Event::NewGame if !self.identified => (),
                Event::NewGame if self.awaiting() == Some(&Command::New) => (),
                Event::Takeback | Event::NewGame => {
                    self.synchronise(matches!(event, Event::Takeback));
                }
                Event::Refused => {
                    if self.awaiting() == Some(&Command::Open) {
                        if self.queue.front() != Some(&Command::RetryOpen) {
                            self.queue.push_front(Command::RetryOpen);
                        }
                    } else if self.awaiting() == Some(&Command::Position) {
                        self.diagram.clear();
                    } else if let Some((Command::Move { line, expected }, _)) = &mut self.pending {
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
            if self.draw_pending && self.pending.is_none() && self.queue.is_empty() {
                self.draw_pending = false;
                out.push(Reading::Draw);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn decode(bytes: &[u8]) -> Vec<Event> {
        let mut decoder = Decoder::default();
        bytes.iter().filter_map(|&b| decoder.push(b)).collect()
    }

    #[test]
    fn moves_do_not_acknowledge_commands() {
        assert_eq!(
            decode(b"  1. e2-e4   00:00  \x17 c7-c5   00:04\r\n>\x17"),
            [
                Event::Move("e2e4".into()),
                Event::Move("c7c5".into()),
                Event::Ready
            ]
        );
        for (line, uci) in [
            ("Qd8xd6+", "d8d6"),
            ("e5xd6ep", "e5d6"),
            ("e7-e8/Q++", "e7e8q"),
            ("O-O-O", "O-O-O"),
        ] {
            assert_eq!(parse_move(line).map(|m| m.notation).as_deref(), Some(uci));
        }
    }

    #[test]
    fn recovers_after_noise_and_refusal() {
        let mut stream = vec![b'a'; 500];
        stream.extend_from_slice(b"\r\n???\r\n>\x17New Game\r\nTakeback\r\n");
        assert_eq!(
            decode(&stream),
            [
                Event::Overflow,
                Event::Refused,
                Event::Ready,
                Event::NewGame,
                Event::Takeback
            ]
        );
    }

    #[test]
    fn a_refused_open_is_retried_only_once_and_only_after_the_prompt() {
        let now = Duration::ZERO;
        let mut osa = Osa::default();
        osa.start(now);
        assert_eq!(osa.outgoing(now), [OPEN]);
        osa.receive(b"\r\n???\r\n>", now);
        assert!(osa.outgoing(now).is_empty());
        osa.receive(b"\x17", now);
        assert_eq!(osa.outgoing(now), [RETRY_OPEN]);
        osa.receive(b"\r\n???\r\n>\x17", now);
        assert!(osa.failure(now).is_some());
        assert!(osa.outgoing(now).is_empty());
        assert!(!osa.recognised());
    }

    #[test]
    fn only_a_committed_move_sends_move_and_rejection_restores_the_board() {
        let now = Duration::ZERO;
        let before = [PieceCode::Empty; 64];
        let mut osa = Osa {
            identified: true,
            position: Some(before),
            ..Osa::default()
        };
        osa.lights(
            &[Field::new(52).expect("e2"), Field::new(36).expect("e4")],
            now,
        );
        assert!(osa.outgoing(now).is_empty());
        osa.engine_move("e7e8q", &before, false);
        let prompt = b">\x17";
        for command in [
            "BOARD OFF\r",
            "MOVE E7-E8/Q\r",
            "BOARD ON\r",
            "ANALYSIS\r",
            "POSITION\r",
        ] {
            assert_eq!(osa.outgoing(now), [command.as_bytes()]);
            assert!(osa.outgoing(now).is_empty());
            if command.starts_with("MOVE") {
                assert!(matches!(
                    osa.receive(b"???\r\n", now).as_slice(),
                    [Reading::Note(_)]
                ));
            }
            if command == "POSITION\r" {
                break;
            }
            osa.receive(prompt, now);
        }
        let incomplete = b"r n b q k b n r\r\n>\x17";
        assert!(osa.receive(incomplete, now).is_empty());
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert!(osa.receive(incomplete, now).is_empty());
        assert_eq!(osa.failure(now), Some("OSA incomplete position"));
        osa.start(now);
        assert_eq!(osa.outgoing(now), [OPEN]);
        assert!(osa.failure(Duration::from_secs(6)).is_some());
        assert_eq!(move_command("O-O").expect("short castle"), "MOVE O-O\r");
        assert!(move_command("e2e4\rNEW").is_none());
    }

    fn idle_board() -> Osa {
        Osa {
            identified: true,
            position: Some([PieceCode::Empty; 64]),
            poll_at: Some(IDLE_POLL),
            ..Osa::default()
        }
    }

    fn diagram(first: char) -> String {
        let mut rows = "- - - - - - - -\r\n".repeat(8);
        rows.replace_range(..1, &first.to_string());
        rows.push_str(">\x17");
        rows
    }

    const START: &[u8] = b"r n b q k b n r\r\np p p p p p p p\r\n\
        - - - - - - - -\r\n- - - - - - - -\r\n- - - - - - - -\r\n- - - - - - - -\r\n\
        P P P P P P P P\r\nR N B Q K B N R\r\n>\x17";

    #[test]
    fn takeback_during_open_restores_white_once_before_reporting_the_start() {
        let now = Duration::ZERO;
        let mut osa = Osa::default();
        osa.start(now);
        assert_eq!(osa.outgoing(now), [OPEN]);
        // Renaissance 1.5, 9600 baud: Takeback arrives before the prompt.
        osa.receive(
            b"- Saitek OSA (9600 baud), Version 1.5 -\r\n  Takeback\r\n>\x17",
            now,
        );
        for cmd in [
            "BOARD ON\r",
            "ANALYSIS\r",
            "POSITION\r",
            "GAME\r",
            "NEW\r",
            "ANALYSIS\r",
            "BOARD ON\r",
        ] {
            assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
            let reply: &[u8] = match cmd {
                "POSITION\r" => START,
                "NEW\r" => b" New Game\r\n>\x17",
                _ => b"\r\n>\x17",
            };
            assert!(osa.receive(reply, now).is_empty());
        }
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert_eq!(
            osa.receive(START, now),
            [Reading::Pieces(crate::certabo::start_position())]
        );
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        assert!(osa.receive(START, IDLE_POLL).is_empty());
        assert!(osa.outgoing(IDLE_POLL).is_empty());
    }

    #[test]
    fn a_repetition_or_an_uncertain_history_never_resets_the_game() {
        let now = Duration::ZERO;
        for history in [
            " 1. Ng1-f3  \x17 Ng8-f6\r\n 2. Nf3-g1  \x17 Nf6-g8\r\n",
            "???\r\n",
            "\u{fffd}\r\n",
        ] {
            let mut osa = idle_board();
            osa.receive(b"Takeback\r\n", now);
            for cmd in ["BOARD ON\r", "ANALYSIS\r"] {
                assert_eq!(osa.outgoing(now), [cmd.as_bytes()]);
                osa.receive(b">\x17", now);
            }
            assert_eq!(osa.outgoing(now), [POSITION]);
            assert!(osa.receive(START, now).is_empty());
            assert_eq!(osa.outgoing(now), [b"GAME\r"]);
            for chunk in history.as_bytes().chunks(3) {
                assert!(osa.receive(chunk, now).is_empty());
                assert!(osa.outgoing(now).is_empty());
            }
            assert!(osa.receive(b">\x17", now).is_empty());
            assert_eq!(osa.outgoing(now), [POSITION]);
            assert_eq!(
                osa.receive(START, now),
                [Reading::Pieces(crate::certabo::start_position())]
            );
            assert!(osa.outgoing(now).is_empty());
        }
    }

    #[test]
    fn a_black_opening_turns_the_sensors_once_and_waits_for_each_prompt() {
        let now = Duration::ZERO;
        let mut osa = idle_board();
        let start = crate::certabo::start_position();
        osa.position = Some(start);
        osa.engine_move("e2e4", &start, true);
        assert_eq!(osa.outgoing(now), [b"NEW\r"]);
        osa.receive(b"  New Game\r\n", now);
        assert!(osa.outgoing(now).is_empty());
        for command in [
            "BOARD OFF\r",
            "PLAY\r",
            "ANALYSIS\r",
            "MOVE E2-E4\r",
            "BOARD ON\r",
            "ANALYSIS\r",
            "POSITION\r",
        ] {
            osa.receive(b">\x17", now);
            assert_eq!(osa.outgoing(now), [command.as_bytes()]);
        }
    }

    #[test]
    fn player_moves_are_immediate_and_engine_echoes_wait_for_analysis() {
        let mut osa = idle_board();
        let now = Duration::ZERO;
        let mut codes = [PieceCode::Empty; 64];
        codes[52] = PieceCode::WhitePawn;
        codes[12] = PieceCode::BlackPawn;
        osa.position = Some(codes);
        codes.swap(52, 36);
        assert!(osa.receive(b"  1. e2-e", now).is_empty());
        assert_eq!(
            osa.receive(b"4   00:01  \x17", now),
            [Reading::Pieces(codes)]
        );
        assert!(osa.outgoing(now).is_empty());
        osa.engine_move("e7e5", &codes, false);
        assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [b"MOVE E7-E5\r"]);
        assert!(osa.receive(b" e7-e5   00:02\r\n>\x17", now).is_empty());
        assert_eq!(osa.position, Some(codes));
        assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
        assert!(osa.receive(b">\x17", now).is_empty());
        assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
        codes.swap(12, 28);
        assert_eq!(osa.receive(b">\x17", now), [Reading::Pieces(codes)]);
        assert!(osa.receive(b" e7-e5   00:02\r\n", now).is_empty());
        assert!(osa.outgoing(now).is_empty());
    }

    #[test]
    fn an_absent_or_mismatched_echo_keeps_the_diagram_check() {
        for echo in ["", "c7-c5\r\n", "???\r\ne7-e5\r\n"] {
            let mut osa = idle_board();
            let now = Duration::ZERO;
            let mut codes = [PieceCode::Empty; 64];
            codes[10] = PieceCode::BlackPawn;
            codes[12] = PieceCode::BlackPawn;
            osa.position = Some(codes);
            osa.engine_move("e7e5", &codes, false);
            for command in ["BOARD OFF\r", "MOVE E7-E5\r", "BOARD ON\r", "ANALYSIS\r"] {
                assert_eq!(osa.outgoing(now), [command.as_bytes()]);
                if command.starts_with("MOVE") {
                    osa.receive(echo.as_bytes(), now);
                }
                assert!(osa.receive(b">\x17", now).is_empty());
            }
            assert_eq!(osa.position, Some(codes));
            assert_eq!(osa.outgoing(now), [POSITION]);
        }
    }

    #[test]
    fn renaissance_black_capture_is_reported_once_without_a_position_request() {
        let mut osa = idle_board();
        let mut codes = [PieceCode::Empty; 64];
        codes[28] = PieceCode::BlackPawn; // e5
        codes[35] = PieceCode::WhitePawn; // d4
        osa.position = Some(codes);
        // FT232R, Renaissance 1.5 at 9600 baud, both automatic and manual.
        let now = Duration::from_millis(35028);
        assert!(osa.receive(b"                      ", now).is_empty());
        codes[28] = PieceCode::Empty;
        codes[35] = PieceCode::BlackPawn;
        assert_eq!(
            osa.receive(b"e5xd4    00:06\r\n", now),
            [Reading::Pieces(codes)]
        );
        assert!(osa.outgoing(now).is_empty());
        let again = now + Duration::from_millis(64);
        assert!(
            osa.receive(b"                               e5xd4    00:06\r\n", again)
                .is_empty()
        );
        assert!(osa.outgoing(again).is_empty());
        assert_eq!(osa.failure(now + TIMEOUT), None);
    }

    #[test]
    fn both_sides_can_castle_in_succession() {
        let now = Duration::ZERO;
        for (castle, rook, king_dest, rook_dest) in [("O-O", 7, 6, 5), ("O-O-O", 0, 2, 3)] {
            let mut osa = idle_board();
            let mut codes = [PieceCode::Empty; 64];
            codes[4] = PieceCode::BlackKing;
            codes[rook] = PieceCode::BlackRook;
            codes[60] = PieceCode::WhiteKing;
            codes[56 + rook] = PieceCode::WhiteRook;
            osa.position = Some(codes);
            for (base, prefix) in [(56, "9. "), (0, "                       ")] {
                codes.swap(base + 4, base + king_dest);
                codes.swap(base + rook, base + rook_dest);
                let line = format!("{prefix}{castle}   00:07\r\n");
                assert_eq!(osa.receive(line.as_bytes(), now), [Reading::Pieces(codes)]);
                assert!(osa.receive(line.as_bytes(), now).is_empty());
                assert!(osa.outgoing(now).is_empty());
            }
        }
    }

    #[test]
    fn en_passant_and_promotion_change_all_affected_squares() {
        use PieceCode::*;
        for (line, from, pawn, victim, taken, to, result) in [
            ("4. e5xd6ep", 28, WhitePawn, 27, BlackPawn, 19, WhitePawn),
            ("d4xe3ep", 35, BlackPawn, 36, WhitePawn, 44, BlackPawn),
            ("8. e7-e8/Q++", 12, WhitePawn, 4, Empty, 4, WhiteQueen),
            ("b2xa1/N+", 49, BlackPawn, 56, WhiteRook, 56, BlackKnight),
        ] {
            let mut codes = [Empty; 64];
            codes[from] = pawn;
            codes[victim] = taken;
            let mut osa = idle_board();
            osa.position = Some(codes);
            codes[from] = Empty;
            codes[victim] = Empty;
            codes[to] = result;
            let now = Duration::ZERO;
            assert_eq!(
                osa.receive(format!("{line}\r").as_bytes(), now),
                [Reading::Pieces(codes)],
                "{line}"
            );
            assert!(osa.outgoing(now).is_empty());
        }
    }

    #[test]
    fn inconsistent_moves_request_the_full_position() {
        for line in [
            "O-O",
            "1. e5xd6ep",
            "1. e5xd6",
            "1. e5xf6",
            "1. e5-f6",
            "1. e5-e6/Q",
            "1. Qe5-e6",
            "1. a2-a4",
        ] {
            let mut osa = idle_board();
            let mut codes = [PieceCode::Empty; 64];
            codes[28] = PieceCode::WhitePawn; // e5
            codes[21] = PieceCode::WhiteKnight; // f6
            osa.position = Some(codes);
            let now = Duration::ZERO;
            assert!(osa.receive(format!("{line}\r").as_bytes(), now).is_empty());
            assert_eq!(osa.outgoing(now), [POSITION], "{line}");
        }
    }

    #[test]
    fn a_move_between_the_last_row_and_prompt_is_included_in_the_poll() {
        let mut osa = idle_board();
        let mut codes = [PieceCode::Empty; 64];
        codes[0] = PieceCode::BlackRook;
        osa.position = Some(codes);
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        let rows = diagram('r').replace(">\x17", "    Ra8-d8   00:20\r\n");
        assert!(osa.receive(rows.as_bytes(), IDLE_POLL).is_empty());
        codes.swap(0, 3);
        assert_eq!(osa.receive(b">\x17", IDLE_POLL), [Reading::Pieces(codes)]);
        assert!(osa.outgoing(IDLE_POLL).is_empty());
    }

    #[test]
    fn a_corrupted_position_is_retried_after_the_prompt_without_reconnecting() {
        let mut osa = idle_board();
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        osa.receive(b"\x87\r\n???\r\n", IDLE_POLL);
        assert!(osa.outgoing(IDLE_POLL).is_empty());
        osa.receive(b">\x17", IDLE_POLL);
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        assert!(osa.receive(diagram('-').as_bytes(), IDLE_POLL).is_empty());
        assert_eq!(osa.failure(IDLE_POLL + TIMEOUT), None);
    }

    #[test]
    fn a_draw_follows_a_player_move_but_does_not_survive_a_reset() {
        let now = Duration::ZERO;
        let mut osa = idle_board();
        let mut codes = [PieceCode::Empty; 64];
        codes[28] = PieceCode::BlackKing;
        osa.position = Some(codes);
        codes.swap(28, 29);
        assert_eq!(
            osa.receive(b"  Ke5-f5   00:10\r\n 1/2-1/2\r\n", now),
            [Reading::Pieces(codes), Reading::Draw]
        );
        let now = now + IDLE_POLL;
        assert_eq!(osa.outgoing(now), [POSITION]);
        assert!(osa.receive(b" .5-.5\r\nNew Game\r\n", now).is_empty());
        assert!(osa.receive(diagram('-').as_bytes(), now).is_empty());
        for command in ["BOARD ON\r", "ANALYSIS\r", "POSITION\r"] {
            assert_eq!(osa.outgoing(now), [command.as_bytes()]);
            if command != "POSITION\r" {
                assert!(osa.receive(b">\x17", now).is_empty());
            }
        }
        assert_eq!(
            osa.receive(diagram('-').as_bytes(), now),
            [Reading::Pieces([PieceCode::Empty; 64])]
        );
    }

    #[test]
    fn idle_poll_detects_a_disconnected_din_cable_without_repeating_snapshots() {
        let mut osa = idle_board();
        assert!(osa.outgoing(Duration::ZERO).is_empty());
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        assert!(osa.receive(diagram('-').as_bytes(), IDLE_POLL).is_empty());
        assert_eq!(osa.outgoing(IDLE_POLL * 2), [POSITION]);
        assert_eq!(
            osa.failure(IDLE_POLL * 2 + TIMEOUT),
            Some("OSA response timed out")
        );
    }

    #[test]
    fn a_changed_position_supersedes_a_reply_during_a_poll() {
        let mut osa = idle_board();
        let before = [PieceCode::Empty; 64];
        assert_eq!(osa.outgoing(IDLE_POLL), [POSITION]);
        osa.engine_move("e2e4", &before, false);
        let readings = osa.receive(diagram('r').as_bytes(), IDLE_POLL);
        assert!(matches!(readings.as_slice(),[Reading::Pieces(p)] if p[0]==PieceCode::BlackRook));
        assert!(osa.outgoing(IDLE_POLL).is_empty());
        osa.engine_move("e2e4", &before, false);
        assert!(osa.outgoing(IDLE_POLL).is_empty());
    }

    #[test]
    fn a_reset_during_board_off_restores_the_board_and_cancels_the_move() {
        let now = Duration::ZERO;
        let mut osa = idle_board();
        osa.engine_move("e2e4", &[PieceCode::Empty; 64], false);
        assert_eq!(osa.outgoing(now), [b"BOARD OFF\r"]);
        osa.receive(b"New Game\r\n>\x17", now);
        assert_eq!(osa.outgoing(now), [b"BOARD ON\r"]);
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [b"ANALYSIS\r"]);
        osa.receive(b">\x17", now);
        assert_eq!(osa.outgoing(now), [POSITION]);
    }
}
