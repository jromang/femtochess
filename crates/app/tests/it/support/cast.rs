//! The engines of a test: stand-ins for Maia and Gaia, on the threads the application starts for
//! them, which the test waits for and holds.
//!
//! A thread runs when it likes; [`Cast::settle`] makes the outcome certain all the same. It
//! returns once each engine has done everything the application asked of it, or waits where the
//! test holds it ([`Cast::hold`]), its answers on their way to the next tick.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use femtochess_app::Makers;
use femtochess_core::shakmaty::{Chess, Move};
use femtochess_engines::worker::{BuildError, Make};
use femtochess_engines::{Analysis, Engine, EngineError, Limits, SearchResult, StopFlag};
use femtochess_platform::{ThreadClass, Threads};

use super::engines::FIRST_SIGHT;
use super::{HANG, locked};

/// How often an engine that waits looks whether it is still to wait: a stop flag wakes nobody,
/// nor does the application as it asks something.
const LOOK: Duration = Duration::from_millis(1);

/// The engines of a test, shared by its copies.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cast(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct State {
    /// Each engine built and dropped, in order.
    events: Vec<String>,
    alive: usize,
    /// The most of them alive at once.
    most: usize,
    /// The searches and analyses asked of each, by name.
    asked: BTreeMap<&'static str, usize>,
    /// The options each was given last, by its name and the option's.
    options: BTreeMap<(&'static str, String), String>,
    /// The names of those the test holds.
    held: BTreeSet<&'static str>,
    /// The names of those whose next construction the test holds, and the constructions held.
    unbuilt: BTreeSet<&'static str>,
    building: BTreeMap<usize, &'static str>,
    /// What each engine and each job does now, by its number.
    doing: BTreeMap<usize, Doing>,
    next: usize,
    /// Counts the calls of [`Cast::settle`].
    round: usize,
}

#[derive(Clone, Debug)]
enum Doing {
    /// It is being built, or does what it was asked.
    Working,
    /// Nothing was left to do after the call of [`Cast::settle`] of this number.
    Idle { since: usize },
    /// The test holds the search or the construction of the engine of this name, which this
    /// stops.
    Held(&'static str, StopFlag),
}

impl State {
    /// What the test held of `name` is waited for, even before its thread wakes.
    fn go_on(&mut self, name: &str) {
        for doing in self.doing.values_mut() {
            if matches!(doing, Doing::Held(held, _) if *held == name) {
                *doing = Doing::Working;
            }
        }
    }
}

impl Doing {
    fn settled(&self, round: usize) -> bool {
        match self {
            Doing::Working => false,
            Doing::Idle { since } => *since >= round,
            // Stopped, it goes on at once: its end is waited for.
            Doing::Held(_, stop) => !stop.is_stopped(),
        }
    }
}

impl Cast {
    /// What builds the engines: `maia` and `gaia` in place of the real ones; any file in the
    /// place of Gaia's network is one.
    pub(crate) fn makers<M, G>(
        &self,
        maia: impl Fn() -> M + Send + Sync + 'static,
        gaia: impl Fn() -> G + Send + Sync + 'static,
    ) -> Makers
    where
        M: Engine + 'static,
        G: Engine + 'static,
    {
        let (for_maia, for_gaia) = (self.clone(), self.clone());
        Makers {
            maia: Arc::new(move |_, _, _| {
                let engine = maia();
                for_maia.make("Maia", Told::GivesUp, Box::new(|_| Ok(Box::new(engine))))
            }),
            gaia: Arc::new(move |_| {
                let engine = gaia();
                for_gaia.make("Gaia", Told::Finishes, Box::new(|_| Ok(Box::new(engine))))
            }),
            is_network: Arc::new(std::path::Path::exists),
        }
    }

    /// Maia and Gaia themselves, waited for as the stand-ins are.
    pub(crate) fn real(&self) -> Makers {
        let real = Makers::default();
        let (for_maia, for_gaia) = (self.clone(), self.clone());
        let (maia, gaia) = (real.maia, real.gaia);
        Makers {
            maia: Arc::new(move |weights, elo, seed| {
                for_maia.make("Maia", Told::Finishes, maia(weights, elo, seed))
            }),
            gaia: Arc::new(move |network| for_gaia.make("Gaia", Told::Finishes, gaia(network))),
            is_network: real.is_network,
        }
    }

    /// `build`, whose engine is waited for from now on.
    fn make(&self, name: &'static str, told: Told, build: Make) -> Make {
        let place = self.place();
        let cast = self.clone();
        Box::new(move |stop| {
            if !place.builds(name, stop) && told == Told::GivesUp {
                locked(&cast.0.state)
                    .events
                    .push(format!("{name} given up"));
                return Err(BuildError::GivenUp);
            }
            let engine = build(stop)?;
            {
                let mut state = locked(&cast.0.state);
                state.events.push(format!("{name} built"));
                state.alive += 1;
                state.most = state.most.max(state.alive);
            }
            Ok(Box::new(StandIn {
                engine,
                place,
                name,
                worked: true,
                waited_in: 0,
            }))
        })
    }

    fn place(&self) -> Place {
        let mut state = locked(&self.0.state);
        let number = state.next;
        state.next += 1;
        state.doing.insert(number, Doing::Working);
        Place {
            cast: self.clone(),
            number,
        }
    }

    /// Each engine built and dropped, in order.
    pub(crate) fn events(&self) -> Vec<String> {
        locked(&self.0.state).events.clone()
    }

    /// The most engines alive at once.
    pub(crate) fn most(&self) -> usize {
        locked(&self.0.state).most
    }

    /// How many searches and analyses `name` was asked for.
    pub(crate) fn asked(&self, name: &str) -> usize {
        locked(&self.0.state)
            .asked
            .get(name)
            .copied()
            .unwrap_or_default()
    }

    /// What `name` was last told of an option.
    pub(crate) fn option(&self, name: &'static str, option: &str) -> Option<String> {
        let state = locked(&self.0.state);
        state.options.get(&(name, option.into())).cloned()
    }

    /// From now on `name` keeps what it finds beyond its first sight, until released or stopped.
    pub(crate) fn hold(&self, name: &'static str) {
        locked(&self.0.state).held.insert(name);
    }

    pub(crate) fn release(&self, name: &str) {
        let mut state = locked(&self.0.state);
        state.held.remove(name);
        state.go_on(name);
        self.0.changed.notify_all();
    }

    /// The next construction of `name` waits until released, or until it is told to stop.
    pub(crate) fn hold_building(&self, name: &'static str) {
        locked(&self.0.state).unbuilt.insert(name);
    }

    pub(crate) fn release_building(&self, name: &str) {
        let mut state = locked(&self.0.state);
        state.building.retain(|_, held| *held != name);
        state.go_on(name);
        self.0.changed.notify_all();
    }

    /// Whether an engine is in a search, or being built, that the test holds.
    pub(crate) fn holds_one(&self) -> bool {
        locked(&self.0.state)
            .doing
            .values()
            .any(|doing| matches!(doing, Doing::Held(..)))
    }

    /// Waits until every engine has done what it was asked, or is held; and until the
    /// application's jobs on the card are over.
    pub(crate) fn settle(&self) {
        let mut state = locked(&self.0.state);
        state.round += 1;
        let round = state.round;
        let (state, waited) = self
            .0
            .changed
            .wait_timeout_while(state, HANG, |state| {
                !state.doing.values().all(|doing| doing.settled(round))
            })
            .expect("no engine panicked");
        assert!(!waited.timed_out(), "an engine is stuck: {state:?}");
    }
}

/// What a construction held by the test does once told to stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Told {
    /// As Maia, between two reads of its weights.
    GivesUp,
    /// As Gaia, which is built all the same.
    Finishes,
}

/// The threads the application asks for: std's, its jobs on the card waited for.
impl Threads for Cast {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        let job = (class == ThreadClass::Load).then(|| self.place());
        std::thread::Builder::new()
            .name(class.name().into())
            .spawn(move || {
                run();
                drop(job);
            })
    }
}

/// An engine or a job among what [`Cast::settle`] waits for, until it is dropped.
#[derive(Debug)]
struct Place {
    cast: Cast,
    number: usize,
}

impl Place {
    fn now(&self, doing: Doing) {
        locked(&self.cast.0.state).doing.insert(self.number, doing);
        self.cast.0.changed.notify_all();
    }

    /// Waits while the test holds the engine `name`, or until `stop`: whether it goes on.
    fn pass(&self, name: &'static str, stop: &StopFlag) -> bool {
        self.wait(name, stop, |state| state.held.contains(name))
    }

    /// The same for the construction of `name`, if the test holds this one.
    fn builds(&self, name: &'static str, stop: &StopFlag) -> bool {
        {
            let mut state = locked(&self.cast.0.state);
            if !state.unbuilt.remove(name) {
                return true;
            }
            state.building.insert(self.number, name);
        }
        self.wait(name, stop, |state| {
            state.building.contains_key(&self.number)
        })
    }

    /// Waits while the test `holds`, or until `stop`: whether it goes on.
    fn wait(&self, name: &'static str, stop: &StopFlag, holds: impl Fn(&State) -> bool) -> bool {
        let shared = &self.cast.0;
        let mut state = locked(&shared.state);
        while holds(&state) && !stop.is_stopped() {
            state
                .doing
                .insert(self.number, Doing::Held(name, stop.clone()));
            shared.changed.notify_all();
            state = shared
                .changed
                .wait_timeout(state, LOOK)
                .expect("no engine panicked")
                .0;
        }
        state.doing.insert(self.number, Doing::Working);
        !stop.is_stopped()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        locked(&self.cast.0.state).doing.remove(&self.number);
        self.cast.0.changed.notify_all();
    }
}

/// An engine that tells the test what it does.
struct StandIn {
    engine: Box<dyn Engine>,
    place: Place,
    name: &'static str,
    /// It was asked something since it last waited.
    worked: bool,
    /// The round in which it last began to wait.
    waited_in: usize,
}

impl StandIn {
    fn asked(&mut self) {
        self.worked = true;
        let mut state = locked(&self.place.cast.0.state);
        *state.asked.entry(self.name).or_default() += 1;
    }
}

impl Engine for StandIn {
    fn name(&self) -> &str {
        self.engine.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        self.worked = true;
        let option = (self.name, name.to_string());
        let mut state = locked(&self.place.cast.0.state);
        state.options.insert(option, value.into());
        drop(state);
        self.engine.set_option(name, value);
    }

    fn new_game(&mut self) {
        self.worked = true;
        self.engine.new_game();
    }

    /// The worker calls it once nothing is left to do, and again when nothing came meanwhile:
    /// nothing was then waiting for this engine since the call before.
    fn idle(&mut self) -> Option<Duration> {
        let round = locked(&self.place.cast.0.state).round;
        let since = if std::mem::take(&mut self.worked) {
            0
        } else {
            self.waited_in
        };
        self.waited_in = round;
        self.place.now(Doing::Idle { since });
        Some(if since < round { Duration::ZERO } else { LOOK })
    }

    fn hurried_by(&mut self, hurry: &StopFlag) -> bool {
        self.engine.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.asked();
        if !self.place.pass(self.name, &limits.stop) {
            return None;
        }
        self.engine.go(position, history, limits)
    }

    fn failure(&self) -> Option<EngineError> {
        self.engine.failure()
    }

    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.asked();
        let (place, name) = (&self.place, self.name);
        let result =
            self.engine
                .go_reporting(position, history, limits, &mut |analysis: Analysis| {
                    if analysis.depth == FIRST_SIGHT || place.pass(name, &limits.stop) {
                        report(analysis);
                    }
                });
        // One that tells nothing on its way is held all the same.
        if self.place.pass(self.name, &limits.stop) {
            result
        } else {
            None
        }
    }

    fn policy(
        &mut self,
        position: &Chess,
        history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        self.worked = true;
        self.engine
            .policy(position, history, rating, opponent, stop)
    }

    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.asked();
        let (place, name) = (&self.place, self.name);
        self.engine.analyze(
            position,
            history,
            limits,
            lines,
            &mut |analysis: Analysis| {
                if analysis.depth == FIRST_SIGHT || place.pass(name, &limits.stop) {
                    report(analysis);
                }
            },
        )
    }
}

impl Drop for StandIn {
    fn drop(&mut self) {
        let mut state = locked(&self.place.cast.0.state);
        state.events.push(format!("{} dropped", self.name));
        state.alive -= 1;
    }
}
