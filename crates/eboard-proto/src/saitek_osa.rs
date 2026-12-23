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
    Move(String),
    BoardOn,
    New,
    Play,
    Analysis,
    Position,
}

impl Command {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Open => OPEN,
            Self::RetryOpen => RETRY_OPEN,
            Self::BoardOff => b"BOARD OFF\r",
            Self::Move(line) => line.as_bytes(),
            Self::BoardOn => b"BOARD ON\r",
            Self::New => b"NEW\r",
            Self::Play => b"PLAY\r",
            Self::Analysis => b"ANALYSIS\r",
            Self::Position => POSITION,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Greeting(String),
    Ready,
    Refused,
    NewGame,
    Takeback,
    /// Lowercase coordinate move including optional promotion, or O-O / O-O-O.
    Move(String),
    /// Includes position rows, clocks and game results.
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
                    _ if text.ends_with("???") => Some(Event::Refused),
                    _ if text.starts_with("- Saitek OSA (")
                        || text.starts_with("- Leonardo Chess System -") =>
                    {
                        Some(Event::Greeting(text.into()))
                    }
                    _ => Some(
                        parse_move(text).map_or_else(|| Event::Line(raw.into_owned()), Event::Move),
                    ),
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

fn parse_move(line: &str) -> Option<String> {
    let mut fields = line.split_ascii_whitespace();
    let first = fields.next()?;
    let token = if first
        .strip_suffix('.')
        .is_some_and(|s| s.parse::<u16>().is_ok())
    {
        fields.next()?
    } else {
        first
    };
    parse_token(token)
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

/// One command in flight. POSITION is authoritative even after a capture,
/// takeback or an echoed MOVE. Never retry a move after losing its prompt.
#[derive(Debug, Default)]
pub struct Osa {
    decoder: Decoder,
    identified: bool,
    queue: VecDeque<Command>,
    pending: Option<(Command, Duration)>,
    diagram: Vec<PieceCode>,
    position: Option<[PieceCode; Field::COUNT]>,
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
    fn synchronise(&mut self) {
        self.position = None;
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
        if cmd != Command::Position {
            return;
        }
        let Ok(codes) = std::mem::take(&mut self.diagram).try_into() else {
            self.fault = Some("OSA incomplete position");
            return;
        };
        self.poll_at = Some(now + IDLE_POLL);
        if self.position != Some(codes) {
            // A poll can already be in progress when the engine answers.
            // If the player changed the position, discard the stale reply.
            if matches!(self.queue.front(), Some(Command::BoardOff | Command::New)) {
                self.queue.clear();
            }
            self.position = Some(codes);
            out.push(Reading::Pieces(codes));
        }
    }

    /// The Saitek already accepted this player move. A full POSITION takes
    /// several seconds, even at 9600 baud. Only infer a simple move to an
    /// empty square between commands. The session still checks legality.
    fn quiet_move(&self, mv: &str) -> Option<[PieceCode; Field::COUNT]> {
        if self.pending.is_some() || !self.queue.is_empty() {
            return None;
        }
        let mut codes = self.position?;
        let [a, b, c, d] = *mv.as_bytes() else {
            return None; // Castling or promotion.
        };
        let from = Field::from_file_rank(a.checked_sub(b'a')?, b.checked_sub(b'1')?)?;
        let to = Field::from_file_rank(c.checked_sub(b'a')?, d.checked_sub(b'1')?)?;
        let piece = codes[from.index()];
        if piece.is_empty() || !codes[to.index()].is_empty() {
            return None;
        }
        match piece {
            PieceCode::WhitePawn | PieceCode::BlackPawn if a != c || matches!(d, b'1' | b'8') => {
                return None;
            }
            PieceCode::WhiteKing | PieceCode::BlackKing if a.abs_diff(c) > 1 => return None,
            _ => (),
        }
        codes.swap(from.index(), to.index());
        Some(codes)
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
    fn name(&self) -> &str {
        "Saitek OSA"
    }
    fn start(&mut self, _: Duration) {
        *self = Self::default();
        self.synchronise();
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
                Command::Move(line),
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
            let Some(event) = self.decoder.push(byte) else {
                continue;
            };
            match event {
                Event::Greeting(name) => {
                    self.identified = true;
                    out.push(Reading::Identified(name));
                }
                Event::Ready => self.ready(now, &mut out),
                Event::Line(line) if self.awaiting() == Some(&Command::Position) => self.row(&line),
                Event::Move(mv) => {
                    // During MOVE this is an echo. The queued POSITION will
                    // confirm the result. A move before MOVE supersedes it.
                    if self.queue.iter().any(|cmd| matches!(cmd, Command::Move(_))) {
                        self.synchronise();
                    } else if let Some(codes) = self.quiet_move(&mv) {
                        self.position = Some(codes);
                        self.poll_at = Some(now + IDLE_POLL);
                        out.push(Reading::Pieces(codes));
                    } else {
                        self.refresh();
                    }
                }
                Event::NewGame if self.awaiting() == Some(&Command::New) => (),
                Event::Takeback | Event::NewGame => self.synchronise(),
                Event::Refused => {
                    if self.awaiting() == Some(&Command::Open) {
                        if self.queue.front() != Some(&Command::RetryOpen) {
                            self.queue.push_front(Command::RetryOpen);
                        }
                    } else if let Some(Command::Move(line)) = self.awaiting() {
                        // Keep BOARD ON and the follow-up POSITION queued.
                        out.push(Reading::Note(format!("OSA refused {}", line.trim())));
                    } else {
                        self.fault = Some("OSA command refused");
                    }
                }
                Event::Overflow => self.fault = Some("OSA response too long"),
                Event::Line(_) => (),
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
            assert_eq!(parse_move(line).as_deref(), Some(uci));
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
        let incomplete = osa.receive(b"r n b q k b n r\r\n>\x17", now);
        assert!(incomplete.is_empty());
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

    #[test]
    fn a_black_opening_turns_the_sensors_once_and_waits_for_each_prompt() {
        let now = Duration::ZERO;
        let mut osa = idle_board();
        let mut start = [PieceCode::Empty; 64];
        for (square, c) in "rnbqkbnrpppppppp................................PPPPPPPPRNBQKBNR"
            .chars()
            .enumerate()
        {
            start[square] = PieceCode::from_fen_char(c).unwrap_or_default();
        }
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
    fn quiet_player_moves_are_immediate_and_engine_echoes_wait_for_a_diagram() {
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
    }

    #[test]
    fn ambiguous_moves_and_captures_request_the_full_position() {
        for line in ["O-O", "e5xd6ep", "e7-e8/Q", "e5xf6", "a2-a4"] {
            let mut osa = idle_board();
            let mut codes = [PieceCode::Empty; 64];
            codes[28] = PieceCode::WhitePawn; // e5
            codes[21] = PieceCode::BlackPawn; // f6
            codes[12] = PieceCode::WhitePawn; // e7
            osa.position = Some(codes);
            let now = Duration::ZERO;
            assert!(osa.receive(format!("{line}\r").as_bytes(), now).is_empty());
            assert_eq!(osa.outgoing(now), [POSITION], "{line}");
        }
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
