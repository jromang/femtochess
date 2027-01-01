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
// Physical resets and takebacks can repeat in bursts. The Renaissance
// silently drops commands until it has finished handling the buttons.
const BOARD_SETTLE: Duration = Duration::from_millis(1500);
// Analyst D can acknowledge an early minus key without displaying the
// move, including after BOARD ON with the sensors flipped at 4800 baud.
const SOURCE_LIGHT: Duration = Duration::from_millis(600);
// Timed from MOVE, without an intervening BOARD ON. At 600 ms the
// flipped Renaissance can still flash the rook at 2400 baud.
const CASTLE_SETTLE: Duration = Duration::from_millis(900);
// The Renaissance keeps flashing the last move even after it has been
// copied. Give it several cycles, then leave the last-move display.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Attempt {
    First,
    Retry,
}

#[derive(Debug, Default)]
enum MoveReply {
    #[default]
    None,
    Echo(ReportedMove),
    Refused {
        notation: String,
        attempt: Attempt,
    },
}

#[derive(Debug, PartialEq, Eq)]
enum Guidance {
    Show,
    Clear,
    RestoreSensors,
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Open,
    RetryOpen,
    BoardOff,
    Move {
        line: String,
        expected: String,
        attempt: Attempt,
    },
    Guide(Guidance),
    BoardOn,
    RetryBoardOn,
    New,
    Play,
    Analysis,
    Game {
        empty: bool,
    },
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
            Self::Guide(Guidance::Show) => b"-\r",
            // Plus leaves the last-move display without asking the board
            // to highlight a difference between the two positions.
            Self::Guide(Guidance::Clear) => b"+\r",
            Self::BoardOn | Self::RetryBoardOn => b"BOARD ON\r",
            Self::New => b"NEW\r",
            Self::Play => b"PLAY\r",
            Self::Analysis | Self::Guide(Guidance::RestoreSensors) => b"ANALYSIS\r",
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
                    // A burst can repeat the initial T, even across spaces.
                    _ if text
                        .strip_suffix("Takeback")
                        .is_some_and(|prefix| prefix.bytes().all(|b| matches!(b, b'T' | b' '))) =>
                    {
                        Some(Event::Takeback)
                    }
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
    fn is_castle(&self) -> bool {
        matches!(self.notation.as_str(), "O-O" | "O-O-O")
    }

    // ANALYSIS can point at the rook or the captured pawn while the
    // player is still looking for the piece to move.
    fn needs_direct_guidance(&self) -> bool {
        self.is_castle() || self.en_passant
    }

    /// The Saitek already accepted this move. Update its logical diagram
    /// only when the pieces agree. The session still checks legality.
    fn apply(&self, mut codes: Pieces) -> Option<Pieces> {
        let white = self.piece.is_ascii_uppercase();
        if self.is_castle() {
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

enum Recovery {
    EnableSensors,
    ReadPosition,
    CheckGuidance,
    ResumeQueue,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Firmware {
    #[default]
    Unknown,
    Renaissance,
    Other,
}

/// One command in flight. A diagram is authoritative on connection, on
/// takeback and when a move is uncertain. Only an explicit refusal and
/// an unchanged diagram can justify a second MOVE.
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
    reply: MoveReply,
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
        self.reply = MoveReply::None;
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

    fn settle(&mut self, now: Duration) {
        // A button press can interrupt a command without returning its prompt.
        self.transfer = Transfer::Resetting {
            until: now + BOARD_SETTLE,
        };
        self.diagram.clear();
        self.retrying_position = false;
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
        if cmd == Command::Guide(Guidance::Show) && self.queue.is_empty() && !self.draw_pending {
            self.transfer = Transfer::ShowingMove {
                until: now + SHOW_MOVE,
            };
        }
        self.confirm_move(&cmd, now, out);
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

    // If the echo is absent or inconsistent the last move may still be
    // the player's. Leave the diagram check queued in that case.
    fn confirm_move(&mut self, cmd: &Command, now: Duration, out: &mut Vec<Reading>) {
        let MoveReply::Echo(mv) = &self.reply else {
            return;
        };
        let guide = self.firmware == Firmware::Renaissance && !self.draw_pending;
        // On a castle the first sensor change can light the rook before
        // either king square. Start the display with the sensors off.
        // Keep BOARD ON queued so even an interrupted display restores them.
        let castle = mv.is_castle();
        if guide
            && castle
            && matches!(cmd, Command::Move { .. })
            && self.queue.front() == Some(&Command::BoardOn)
            && self.position.and_then(|before| mv.apply(before)).is_some()
        {
            self.transfer = Transfer::ShowingSource {
                until: now + CASTLE_SETTLE,
            };
            return;
        }
        let direct = guide
            && mv.needs_direct_guidance()
            && matches!(cmd, Command::BoardOn | Command::RetryBoardOn)
            && self.queue.front() == Some(&Command::Analysis);
        let analysed = *cmd == Command::Analysis && self.queue.front() == Some(&Command::Position);
        if (direct || analysed)
            && let MoveReply::Echo(mv) = std::mem::take(&mut self.reply)
            && self.apply_move(mv, now, out)
        {
            if direct {
                self.queue.pop_front();
            }
            self.queue.pop_front();
            if direct && castle {
                self.transfer = Transfer::ShowingMove {
                    until: now + SHOW_MOVE,
                };
            } else if guide {
                self.transfer = Transfer::ShowingSource {
                    until: now + SOURCE_LIGHT,
                };
            }
        }
    }

    fn finish_position(&mut self, now: Duration, out: &mut Vec<Reading>) {
        let Ok(codes) = std::mem::take(&mut self.diagram).try_into() else {
            self.retry_position();
            return;
        };
        self.retrying_position = false;
        // A resynchronisation can supersede an outstanding poll.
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
        let moves = std::mem::take(&mut self.poll_moves);
        if let MoveReply::Refused { notation, attempt } = std::mem::take(&mut self.reply)
            && self.position == Some(codes)
            && moves.is_empty()
            && self.queue.is_empty()
            && !self.draw_pending
        {
            match attempt {
                // PLAY already set the orientation on the first attempt.
                Attempt::First => self.queue_move(&notation, false, Attempt::Retry),
                Attempt::Retry => out.push(Reading::Note(format!(
                    "OSA refused {notation} twice, waiting for manual play"
                ))),
            }
            return;
        }
        // Two moves can both precede the prompt. The diagram may already
        // include either ply. Deliver both only if the sequence agrees.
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
        if self.last_move.as_ref() == Some(&mv)
            || matches!(&self.reply, MoveReply::Echo(echo) if echo == &mv)
        {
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
            // A late echo cannot confirm a refused command.
            if !matches!(self.reply, MoveReply::Refused { .. }) {
                self.reply = if *expected == mv.notation {
                    MoveReply::Echo(mv)
                } else {
                    MoveReply::None
                };
            }
        } else if self.awaiting() == Some(&Command::Position) && self.queue.is_empty() {
            self.reply = MoveReply::None;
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
            self.reply = MoveReply::None;
            self.refresh();
        }
    }

    // The reader checks failure before calling outgoing. Only waive a
    // timeout when a specific recovery can actually run on this tick.
    fn recovery(&self, now: Duration, sent: Duration) -> Option<Recovery> {
        let elapsed = now.saturating_sub(sent);
        let settled = elapsed >= BOARD_SETTLE && !self.wait_for_line(now, sent);
        match self.awaiting()? {
            // An isolated non-ASCII byte can replace the whole BOARD ON
            // reply on FTDI. Enabling sensors is idempotent.
            Command::BoardOn
                if elapsed >= BOARD_ON_GRACE
                    && matches!(self.decoder.line.as_slice(), [0x80..=0xff]) =>
            {
                Some(Recovery::EnableSensors)
            }
            // The first bytes of a move can reach USB just after POSITION.
            // The board may then finish the move without replying at all.
            Command::Position
                if elapsed >= TIMEOUT
                    && !self.poll_moves.is_empty()
                    && self.diagram.is_empty()
                    && !self.retrying_position =>
            {
                Some(Recovery::ReadPosition)
            }
            // A move report can replace the display prompt. On a castle
            // the sensors must come back on before checking the diagram.
            Command::Guide(_)
                if settled
                    && matches!(
                        self.queue.front(),
                        Some(Command::Position | Command::BoardOn)
                    ) =>
            {
                Some(Recovery::CheckGuidance)
            }
            // Restore the sensors before verifying a refusal.
            Command::Move { .. } if settled && matches!(self.reply, MoveReply::Refused { .. }) => {
                Some(Recovery::ResumeQueue)
            }
            _ => None,
        }
    }

    // A partial line can be the blank White column preceding Black's move.
    // Bound the wait in case the DIN cable was unplugged mid-line.
    fn wait_for_line(&self, now: Duration, deadline: Duration) -> bool {
        !self.decoder.line.is_empty() && now.saturating_sub(deadline) < TIMEOUT
    }

    fn retry_position(&mut self) {
        if self.retrying_position {
            self.fault = Some("OSA incomplete position");
        } else {
            self.retrying_position = true;
            self.queue.push_front(Command::Position);
        }
    }

    fn check_guidance(&mut self) {
        self.reply = MoveReply::None;
        self.refresh();
    }

    fn refused(&mut self, out: &mut Vec<Reading>) {
        match self.awaiting() {
            Some(Command::Open) => {
                if self.queue.front() != Some(&Command::RetryOpen) {
                    self.queue.push_front(Command::RetryOpen);
                }
            }
            Some(Command::Position) => self.diagram.clear(),
            Some(Command::Guide(_)) => {
                self.check_guidance();
                out.push(Reading::Note("OSA refused move guidance".into()));
            }
            Some(Command::Move {
                line,
                expected,
                attempt,
            }) => {
                out.push(Reading::Note(format!("OSA refused {}", line.trim())));
                self.reply = MoveReply::Refused {
                    notation: expected.clone(),
                    attempt: *attempt,
                };
            }
            _ => self.fault = Some("OSA command refused"),
        }
    }

    fn queue_move(&mut self, mv: &str, flip: bool, attempt: Attempt) {
        let Some(line) = move_command(mv) else {
            return;
        };
        self.cancel_guidance();
        // PLAY flips the sensors only after NEW. Analyst D needs ANALYSIS
        // before MOVE to stop its own engine. NORMAL would undo the flip.
        if flip {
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
                attempt,
            },
            Command::BoardOn,
            Command::Analysis,
            Command::Position,
        ]);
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
        self.queue_move(
            mv,
            flip_opening && crate::certabo::is_start(before),
            Attempt::First,
        );
    }

    fn failure(&self, now: Duration) -> Option<&'static str> {
        if self.paused_until.is_some_and(|deadline| now >= deadline)
            || matches!(self.transfer, Transfer::Awaiting { sent, .. }
                if now.saturating_sub(sent) >= TIMEOUT && self.recovery(now, sent).is_none())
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
            Transfer::Awaiting { sent, .. } => match self.recovery(now, sent) {
                Some(Recovery::EnableSensors) => {
                    self.decoder.line.clear();
                    self.queue.push_front(Command::RetryBoardOn);
                }
                Some(Recovery::ReadPosition) => self.retry_position(),
                Some(Recovery::CheckGuidance) => self.check_guidance(),
                Some(Recovery::ResumeQueue) => (),
                None => return vec![],
            },
            Transfer::Resetting { until }
            | Transfer::ShowingSource { until }
            | Transfer::ShowingMove { until }
                if now < until || self.wait_for_line(now, until) =>
            {
                return vec![];
            }
            Transfer::ShowingSource { .. } => self.queue.push_front(Command::Guide(Guidance::Show)),
            Transfer::ShowingMove { .. } => {
                let end = if self
                    .last_move
                    .as_ref()
                    .is_some_and(ReportedMove::needs_direct_guidance)
                {
                    Guidance::Clear
                } else {
                    Guidance::RestoreSensors
                };
                self.queue.push_front(Command::Guide(end));
            }
            Transfer::Resetting { .. } | Transfer::Idle => (),
        }
        // Unplugging the DIN cable leaves the FTDI USB device connected.
        if self.queue.is_empty()
            && let Some(deadline) = self.poll_at
            && now >= deadline
        {
            if self.wait_for_line(now, deadline) {
                return vec![];
            }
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
                Event::Line(_) if matches!(self.awaiting(), Some(Command::Guide(_))) => {
                    self.check_guidance();
                }
                Event::Move(mv) => self.reported_move(mv, now, &mut out),
                Event::Draw => {
                    // The result can follow the prompt in the same read.
                    self.cancel_guidance();
                    self.draw_pending = self.position.is_some();
                }
                // Buffered notifications must not displace a queued OPEN.
                Event::Takeback | Event::NewGame if !self.recognised() => (),
                Event::NewGame if self.awaiting() == Some(&Command::New) => (),
                Event::NewGame => {
                    self.settle(now);
                    self.clear_position(false);
                    self.queue
                        .extend([Command::Analysis, Command::BoardOn, Command::Position]);
                }
                Event::Takeback => {
                    self.settle(now);
                    self.synchronise(true);
                }
                Event::Refused => self.refused(&mut out),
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
