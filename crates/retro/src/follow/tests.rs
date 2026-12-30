use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use femtochess_engines::Clock;
use shakmaty::{Bitboard, Square};

use super::*;
use crate::player::keypad::{self, Keypad};
use crate::player::pressure::{self, PressureBoard};
use crate::player::sensors::{self, SensorBoard};
use crate::player::sensory::{self, Sensory};

const NEVER: fn() -> bool = || false;

/// A machine that thinks for ever: its display and its LEDs stay dark. Its copies (the
/// follower keeps some) share its clock.
#[derive(Clone, Debug, Default)]
struct Dark {
    seconds: Rc<Cell<f64>>,
    retry: Option<Retry>,
}

impl Dark {
    #[expect(clippy::unnecessary_wraps, reason = "what every `run` below ends with")]
    fn wait(&self, seconds: f64) -> Result<(), Halt> {
        self.seconds.set(self.seconds.get() + seconds);
        Ok(())
    }

    fn now(&self) -> f64 {
        self.seconds.get()
    }
}

impl Keypad for Dark {
    fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
        None
    }
}

impl SensorBoard for Dark {
    fn set_square(
        &mut self,
        _square: Square,
        _occupied: bool,
        seconds: f64,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.wait(seconds)
    }

    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn shown_move(&mut self, _position: &Chess) -> Option<Move> {
        None
    }
}

impl PressureBoard for Dark {
    fn press_square(
        &mut self,
        _square: Square,
        seconds: f64,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.wait(seconds)
    }

    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (None, None)
    }
}

impl Sensory for Dark {
    fn magnets(&self) -> bool {
        false
    }

    fn press_square(
        &mut self,
        _square: Square,
        seconds: f64,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.wait(seconds)
    }

    fn set_square(
        &mut self,
        _square: Square,
        _occupied: bool,
        seconds: f64,
        _stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.wait(seconds)
    }

    fn press_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn look(&mut self) -> Bitboard {
        Bitboard::EMPTY
    }

    fn promotion(&mut self, _to: Square) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
}

impl Clocked for Dark {
    fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.wait(seconds)
    }

    fn seconds(&self) -> f64 {
        self.now()
    }
}

/// Played by its keys.
impl Hands for Dark {
    fn retry_after_silence(&self) -> Option<Retry> {
        self.retry
    }

    fn play(&mut self, _position: &Chess, _m: Move, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn go(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The position after 1. e4, and the game to it.
fn after_e4() -> (Chess, Vec<Chess>) {
    let start = Chess::default();
    let e4 = start
        .legal_moves()
        .into_iter()
        .find(|m| m.to() == Square::E4)
        .expect("e2e4");
    let mut position = start.clone();
    position.play_unchecked(e4);
    (position.clone(), vec![start, position])
}

fn movetime(seconds: u64) -> Limits {
    Limits {
        movetime: Some(Duration::from_secs(seconds)),
        ..Limits::default()
    }
}

/// The machine thought until `longest`, give or take a look.
fn gave_up_at(thought: f64, longest: f64) {
    assert!(
        (longest..=longest + 1.0).contains(&thought),
        "thought {thought} s for {longest} s"
    );
}

#[test]
fn the_machines_think_as_long_as_the_clocks_allow() {
    let (black, _) = after_e4();
    let white = Chess::default();
    // No clocks: the 4 hours.
    assert_eq!(longest(&Limits::default(), &white), LONGEST);
    // A time a move: ten times it and two minutes.
    assert_eq!(longest(&movetime(5), &white), 170.0);
    assert_eq!(longest(&movetime(150), &black), 1620.0);
    // CompuChess's 2 hours a move: the 4 hours, no more.
    assert_eq!(longest(&movetime(7200), &white), LONGEST);
    // Clocks: the side to move's time left, its increment and two minutes.
    let clocks = Limits {
        clock: Some(Clock {
            white: Duration::from_secs(600),
            black: Duration::from_secs(300),
            increment: Duration::from_secs(2),
            moves_to_go: Some(20),
        }),
        ..Limits::default()
    };
    assert_eq!(longest(&clocks, &white), 722.0);
    assert_eq!(longest(&clocks, &black), 422.0);
}

#[test]
fn a_machine_that_shows_no_move_gives_up_at_the_deadline() {
    let position = Chess::default();
    let mut dark = Dark::default();
    let answer = keypad::answer(&mut dark, &position, 75.0, &NEVER);
    assert_eq!(answer, Err(FollowError::Silent));
    gave_up_at(dark.now(), 75.0);
    let mut dark = Dark::default();
    let answer = sensors::answer(&mut dark, &position, 75.0, &NEVER);
    assert_eq!(answer, Err(FollowError::Silent));
    gave_up_at(dark.now(), 75.0);
    let mut dark = Dark::default();
    let answer = pressure::answer(&mut dark, &position, 75.0, &NEVER);
    assert_eq!(answer, Err(FollowError::Silent));
    gave_up_at(dark.now(), 75.0);
    let mut dark = Dark::default();
    let answer = sensory::answer(&mut dark, &position, 75.0, &NEVER);
    assert_eq!(answer, Err(FollowError::Silent));
    gave_up_at(dark.now(), 75.0);
}

#[test]
fn a_followed_machine_gives_up_when_the_clocks_say() {
    let (position, history) = after_e4();
    for (limits, deadline) in [(movetime(5), 170.0), (Limits::default(), LONGEST)] {
        let dark = Dark::default();
        let clock = dark.seconds.clone();
        let mut follower = Follower::default();
        let found = follower.find(
            || Ok(dark),
            &position,
            &history,
            longest(&limits, &position),
            &NEVER,
        );
        assert_eq!(found, Err(FollowError::Silent));
        gave_up_at(clock.get(), deadline);
    }
}

#[test]
fn retrying_an_input_shares_the_thinking_limit_and_respects_stop() {
    let (position, history) = after_e4();
    for (limit, cancel) in [(MARGIN, false), (MARGIN, true), (PROMPT, false)] {
        let dark = Dark {
            retry: Some(Retry::After(2.0)),
            ..Dark::default()
        };
        let mut follower = Follower::default();
        let found = follower.find(|| Ok(dark.clone()), &position, &history, limit, &|| {
            cancel && dark.now() >= limit - PROMPT
        });
        assert_eq!(found, Err(FollowError::Silent));
        // The two seconds with the hands off the board occur only on a retry.
        let elapsed = if cancel {
            limit - PROMPT
        } else if limit >= MARGIN {
            limit + 2.0
        } else {
            limit
        };
        gave_up_at(dark.now(), elapsed);
    }
}

// ---- Real time and live machines ----

/// A wall clock that moves only when told: a wait takes no time, the clock jumps to its end.
#[derive(Debug, Default)]
pub(crate) struct Fake {
    now: Mutex<f64>,
}

impl Fake {
    fn advance(&self, seconds: f64) {
        *self.lock() += seconds;
    }

    fn lock(&self) -> MutexGuard<'_, f64> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Time for Fake {
    fn now(&self) -> f64 {
        *self.lock()
    }

    fn wait_until(&self, until: f64, stop: &dyn Fn() -> bool) -> bool {
        if stop() {
            return false;
        }
        let mut now = self.lock();
        *now = now.max(until);
        true
    }
}

/// How long a [`Thinker`]'s player takes to enter a move on its board, and to make its own
/// move there (seconds of its time).
const ENTRY: f64 = 2.0;
const PLACING: f64 = 1.5;
/// How often a [`Thinker`] is looked at.
const GLANCE: f64 = 0.25;

/// A machine with a permanent brain: it shows its move (the first legal one) `think` seconds
/// of its time after the player's, sooner by what it thought on the player's turn when the
/// player played the move it expected (their first legal one). Its host takes `slowness`
/// seconds of the fake clock for each second of the machine's.
#[derive(Clone, Debug)]
struct Thinker {
    seconds: f64,
    host: Arc<Fake>,
    slowness: f64,
    think: f64,
    /// The thinking still to do on its move, while it thinks.
    thinking: Option<f64>,
    /// What it thought on the player's turn, on the move it expects.
    pondered: f64,
    expected: Option<Move>,
}

impl Thinker {
    fn new(host: &Arc<Fake>, think: f64, slowness: f64) -> Thinker {
        Thinker {
            seconds: 0.0,
            host: host.clone(),
            slowness,
            think,
            thinking: None,
            pondered: 0.0,
            expected: None,
        }
    }
}

impl Clocked for Thinker {
    fn run(&mut self, seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.seconds += seconds;
        self.host.advance(seconds * self.slowness);
        match self.thinking.as_mut() {
            Some(left) => *left -= seconds,
            None => self.pondered += seconds,
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.seconds
    }
}

impl Hands for Thinker {
    fn play(&mut self, _position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(ENTRY, stop)?;
        let head_start = if self.expected == Some(m) {
            self.pondered
        } else {
            0.0
        };
        self.thinking = Some((self.think - head_start).max(0.0));
        self.pondered = 0.0;
        Ok(())
    }

    fn go(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.thinking = Some(self.think);
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let start = self.seconds;
        while self.thinking.is_some_and(|left| left > 0.0) {
            if stop() {
                return Err(Halt::Stopped.into());
            }
            if self.seconds - start >= longest {
                return Err(FollowError::Silent);
            }
            self.run(GLANCE, stop)?;
        }
        let at = self.seconds;
        self.thinking = None;
        let moves = position.legal_moves();
        let m = *moves.first().ok_or(FollowError::Silent)?;
        let mut after = position.clone();
        after.play_unchecked(m);
        self.expected = after.legal_moves().first().copied();
        self.run(PLACING, stop)?;
        Ok(Shown { m, at })
    }
}

/// A follower at `speed` on the fake clock `wall`.
fn follower(speed: Speed, wall: &Arc<Fake>) -> Follower<Thinker> {
    let mut follower = Follower::default();
    follower.set_speed(speed);
    follower.set_time(wall.clone());
    follower
}

/// The machine's move found at once, `think` seconds a move on a host `slowness` times as
/// slow; the fake clock's time when it was given.
fn answered(speed: Speed, think: f64, slowness: f64) -> (Result<Move, FollowError>, f64) {
    let wall = Arc::new(Fake::default());
    let (position, history) = after_e4();
    let thinker = Thinker::new(&wall, think, slowness);
    let mut follower = follower(speed, &wall);
    let found = follower.find(|| Ok(thinker), &position, &history, LONGEST, &NEVER);
    (found, wall.now())
}

/// The live machine run on until it has caught the wall clock up.
fn idle_until_in_step(follower: &mut Follower<Thinker>) {
    for _ in 0..100_000 {
        match follower.idle() {
            Some(wait) if wait > Duration::ZERO => return,
            Some(_) => {}
            None => panic!("no machine is live"),
        }
    }
    panic!("the live machine never caught up");
}

/// The game after 1. e4 and the machine's answer to it, the player's move then played: the
/// one the machine expects, or another.
fn next_move(position: &Chess, history: &[Chess], ours: Move, expected: bool) -> Vec<Chess> {
    let mut game = history.to_vec();
    let mut after = position.clone();
    after.play_unchecked(ours);
    game.push(after.clone());
    let moves = after.legal_moves();
    let theirs = if expected { moves[0] } else { moves[1] };
    after.play_unchecked(theirs);
    game.push(after);
    game
}

#[test]
fn the_options_set_the_speed() {
    let mut follower = Follower::<Thinker>::default();
    assert_eq!(follower.speed(), Speed::Fast);
    assert!(follower.set_option("realtime", "live"));
    assert_eq!(follower.speed(), Speed::Live);
    assert!(follower.set_option(REAL_TIME, "real"));
    assert_eq!(follower.speed(), Speed::Real);
    assert!(follower.set_option(REAL_TIME, "sometimes"));
    assert_eq!(follower.speed(), Speed::Real);
    assert!(follower.set_option(REAL_TIME, "off"));
    assert_eq!(follower.speed(), Speed::Fast);
    assert!(!follower.set_option("Level", "a1"));
    assert_eq!(follower.idle(), None);
}

/// Real time: the move given when the machine showed it, thirty seconds after the player's
/// move came; neither the player's move entered on its board nor its own made there delays
/// it. As fast as the host allows: at once.
#[test]
fn a_machine_in_real_time_answers_when_it_shows_its_move() {
    let (found, given) = answered(Speed::Real, 30.0, 0.0);
    assert!(found.is_ok());
    assert_eq!(given, 30.0);
    let (found, given) = answered(Speed::Fast, 30.0, 0.0);
    assert!(found.is_ok());
    assert_eq!(given, 0.0);
}

/// A host twice as slow as the machine: the move given when the emulation found it (its
/// hands' time included), no later.
#[test]
fn a_machine_slower_than_real_time_is_not_held_back() {
    let (found, given) = answered(Speed::Real, 30.0, 2.0);
    assert!(found.is_ok());
    assert_eq!(given, 2.0 * (ENTRY + 30.0 + PLACING));
}

/// The stop flag ends the wait at once, on the host's clock: no move.
#[test]
fn the_stop_flag_ends_the_wait_at_once() {
    let (position, history) = after_e4();
    let thinker = Thinker::new(&Arc::new(Fake::default()), 3600.0, 0.0);
    let mut follower = Follower::default();
    follower.set_speed(Speed::Live);
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = stopped.clone();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::Relaxed);
    });
    let begun = Instant::now();
    let stop = || stopped.load(Ordering::Relaxed);
    let found = follower.find(|| Ok(thinker), &position, &history, LONGEST, &stop);
    let waited = begun.elapsed();
    assert!(stopper.join().is_ok());
    assert_eq!(found, Err(Halt::Stopped.into()));
    assert!(waited < Duration::from_millis(500), "{waited:?}");
    assert!(!follower.is_live());
}

/// Live: the machine runs on while the player thinks, in step with the wall clock (its
/// hands' time on its board waited out first); the player's move is entered on it.
#[test]
fn a_live_machine_runs_on_the_players_time() {
    let wall = Arc::new(Fake::default());
    let (position, history) = after_e4();
    let mut follower = follower(Speed::Live, &wall);
    let thinker = Thinker::new(&wall, 30.0, 0.0);
    let ours = follower
        .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
        .expect("its move");
    assert_eq!(wall.now(), 30.0);
    // Its move showed at 32 s of its time (2 s to enter 1. e4, 30 s to think), was made on
    // its board by 33.5 s: until the wall clock is there, it waits.
    assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));
    let wait = follower.idle().expect("live");
    assert!(wait >= Duration::from_secs(1), "{wait:?}");
    assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));
    // The player thinks twenty seconds: so does the machine.
    wall.advance(20.0);
    idle_until_in_step(&mut follower);
    let seconds = follower.live_seconds().expect("live");
    assert!(
        (ENTRY + 30.0 + 20.0 - BACKGROUND..=ENTRY + 30.0 + 20.0).contains(&seconds),
        "{seconds}"
    );
    // The player's move, as the machine expected it: it pondered on it, and answers sooner.
    let game = next_move(&position, &history, ours, true);
    let now = wall.now();
    let found = follower.find(
        || panic!("the live machine"),
        &game[3],
        &game,
        LONGEST,
        &NEVER,
    );
    assert_eq!(found, Ok(game[3].legal_moves()[0]));
    let thought = wall.now() - now;
    assert!(thought < 10.0, "{thought}");
    assert!(follower.is_live());
}

/// Another move than the one it expected: the whole thirty seconds.
#[test]
fn a_live_machine_that_guessed_wrong_thinks_its_whole_time() {
    let wall = Arc::new(Fake::default());
    let (position, history) = after_e4();
    let mut follower = follower(Speed::Live, &wall);
    let thinker = Thinker::new(&wall, 30.0, 0.0);
    let ours = follower
        .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
        .expect("its move");
    wall.advance(20.0);
    idle_until_in_step(&mut follower);
    let game = next_move(&position, &history, ours, false);
    let now = wall.now();
    let found = follower.find(
        || panic!("the live machine"),
        &game[3],
        &game,
        LONGEST,
        &NEVER,
    );
    assert!(found.is_ok());
    assert_eq!(wall.now() - now, 30.0);
}

/// A takeback: the live machine is switched off, the copy kept at the ply takes over (it
/// thinks its thirty seconds again, from where it was); a game that does not start from the
/// starting position, a stop, a new game or another speed switch it off too.
#[test]
fn a_takeback_falls_back_to_the_copies() {
    let wall = Arc::new(Fake::default());
    let (position, history) = after_e4();
    let mut follower = follower(Speed::Live, &wall);
    let thinker = Thinker::new(&wall, 30.0, 0.0);
    let ours = follower
        .find(|| Ok(thinker), &position, &history, LONGEST, &NEVER)
        .expect("its move");
    wall.advance(20.0);
    idle_until_in_step(&mut follower);
    // Its move taken back: asked again after 1. e4.
    let now = wall.now();
    let again = follower.find(
        || panic!("the copy after 1. e4"),
        &position,
        &history,
        LONGEST,
        &NEVER,
    );
    assert_eq!(again, Ok(ours));
    assert_eq!(wall.now() - now, 30.0);
    // The copy went on from 2 s of its time, not from the live machine's 52 s.
    assert_eq!(follower.live_seconds(), Some(ENTRY + 30.0 + PLACING));

    let stopped = follower.find(
        || panic!("the live machine"),
        &next_move(&position, &history, ours, true)[3],
        &next_move(&position, &history, ours, true),
        LONGEST,
        &|| true,
    );
    assert_eq!(stopped, Err(Halt::Stopped.into()));
    assert!(!follower.is_live());

    let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
    assert_eq!(found, Ok(ours));
    assert!(follower.is_live());
    let elsewhere = history[1].clone();
    assert_eq!(
        follower.find(
            || panic!("no machine"),
            &elsewhere,
            std::slice::from_ref(&elsewhere),
            LONGEST,
            &NEVER,
        ),
        Err(FollowError::OtherStart)
    );
    assert!(!follower.is_live());

    let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
    assert_eq!(found, Ok(ours));
    assert!(follower.is_live());
    follower.set_option(REAL_TIME, "real");
    assert!(!follower.is_live());
    follower.set_speed(Speed::Live);
    let found = follower.find(|| panic!("the copy"), &position, &history, LONGEST, &NEVER);
    assert_eq!(found, Ok(ours));
    assert!(follower.is_live());
    follower.clear();
    assert!(!follower.is_live());
    assert_eq!(follower.idle(), None);
}

/// A machine that thinks ten seconds and plays its first legal move. Its key makes it play
/// the side to move; pressed while it thinks, it plays at once, or (`lost`) stops for good.
#[derive(Clone, Debug)]
struct Toy {
    seconds: f64,
    thinks: Option<f64>,
    lost: bool,
    hurried: bool,
}

impl Clocked for Toy {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        self.seconds += seconds;
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.seconds
    }
}

impl Hands for Toy {
    fn snapshot_limit(&self) -> Option<usize> {
        Some(4)
    }

    fn play(&mut self, _: &Chess, _: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.thinks = Some(self.seconds + 10.0);
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(0.5, stop)?;
        self.hurried = self.thinks.is_some();
        self.thinks = match self.thinks {
            Some(_) if self.lost => Some(f64::MAX),
            Some(_) => Some(self.seconds),
            None => Some(self.seconds + 10.0),
        };
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let end = self.seconds + longest;
        while self.thinks.is_none_or(|at| self.seconds < at) {
            if self.seconds > end {
                return Err(FollowError::Silent);
            }
            self.run(0.25, stop)?;
        }
        self.thinks = None;
        Ok(Shown {
            m: position.legal_moves()[0],
            at: self.seconds,
        })
    }
}

/// The game's next move by the player, then the machine's; or the machine's alone.
fn next(
    follower: &mut Follower<Toy>,
    lost: bool,
    game: &mut Vec<Chess>,
    player: bool,
) -> Option<Move> {
    let step = |game: &mut Vec<Chess>, m: Move| {
        let mut after = game.last().cloned().unwrap_or_default();
        after.play_unchecked(m);
        game.push(after);
    };
    if player {
        let moves = game.last()?.legal_moves();
        step(game, moves[moves.len() - 1]);
    }
    let toy = Toy {
        seconds: 0.0,
        thinks: None,
        lost,
        hurried: false,
    };
    let position = game.last()?.clone();
    let m = follower
        .find(|| Ok(toy), &position, game, 60.0, &NEVER)
        .ok()?;
    step(game, m);
    Some(m)
}

fn thought(follower: &Follower<Toy>) -> f64 {
    let known = &follower.known;
    let [.., before, after] = known.as_slice() else {
        panic!("two positions")
    };
    after.machine.as_ref().expect("latest snapshot").seconds
        - before.machine.as_ref().expect("preceding snapshot").seconds
}

/// "Move now": its key pressed after a second, the move comes; a machine lost by the key
/// thinks again from the start, and plays.
#[test]
fn hurried() {
    for lost in [false, true] {
        let mut follower = Follower::default();
        let mut game = vec![Chess::default()];
        next(&mut follower, lost, &mut game, true).expect("a move");
        assert!((9.9..10.5).contains(&thought(&follower)));
        let hurry = StopFlag::new();
        hurry.stop();
        follower.hurried_by(&hurry);
        next(&mut follower, lost, &mut game, true).expect("a move");
        let last = follower.known.last().expect("known");
        assert_eq!(
            last.machine.as_ref().expect("latest snapshot").hurried,
            !lost
        );
        let seconds = thought(&follower);
        assert!(
            if lost { seconds > 9.9 } else { seconds < 2.5 },
            "{seconds}"
        );
    }
}

#[test]
fn distant_takebacks_replay_the_game_but_recent_ones_reuse_the_snapshot() {
    let mut follower = Follower::default();
    let mut game = vec![Chess::default()];
    let replies: Vec<_> = (0..5)
        .map(|_| next(&mut follower, false, &mut game, true).expect("a legal reply"))
        .collect();
    let boots = Cell::new(0);
    for (ply, expected_boots) in [(9, 0), (3, 1)] {
        let reply = follower.find(
            || {
                boots.set(boots.get() + 1);
                Ok(Toy {
                    seconds: 0.0,
                    thinks: None,
                    lost: false,
                    hurried: false,
                })
            },
            &game[ply],
            &game[..=ply],
            60.0,
            &NEVER,
        );
        assert_eq!(reply.expect("a reply after taking back"), replies[ply / 2]);
        assert_eq!(boots.get(), expected_boots);
    }
}

/// The machine takes the other side on the player's turn, and gives it back; the copies kept
/// at each ply follow a change taken back before its move is made.
#[test]
fn sides_changed() {
    let mut follower = Follower::default();
    let mut game = vec![Chess::default()];
    // White from the start, then Black on the player's turn, and White again.
    for player in [false, true, false, true, false, true] {
        assert!(next(&mut follower, false, &mut game, player).is_some());
    }
    assert_eq!(follower.known.len(), game.len());
    // Its move not made after all: the player's is, and it answers.
    assert!(next(&mut follower, false, &mut game, false).is_some());
    game.pop();
    assert!(next(&mut follower, false, &mut game, true).is_some());
    assert_eq!(follower.known.len(), game.len());
}
