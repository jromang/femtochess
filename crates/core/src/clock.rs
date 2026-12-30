//! A chess clock driven by explicit timestamps (`now` is the time since an arbitrary start), so
//! that it can be tested without waiting.

use std::fmt::Write as _;
use std::time::Duration;

use shakmaty::{ByColor, Color};

/// Base time and increment per move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeControl {
    pub base: Duration,
    pub increment: Duration,
}

/// The longest time read, a week: clocks add times up.
const LONGEST: Duration = Duration::from_hours(7 * 24);

/// Reads a number of units of `seconds` each.
fn read_time(text: &str, seconds: u64) -> Option<Duration> {
    let time = text.trim().parse::<u64>().ok()?.checked_mul(seconds)?;
    Some(Duration::from_secs(time)).filter(|&time| time <= LONGEST)
}

impl TimeControl {
    /// Reads "15+10" (minutes + increment in seconds).
    pub fn parse(text: &str) -> Option<TimeControl> {
        let (minutes, increment) = text.trim().split_once('+')?;
        Some(TimeControl {
            base: read_time(minutes, 60)?,
            increment: read_time(increment, 1)?,
        })
    }

    /// "15+10".
    pub fn label(&self) -> String {
        format!("{}+{}", self.base.as_secs() / 60, self.increment.as_secs())
    }

    /// `minutes` + `increment_seconds`, as written on a time control ("15+10").
    pub const fn fischer(minutes: u64, increment_seconds: u64) -> TimeControl {
        TimeControl {
            base: Duration::from_secs(minutes * 60),
            increment: Duration::from_secs(increment_seconds),
        }
    }
}

/// A common second period, awarded independently when each colour reaches the move count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondPeriod {
    pub moves: u32,
    pub then: Duration,
}

/// Starting minutes belong to colours even when the players exchange sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeOdds {
    pub white_minutes: u64,
    pub black_minutes: u64,
    pub increment_seconds: u64,
    pub period: Option<SecondPeriod>,
}

impl TimeOdds {
    pub fn for_side(self, color: Color) -> Cadence {
        let base = minutes(match color {
            Color::White => self.white_minutes,
            Color::Black => self.black_minutes,
        });
        let increment = Duration::from_secs(self.increment_seconds);
        match self.period {
            Some(SecondPeriod { moves, then }) => Cadence::Tournament {
                moves,
                base,
                then,
                increment,
            },
            None => Cadence::Game(TimeControl { base, increment }),
        }
    }
}

/// A game's time control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cadence {
    /// A base time and an increment per move (none: sudden death).
    Game(TimeControl),
    Odds(TimeOdds),
    /// `moves` moves in `base`, then `then` more for the rest of the game; an increment per
    /// move.
    Tournament {
        moves: u32,
        base: Duration,
        then: Duration,
        increment: Duration,
    },
    /// The engine has this long for each move; both clocks start each move from it, and never
    /// flag.
    MoveTime(Duration),
    /// The same on average: the engine may take longer over a hard move, and gives the time
    /// back over the next ones.
    MoveAverage(Duration),
    /// The engine searches to this depth; no clocks.
    Depth(u32),
    /// The engine searches this many nodes; no clocks.
    Nodes(u32),
}

const fn minutes(m: u64) -> Duration {
    Duration::from_secs(m * 60)
}

impl Cadence {
    /// Equal allocations retain the original game and tournament representations.
    #[must_use]
    pub fn with_black_minutes(self, black_minutes: u64) -> Self {
        let (base, increment, period) = match self {
            Self::Game(tc) => (tc.base, tc.increment, None),
            Self::Tournament {
                moves,
                base,
                then,
                increment,
            } => (base, increment, Some(SecondPeriod { moves, then })),
            Self::Odds(odds) => {
                return odds
                    .for_side(Color::White)
                    .with_black_minutes(black_minutes);
            }
            Self::Depth(_) | Self::Nodes(_) | Self::MoveTime(_) | Self::MoveAverage(_) => {
                return self;
            }
        };
        let white_minutes = base.as_secs() / 60;
        if black_minutes == white_minutes {
            self
        } else {
            Self::Odds(TimeOdds {
                white_minutes,
                black_minutes,
                increment_seconds: increment.as_secs(),
                period,
            })
        }
    }

    /// `moves` moves in `base` minutes, then `then` minutes, `increment` seconds a move.
    pub const fn tournament(moves: u32, base: u64, then: u64, increment: u64) -> Cadence {
        Cadence::Tournament {
            moves,
            base: minutes(base),
            then: minutes(then),
            increment: Duration::from_secs(increment),
        }
    }

    /// The mode, as the clock screen numbers them: game, tournament, per move, depth, nodes.
    pub fn mode(&self) -> usize {
        match self {
            Cadence::Game(_) => 0,
            Cadence::Odds(odds) => usize::from(odds.period.is_some()),
            Cadence::Tournament { .. } => 1,
            Cadence::MoveTime(_) | Cadence::MoveAverage(_) => 2,
            Cadence::Depth(_) => 3,
            Cadence::Nodes(_) => 4,
        }
    }

    /// Whether the players have clocks.
    pub fn timed(&self) -> bool {
        !matches!(self, Cadence::Depth(_) | Cadence::Nodes(_))
    }

    /// As written in the settings: "15+10", "40/90/30+30", "10s" (on average: "~10s"), "depth 10", "nodes 500".
    pub fn text(&self) -> String {
        match *self {
            Cadence::Game(tc) => tc.label(),
            Cadence::Odds(odds) => {
                let base = format!("{}:{}", odds.white_minutes, odds.black_minutes);
                let increment = odds.increment_seconds;
                match odds.period {
                    None => format!("{base}+{increment}"),
                    Some(SecondPeriod { moves, then }) => {
                        format!("{moves}/{base}/{}+{increment}", then.as_secs() / 60)
                    }
                }
            }
            Cadence::Tournament {
                moves,
                base,
                then,
                increment,
            } => {
                let mut text = format!("{moves}/{}/{}", base.as_secs() / 60, then.as_secs() / 60);
                if !increment.is_zero() {
                    let _ = write!(text, "+{}", increment.as_secs());
                }
                text
            }
            Cadence::MoveTime(time) => format!("{}s", time.as_secs()),
            Cadence::MoveAverage(time) => format!("~{}s", time.as_secs()),
            Cadence::Depth(depth) => format!("depth {depth}"),
            Cadence::Nodes(nodes) => format!("nodes {nodes}"),
        }
    }

    /// Reads [`Cadence::text`]'s forms.
    pub fn parse(text: &str) -> Option<Cadence> {
        let text = text.trim();
        if let Some(depth) = text.strip_prefix("depth") {
            return depth
                .trim()
                .parse()
                .ok()
                .filter(|&d| d > 0)
                .map(Cadence::Depth);
        }
        if let Some(nodes) = text.strip_prefix("nodes") {
            return nodes
                .trim()
                .parse()
                .ok()
                .filter(|&n| n > 0)
                .map(Cadence::Nodes);
        }
        if let Some(seconds) = text.strip_suffix('s') {
            let (average, seconds) = match seconds.strip_prefix('~') {
                Some(seconds) => (true, seconds),
                None => (false, seconds),
            };
            let time = read_time(seconds, 1).filter(|time| !time.is_zero())?;
            return Some(if average {
                Cadence::MoveAverage(time)
            } else {
                Cadence::MoveTime(time)
            });
        }
        Self::parse_clock(text)
    }

    fn parse_clock(text: &str) -> Option<Cadence> {
        let (periods, increment) = text.split_once('+').unwrap_or((text, "0"));
        let increment = read_time(increment, 1)?;
        let (base, stage) = if periods.contains('/') {
            let mut parts = periods.split('/');
            let (Some(moves), Some(base), Some(then), None) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                return None;
            };
            let Ok(moves @ 1..) = moves.trim().parse::<u32>() else {
                return None;
            };
            (
                base,
                Some(SecondPeriod {
                    moves,
                    then: read_time(then, 60)?,
                }),
            )
        } else if text.contains('+') {
            (periods, None)
        } else {
            return None;
        };
        let (white, black) = match base.split_once(':') {
            Some((white, black)) => (white, Some(read_time(black, 60).filter(|t| !t.is_zero())?)),
            None => (base, None),
        };
        let base = read_time(white, 60).filter(|t| !t.is_zero())?;
        let cadence = match stage {
            None => Self::Game(TimeControl { base, increment }),
            Some(SecondPeriod { moves, then }) => Self::Tournament {
                moves,
                base,
                then,
                increment,
            },
        };
        Some(black.map_or(cadence, |time| {
            cadence.with_black_minutes(time.as_secs() / 60)
        }))
    }

    /// The PGN's TimeControl tag: "900+10", "40/5400+30:1800+30"; `None` without a clock.
    pub fn pgn(&self) -> Option<String> {
        let period = |time: Duration, increment: Duration| {
            if increment.is_zero() {
                time.as_secs().to_string()
            } else {
                format!("{}+{}", time.as_secs(), increment.as_secs())
            }
        };
        match *self {
            Cadence::Game(tc) => Some(format!("{}+{}", tc.base.as_secs(), tc.increment.as_secs())),
            Cadence::Tournament {
                moves,
                base,
                then,
                increment,
            } => Some(format!(
                "{moves}/{}:{}",
                period(base, increment),
                period(then, increment)
            )),
            Cadence::Odds(_)
            | Cadence::MoveTime(_)
            | Cadence::MoveAverage(_)
            | Cadence::Depth(_)
            | Cadence::Nodes(_) => None,
        }
    }
}

/// The moves over which a time a move is an average: what the engine saved or overdrew is spread
/// over as many.
const SPREAD: u32 = 10;

/// Before the increment, any second period or the reset of a per-move clock.
#[derive(Clone, Debug)]
pub(crate) struct MoveCredit {
    color: Color,
    remaining: Duration,
    made: u32,
}

/// Two clocks, at most one running.
#[derive(Clone, Debug)]
pub struct ChessClock {
    remaining: ByColor<Duration>,
    increment: Duration,
    running: Option<(Color, Duration)>,
    /// A tournament: the moves of the first period, and the time added after them.
    period: Option<(u32, Duration)>,
    moves: ByColor<u32>,
    /// Each move starts from this time, and the clock never flags.
    per_move: Option<Duration>,
    /// The time each side has spent on its moves.
    spent: ByColor<Duration>,
    timed: bool,
}

impl ChessClock {
    pub fn new(control: TimeControl) -> ChessClock {
        ChessClock::for_cadence(Cadence::Game(control))
    }

    pub fn for_cadence(cadence: Cadence) -> ChessClock {
        let (base, increment, period, per_move) = match cadence {
            Cadence::Game(tc) => (tc.base, tc.increment, None, None),
            Cadence::Odds(odds) => (
                minutes(odds.white_minutes),
                Duration::from_secs(odds.increment_seconds),
                odds.period.map(|p| (p.moves, p.then)),
                None,
            ),
            Cadence::Tournament {
                moves,
                base,
                then,
                increment,
            } => (base, increment, Some((moves, then)), None),
            Cadence::MoveTime(time) | Cadence::MoveAverage(time) => {
                (time, Duration::ZERO, None, Some(time))
            }
            Cadence::Depth(_) | Cadence::Nodes(_) => (Duration::ZERO, Duration::ZERO, None, None),
        };
        ChessClock {
            remaining: ByColor {
                white: base,
                black: match cadence {
                    Cadence::Odds(odds) => minutes(odds.black_minutes),
                    _ => base,
                },
            },
            increment,
            running: None,
            period,
            moves: ByColor { white: 0, black: 0 },
            per_move,
            spent: ByColor::default(),
            timed: cadence.timed(),
        }
    }

    /// Whether there are clocks at all (not with depth or nodes).
    pub fn timed(&self) -> bool {
        self.timed
    }

    /// The increment per move.
    pub fn increment(&self) -> Duration {
        self.increment
    }

    /// A tournament: the moves `color` has left before the second period.
    pub fn moves_to_go(&self, color: Color) -> Option<u32> {
        let (moves, _) = self.period?;
        let made = *self.moves.get(color);
        (made < moves).then(|| moves - made)
    }

    /// Time left for `color` at `now`.
    pub fn remaining(&self, color: Color, now: Duration) -> Duration {
        let left = *self.remaining.get(color);
        match self.running {
            Some((running, since)) if running == color => {
                left.saturating_sub(now.saturating_sub(since))
            }
            _ => left,
        }
    }

    /// `color`'s time without the turn in progress: all of it while its clock is stopped.
    pub fn banked(&self, color: Color) -> Duration {
        *self.remaining.get(color)
    }

    /// The moves `color` has completed on this clock (a tournament's periods count them).
    pub fn moves_made(&self, color: Color) -> u32 {
        *self.moves.get(color)
    }

    /// Sets both sides' time and completed moves, the clocks stopped: a game taken up again.
    pub fn restore(&mut self, time: ByColor<Duration>, moves: ByColor<u32>) {
        self.running = None;
        self.remaining = time;
        self.moves = moves;
        // What was saved or overdrawn is forgotten.
        if let Some(time) = self.per_move {
            self.spent = moves.map(|made| time * made);
        }
    }

    /// With a time a move on average: what `color` may count on for its next moves, and how many
    /// these are. The time a move, for each, and what it saved until now or overdrew; never less
    /// than one move's, nor more than twice them all.
    pub fn on_average(&self, color: Color) -> Option<(Duration, u32)> {
        let time = self.per_move?;
        let due = time * (*self.moves.get(color) + SPREAD);
        let left = due.saturating_sub(*self.spent.get(color));
        Some((left.clamp(time, time * SPREAD * 2), SPREAD))
    }

    /// The side whose clock runs.
    pub fn running(&self) -> Option<Color> {
        self.running.map(|(color, _)| color)
    }

    /// Starts `color`'s clock, stopping the other one without increment.
    pub fn start(&mut self, color: Color, now: Duration) {
        self.stop(now);
        self.running = Some((color, now));
    }

    /// Stops the running clock without increment.
    pub fn stop(&mut self, now: Duration) {
        if let Some((color, since)) = self.running {
            *self.spent.get_mut(color) += now.saturating_sub(since);
            *self.remaining.get_mut(color) = self.remaining(color, now);
            self.running = None;
        }
    }

    pub(crate) fn before_credit(&self, now: Duration) -> Option<MoveCredit> {
        let color = self.running()?;
        Some(MoveCredit {
            color,
            remaining: self.remaining(color, now),
            made: self.moves_made(color),
        })
    }

    /// Withdrawing a proposed move leaves both players' elapsed time untouched.
    pub(crate) fn withdraw_credit(&mut self, credit: MoveCredit) {
        *self.remaining.get_mut(credit.color) = credit.remaining;
        *self.moves.get_mut(credit.color) = credit.made;
    }

    /// The running side has moved: its clock stops and gains the increment, and the second
    /// period's time after its last move of the first; per move, both clocks start again.
    pub fn complete_move(&mut self, now: Duration) {
        if let Some((color, _)) = self.running {
            self.stop(now);
            *self.remaining.get_mut(color) += self.increment;
            let made = self.moves.get_mut(color);
            *made += 1;
            if let Some((moves, then)) = self.period
                && *made == moves
            {
                *self.remaining.get_mut(color) += then;
            }
            if let Some(time) = self.per_move {
                self.remaining = ByColor {
                    white: time,
                    black: time,
                };
            }
        }
    }

    /// Sets both clocks (an online game: the server's times); a running clock goes on from
    /// `now`.
    pub fn set(&mut self, white: Duration, black: Duration, now: Duration) {
        self.remaining = ByColor { white, black };
        if let Some((color, _)) = self.running {
            self.running = Some((color, now));
        }
    }

    /// The side whose time ran out, if any; never per move or without clocks.
    pub fn flagged(&self, now: Duration) -> Option<Color> {
        if !self.timed || self.per_move.is_some() {
            return None;
        }
        self.running()
            .filter(|&color| self.remaining(color, now).is_zero())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn runs_one_side_with_increment() {
        let mut clock = ChessClock::new(TimeControl::fischer(1, 2));
        clock.start(Color::White, S(10));
        assert_eq!(clock.remaining(Color::White, S(25)), S(45));
        clock.complete_move(S(25));
        assert_eq!(clock.remaining(Color::White, S(100)), S(47));
        clock.start(Color::Black, S(25));
        clock.stop(S(30));
        assert_eq!(clock.remaining(Color::Black, S(100)), S(55));
        assert_eq!(clock.running(), None);
    }

    #[test]
    fn flags_at_zero() {
        let mut clock = ChessClock::new(TimeControl::fischer(1, 0));
        clock.start(Color::Black, S(0));
        assert_eq!(clock.flagged(S(59)), None);
        assert_eq!(clock.flagged(S(61)), Some(Color::Black));
        assert_eq!(clock.remaining(Color::Black, S(61)), Duration::ZERO);
    }

    #[test]
    fn plays_a_tournament_period() {
        let mut clock = ChessClock::for_cadence(Cadence::tournament(2, 10, 5, 3));
        assert_eq!(clock.moves_to_go(Color::White), Some(2));
        for t in [0, 10] {
            clock.start(Color::White, S(t));
            clock.complete_move(S(t + 10));
        }
        // Two moves of 10 s, 3 s each back, and five minutes for the rest.
        assert_eq!(clock.remaining(Color::White, S(100)), S(600 - 20 + 6 + 300));
        assert_eq!(clock.moves_to_go(Color::White), None);
        assert_eq!(clock.moves_to_go(Color::Black), Some(2));
    }

    #[test]
    fn per_move_starts_each_move_again_and_never_flags() {
        let mut clock = ChessClock::for_cadence(Cadence::MoveTime(S(10)));
        clock.start(Color::White, S(0));
        assert_eq!(clock.remaining(Color::White, S(4)), S(6));
        assert_eq!(clock.flagged(S(30)), None);
        clock.complete_move(S(30));
        assert_eq!(clock.remaining(Color::White, S(30)), S(10));
        let untimed = ChessClock::for_cadence(Cadence::Depth(10));
        assert!(!untimed.timed());
    }

    #[test]
    fn writes_and_reads_cadences() {
        for (text, pgn) in [
            ("15+10", Some("900+10")),
            ("5+0", Some("300+0")),
            ("40/120/90", Some("40/7200:5400")),
            ("40/90/30+30", Some("40/5400+30:1800+30")),
            ("10s", None),
            ("depth 10", None),
            ("nodes 500", None),
        ] {
            let cadence = Cadence::parse(text).expect(text);
            assert_eq!(cadence.text(), text);
            assert_eq!(cadence.pgn().as_deref(), pgn, "{text}");
        }
        for wrong in ["", "fast", "0+5", "0s", "depth 0", "40/90", "40/0/30"] {
            assert_eq!(Cadence::parse(wrong), None, "{wrong}");
        }
        // Times that clocks could not add up, or whose seconds are beyond 64 bits.
        let most = u64::MAX;
        for wrong in [
            format!("{most}+0"),
            format!("5+{most}"),
            format!("40/{most}/30"),
            format!("40/90/{}", most / 60),
            format!("40/90/30+{most}"),
            format!("{most}s"),
            "10081+0".into(),
        ] {
            assert_eq!(Cadence::parse(&wrong), None, "{wrong}");
        }
        assert!(Cadence::parse("10080+0").is_some(), "a week");
    }

    /// On average: ten moves' time to begin with; what a long move took is missing for the next
    /// ones, what quick ones saved is there; within limits, and forgotten over a power cut.
    #[test]
    fn a_time_a_move_on_average() {
        let cadence = Cadence::parse("~20s").expect("a time control");
        assert_eq!(cadence, Cadence::MoveAverage(S(20)));
        assert_eq!((cadence.text().as_str(), cadence.mode()), ("~20s", 2));
        assert_eq!(cadence.pgn(), None);
        assert!(Cadence::parse("~0s").is_none() && Cadence::parse("~s").is_none());
        let mut clock = ChessClock::for_cadence(cadence);
        let white = |clock: &ChessClock| clock.on_average(Color::White);
        assert_eq!(white(&clock), Some((S(200), 10)));
        let mut now = 0;
        let mut play = |clock: &mut ChessClock, seconds: u64| {
            clock.start(Color::White, S(now));
            now += seconds;
            assert_eq!(clock.flagged(S(now)), None);
            clock.complete_move(S(now));
        };
        play(&mut clock, 50);
        assert_eq!(white(&clock), Some((S(170), 10)));
        assert_eq!(clock.on_average(Color::Black), Some((S(200), 10)));
        assert_eq!(
            clock.remaining(Color::White, S(50)),
            S(20),
            "each move from it"
        );
        play(&mut clock, 2);
        assert_eq!(white(&clock), Some((S(188), 10)));
        play(&mut clock, 1000);
        assert_eq!(white(&clock), Some((S(20), 10)), "never nothing");
        let made = ByColor {
            white: 30,
            black: 30,
        };
        clock.restore(
            ByColor {
                white: S(20),
                black: S(20),
            },
            made,
        );
        assert_eq!(white(&clock), Some((S(200), 10)));
        for _ in 0..40 {
            play(&mut clock, 0);
        }
        assert_eq!(white(&clock), Some((S(400), 10)), "nor without end");
    }
}
