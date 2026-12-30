//! The engines in memory, by their role, and which of them may be there together.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

use femtochess_core::preferences::{Opponent, Preferences, VintageSpeed};
use femtochess_engines::provisional::Provisional;
use femtochess_platform::{Capabilities, ThreadClass, Threads};
use femtochess_storage::FolderFiles;
use log::{info, warn};

use crate::engines::{Computer, EngineBook, Engines, OpponentSpec, Plan, Ready};
use crate::request::{EngineWorker, Info, Policy, Reply, RequestId};

/// What an engine is there for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// The player's opponent.
    Opponent,
    /// Gaia watching, giving hints or judging for the tutor: the opponent itself when it is Gaia,
    /// else one beside it.
    Analyst,
    /// The tutor's judge where Gaia does not fit beside Maia: the computer of the network alone.
    ComputerJudge,
    /// A Maia of the tutor's own, beside another opponent.
    TutorsMaia,
}

/// How Maia plays, as the preferences and the player's rating say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaiaSettings {
    pub elo: u32,
    /// It takes a human's time over its moves.
    pub human_time: bool,
    /// The player's rating.
    pub opponent_elo: u32,
}

/// Whether the engines may take the time of a human or of a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pace {
    Preferred,
    /// The scripted demos must not wait.
    Fastest,
}

impl Pace {
    pub(crate) fn of(scripted: bool) -> Pace {
        if scripted {
            Pace::Fastest
        } else {
            Pace::Preferred
        }
    }
}

/// What the engines' threads tell the application, and where they tell it.
struct Inbox<T> {
    sender: Sender<T>,
    receiver: Receiver<T>,
}

impl<T> Default for Inbox<T> {
    fn default() -> Inbox<T> {
        let (sender, receiver) = mpsc::channel();
        Inbox { sender, receiver }
    }
}

/// The opponent's name, and its Elo if it is Maia.
#[derive(Debug)]
struct Identity {
    name: String,
    maia_elo: Option<u32>,
}

struct Analyst {
    worker: EngineWorker,
    book: EngineBook,
}

/// The engines in memory.
///
/// **Maia and Gaia together, where they fit** (`Capabilities::maia_and_gaia`: the PC, and the
/// CoreP4X with Maia in int8, some 6 MiB beside Gaia's 16): the analysing Gaia (a hint, an
/// analysis, the tutor's judge) is built beside Maia the opponent and stays; a Maia of the
/// tutor's own beside Gaia or a vintage machine. One Gaia at a time all the same (its network
/// and its stop flag are the process's), and one Maia.
///
/// **Elsewhere, one big engine at a time.** Maia in f32 (some 21 MiB) and Gaia do not fit
/// together in a board's 32 MiB of PSRAM, with the rest: they are never built at the same time.
/// An engine goes, its thread ended and its memory given back ([`EngineWorker::close`]), before
/// the next is built:
/// - the opponent changed: the old one goes, and the analysing Gaia too before a big one;
/// - the analysing Gaia (a hint, an analysis) wanted during a game against Maia: Maia is put
///   away, then Gaia built; Maia comes back, Gaia gone first, when it must play (its search
///   waits for it on its thread), or as soon as Gaia is done with (a hint given, the engine no
///   longer watching) to be ready meanwhile. A Gaia opponent is its own analyst; the small
///   engines (the vintage machines, the provisional engine, a computer of the network alone)
///   stay.
pub(crate) struct EngineRoster {
    /// What builds them: the card, the overrides, a seed.
    engines: Engines,
    threads: Arc<dyn Threads>,
    pace: Pace,
    /// Maia and Gaia fit in memory together.
    together: bool,
    engine_memory: usize,
    /// The opponent that plays; another engine is built when the preferences change.
    spec: OpponentSpec,
    identity: Identity,
    /// The opponent's engine: `None` while it is put away (Maia, for the analysing Gaia), until
    /// it must play or Gaia is done with.
    opponent: Option<EngineWorker>,
    /// Gaia watching or giving hints, when it is not the opponent (one Gaia at a time).
    analyst: Option<Analyst>,
    judge: Option<EngineWorker>,
    tutors_maia: Option<EngineWorker>,
    /// The opponent's opening book (none for Maia, which plays its own openings).
    book: Option<EngineBook>,
    replies: Inbox<Reply>,
    infos: Inbox<Info>,
    policies: Inbox<Policy>,
}

impl EngineRoster {
    /// Starts the first opponent. Maia and Gaia are read on their thread while the start goes on,
    /// and a first search waits for them there. The provisional engine takes the place of one that
    /// cannot be built.
    pub(crate) fn start(
        engines: Engines,
        threads: Arc<dyn Threads>,
        pace: Pace,
        capabilities: &Capabilities,
        prefs: &Preferences,
    ) -> std::io::Result<EngineRoster> {
        let spec = OpponentSpec::of(prefs, engines.plays(prefs.opponent));
        let replies = Inbox::default();
        let plan = engines.build(&spec, prefs.elo);
        let opponent = launch(threads.as_ref(), plan.ready, replies.sender.clone())?;
        Ok(EngineRoster {
            engines,
            threads,
            pace,
            together: capabilities.maia_and_gaia,
            engine_memory: capabilities.engine_memory,
            spec,
            identity: Identity {
                name: plan.name,
                maia_elo: plan.elo,
            },
            opponent: Some(opponent),
            analyst: None,
            judge: None,
            tutors_maia: None,
            book: plan.book,
            replies,
            infos: Inbox::default(),
            policies: Inbox::default(),
        })
    }

    // ---- What there is ----

    pub(crate) fn engines(&self) -> &Engines {
        &self.engines
    }

    /// The opponent's name, as the screens and the saved games say it.
    pub(crate) fn name(&self) -> &str {
        &self.identity.name
    }

    /// Maia's Elo, when it is the opponent (put away or not).
    pub(crate) fn maia_elo(&self) -> Option<u32> {
        self.identity.maia_elo
    }

    /// Gaia, or a computer of the network, is the opponent.
    pub(crate) fn plays_strong(&self) -> bool {
        self.spec.kind == Opponent::Strong
    }

    /// A vintage machine is the opponent.
    pub(crate) fn plays_vintage(&self) -> bool {
        self.spec.kind == Opponent::Vintage
    }

    /// Who plays, as the preferences chose it.
    pub(crate) fn spec(&self) -> &OpponentSpec {
        &self.spec
    }

    pub(crate) fn set_capabilities(&mut self, capabilities: &Capabilities) {
        self.together = capabilities.maia_and_gaia;
        self.engine_memory = capabilities.engine_memory;
    }

    fn remote_analysis_only(&self, spec: &OpponentSpec) -> bool {
        spec.kind == Opponent::Vintage
            && !femtochess_core::vintage::local_analysis_fits(&spec.vintage, self.engine_memory)
    }

    /// The analysing Gaia would take the place of Maia, the opponent.
    pub(crate) fn analyst_evicts_maia(&self) -> bool {
        // A computer of the network alone is small; Gaia is big.
        self.identity.maia_elo.is_some() && !self.together && self.engines.has_gaia()
    }

    // ---- By their role ----

    /// The engine there now for a role: none is started.
    pub(crate) fn current(&self, role: Role) -> Option<&EngineWorker> {
        match self.place(role) {
            Role::Opponent => self.opponent.as_ref(),
            Role::Analyst => self.analyst.as_ref().map(|a| &a.worker),
            Role::ComputerJudge => self.judge.as_ref(),
            Role::TutorsMaia => self.tutors_maia.as_ref(),
        }
    }

    pub(crate) fn current_mut(&mut self, role: Role) -> Option<&mut EngineWorker> {
        match self.place(role) {
            Role::Opponent => self.opponent.as_mut(),
            Role::Analyst => self.analyst.as_mut().map(|a| &mut a.worker),
            Role::ComputerJudge => self.judge.as_mut(),
            Role::TutorsMaia => self.tutors_maia.as_mut(),
        }
    }

    /// Gaia the opponent is its own analyst.
    fn place(&self, role: Role) -> Role {
        match role {
            Role::Analyst if self.plays_strong() => Role::Opponent,
            Role::Analyst if self.remote_analysis_only(&self.spec) => Role::ComputerJudge,
            role => role,
        }
    }

    /// The engine of a role beside the opponent, started if it can be. The analysing Gaia puts
    /// Maia away first where they do not fit together. `None` without its files, or a computer of
    /// the network in Gaia's place.
    pub(crate) fn worker(&mut self, role: Role, maia_elo: u32) -> Option<&mut EngineWorker> {
        let place = self.place(role);
        if place != Role::Opponent && self.current(place).is_none() {
            let book = EngineBook::empty();
            let ready = match place {
                Role::Opponent => None,
                Role::Analyst => self.engines.has_strong().then(|| {
                    if self.analyst_evicts_maia() {
                        self.put_away();
                    }
                    self.engines.gaia(&book)
                }),
                Role::ComputerJudge => self.engines.computer_judge(),
                Role::TutorsMaia if self.remote_analysis_only(&self.spec) => None,
                Role::TutorsMaia => self.engines.tutor_maia(maia_elo),
            };
            let started = launch(self.threads.as_ref(), ready?, self.replies.sender.clone())
                .map_err(|e| warn!("engine beside the opponent: {e}"))
                .ok();
            match place {
                Role::Opponent => {}
                Role::Analyst => self.analyst = started.map(|worker| Analyst { worker, book }),
                Role::ComputerJudge => self.judge = started,
                Role::TutorsMaia => self.tutors_maia = started,
            }
        }
        self.current_mut(place)
    }

    /// The opponent is still being built on its thread.
    pub(crate) fn is_building(&self) -> bool {
        self.opponent
            .as_ref()
            .is_some_and(EngineWorker::is_building)
    }

    /// As [`EngineRoster::worker`], for the tutor, which asks again at each tick: no engine is
    /// started beside an opponent that is still being built. The opponent takes its memory first,
    /// Gaia its table above all, a block that nothing may have cut into.
    pub(crate) fn worker_in_turn(
        &mut self,
        role: Role,
        maia_elo: u32,
    ) -> Option<&mut EngineWorker> {
        if self.is_building() && self.current(role).is_none() {
            return None;
        }
        self.worker(role, maia_elo)
    }

    /// A Maia to compare the moves of players: a paused game can lend its own, and the tutor's is
    /// read only where both fit.
    pub(crate) fn comparison_maia(&mut self, elo: u32) -> Option<&mut EngineWorker> {
        if self.identity.maia_elo.is_some() {
            self.opponent.as_mut()
        } else if self.together {
            self.worker(Role::TutorsMaia, elo)
        } else {
            None
        }
    }

    /// The opponent, brought back if it was put away.
    pub(crate) fn opponent(&mut self, maia: MaiaSettings) -> Option<&mut EngineWorker> {
        self.bring_back(maia);
        self.opponent.as_mut()
    }

    /// Whether `id` is the last request of the engine there for a role: neither replaced nor
    /// cancelled.
    pub(crate) fn has(&self, role: Role, id: RequestId) -> bool {
        self.current(role).and_then(EngineWorker::current_id) == Some(id)
    }

    /// Cancels the request `id`, if an engine has it still.
    pub(crate) fn cancel(&mut self, id: RequestId) {
        for worker in [
            self.opponent.as_mut(),
            self.analyst.as_mut().map(|a| &mut a.worker),
            self.judge.as_mut(),
            self.tutors_maia.as_mut(),
        ]
        .into_iter()
        .flatten()
        {
            if worker.current_id() == Some(id) {
                worker.cancel();
            }
        }
    }

    // ---- One big engine at a time ----

    /// Maia goes for the analysing Gaia, its memory given back before Gaia is built (where they do
    /// not fit together).
    fn put_away(&mut self) {
        if let Some(maia) = self.opponent.take() {
            maia.close();
            info!("engine: {} put away for the analysing Gaia", self.name());
        }
    }

    /// The opponent put away for the analysing Gaia comes back: Gaia goes first, its memory given
    /// back, then the opponent is built again on its thread while the application goes on (a
    /// search waits for it there). Nothing when it is there.
    pub(crate) fn bring_back(&mut self, maia: MaiaSettings) {
        if self.opponent.is_some() {
            return;
        }
        self.close_analyst();
        let plan = self.engines.build(&self.spec, maia.elo);
        match self.start_opponent(plan, None) {
            Ok(()) => {
                info!("engine: {} comes back", self.name());
                self.set_maia(maia);
            }
            Err(e) => warn!("engine: {e}"),
        }
    }

    /// The opponent of `wanted` plays from now on, Maia at `elo`, unless it does already. Gaia's
    /// place is built again for a `new_computer`. The last request of the opponent that went, if
    /// it had one: nobody else answers it. The tutor, if it is on (`tutored`), wants a Maia beside
    /// another opponent.
    pub(crate) fn play(
        &mut self,
        wanted: OpponentSpec,
        new_computer: bool,
        elo: u32,
        tutored: bool,
    ) -> Option<RequestId> {
        if wanted == self.spec && !(new_computer && self.plays_strong()) {
            return None;
        }
        let asked = self
            .current(Role::Opponent)
            .and_then(EngineWorker::current_id);
        let share = self.together
            && tutored
            && !new_computer
            && self.engines.computer.is_none()
            && self.engines.book.is_none();
        self.replace_opponent(wanted, elo, tutored, share);
        asked
    }

    /// The opponent before goes first, its memory given back, and the analysing Gaia
    /// too before Gaia (Gaia's network and stop flag are the process's: one Gaia at a time), or
    /// before Maia where they do not fit together (one big engine at a time); the tutor's own
    /// Maia before Maia. A big one is then built on its thread while the application goes on: a
    /// search waits for it there. What stops here is the time for the old one to stop, or to be
    /// built if it still was and does not give up.
    ///
    /// With the tutor active, keep both local workers across role changes.
    /// Rebuilding either can fragment PSRAM before its largest allocation.
    /// A fixed book and a remote connection belong to the selected opponent.
    fn replace_opponent(&mut self, wanted: OpponentSpec, elo: u32, tutored: bool, share: bool) {
        let begun = Instant::now();
        let to_maia = wanted.kind == Opponent::HumanLike;
        let is_maia = self.identity.maia_elo.is_some() && !self.is_building();
        let remote_only = self.remote_analysis_only(&wanted);
        if self.together && tutored && is_maia && !to_maia && !remote_only {
            close(&mut self.tutors_maia);
            self.tutors_maia = self.opponent.take();
            idle(&mut self.tutors_maia);
            info!("tutor: its Maia is the one that played, {}", self.name());
        } else if share
            && !remote_only
            && self.plays_strong()
            && wanted.kind != Opponent::Strong
            && self.opponent.as_ref().is_some_and(local_gaia)
            && self.book.as_mut().is_some_and(EngineBook::detach)
            && let (Some(mut worker), Some(book)) = (self.opponent.take(), self.book.take())
        {
            worker.new_game();
            self.analyst = Some(Analyst { worker, book });
        } else {
            close(&mut self.opponent);
        }
        // One Gaia at a time; and a big engine beside Gaia only where both fit.
        let promote = share
            && wanted.kind == Opponent::Strong
            && self.analyst.as_ref().is_some_and(|a| local_gaia(&a.worker));
        if !promote
            && (remote_only
                || wanted.kind == Opponent::Strong
                || self.engines.big(wanted.kind) && !self.together)
        {
            self.close_analyst();
        }
        // The tutor's own Maia goes for Maia the opponent, or where Maia and Gaia do not fit; its
        // computer alone serves only beside Maia.
        let ready = self.tutors_maia.as_ref().is_some_and(|m| !m.is_building());
        let mut lent = (to_maia && ready)
            .then(|| self.tutors_maia.take())
            .flatten();
        idle(&mut lent);
        if to_maia || !self.together || remote_only {
            close(&mut self.tutors_maia);
        }
        if !to_maia {
            close(&mut self.judge);
        }
        if promote && let Some(Analyst { mut worker, book }) = self.analyst.take() {
            worker.new_game();
            self.identity = Identity {
                name: worker.name().to_owned(),
                maia_elo: None,
            };
            self.book = Some(book);
            self.opponent = Some(worker);
        } else {
            let plan = self.engines.build(&wanted, elo);
            if let Err(e) = self.start_opponent(plan, lent) {
                warn!("engine: {e}");
            }
        }
        self.spec = wanted;
        info!("engine: {}, in {:.1?}", self.name(), begun.elapsed());
    }

    /// Starts the opponent of `plan`, without waiting for one that is built on its thread: `maia`,
    /// there already, if that is who plays.
    fn start_opponent(&mut self, plan: Plan, maia: Option<EngineWorker>) -> std::io::Result<()> {
        // Who plays is known even without a thread for it now: it is brought back later.
        self.identity = Identity {
            name: plan.name,
            maia_elo: plan.elo,
        };
        self.book = plan.book;
        if maia.is_some() && plan.elo.is_some() {
            self.opponent = maia;
            return Ok(());
        }
        let mut unwanted = maia;
        close(&mut unwanted);
        let replies = self.replies.sender.clone();
        self.opponent = Some(launch(self.threads.as_ref(), plan.ready, replies)?);
        Ok(())
    }

    /// The computers of the network can be reached from now on.
    pub(crate) fn set_remote(&mut self, remote: crate::engines::Remote) {
        self.engines.remote = Some(remote);
    }

    /// Another computer in Gaia's place, or none: what analyses goes.
    pub(crate) fn set_computer(&mut self, computer: Option<Computer>) {
        self.engines.computer = computer;
        self.close_analyst();
        close(&mut self.judge);
    }

    fn close_analyst(&mut self) {
        if let Some(analyst) = self.analyst.take() {
            analyst.worker.close();
        }
    }

    // ---- Their settings ----

    /// Maia's options, once it comes back when it is put away. Nothing for another opponent.
    pub(crate) fn set_maia(&mut self, maia: MaiaSettings) {
        if self.identity.maia_elo.is_none() {
            return;
        }
        self.identity = Identity {
            name: format!("Maia {}", maia.elo),
            maia_elo: Some(maia.elo),
        };
        let human_time = maia.human_time && self.pace == Pace::Preferred;
        let Some(engine) = self.opponent.as_mut() else {
            return;
        };
        engine.set_option("HumanTime", if human_time { "true" } else { "false" });
        // Maia at its level.
        engine.set_option("SelfElo", &maia.elo.to_string());
        engine.set_option("OppoElo", &maia.opponent_elo.to_string());
    }

    /// The time of a machine, switched on during the player's turn or not.
    pub(crate) fn set_vintage_speed(&mut self, speed: VintageSpeed) {
        if !self.plays_vintage() {
            return;
        }
        let speed = match self.pace {
            Pace::Preferred => speed,
            Pace::Fastest => VintageSpeed::Fast,
        };
        if let Some(engine) = self.opponent.as_mut() {
            engine.set_option(femtochess_retro::follow::REAL_TIME, speed.option());
        }
    }

    /// The preferences' book, for an opponent that takes one.
    pub(crate) fn follow_book(&mut self, prefs: &Preferences, files: &FolderFiles) {
        if let Some(book) = self.book.as_mut() {
            book.follow(prefs.book.as_deref(), prefs.play_from_book(), files);
        }
    }

    /// A book is chosen on the screen or on the board: the preferences' plays from now on.
    pub(crate) fn book_chosen(&mut self) {
        if let Some(book) = self.book.as_mut() {
            book.unfix();
        }
    }

    // ---- What they say ----

    /// The next engine's answer that came.
    pub(crate) fn next_reply(&self) -> Option<Reply> {
        self.replies.receiver.try_recv().ok()
    }

    /// The next news of an analysis.
    pub(crate) fn next_info(&self) -> Option<Info> {
        self.infos.receiver.try_recv().ok()
    }

    pub(crate) fn next_policy(&self) -> Option<Policy> {
        self.policies.receiver.try_recv().ok()
    }

    /// Where an analysis tells its news.
    pub(crate) fn infos(&self) -> Sender<Info> {
        self.infos.sender.clone()
    }

    pub(crate) fn policies(&self) -> Sender<Policy> {
        self.policies.sender.clone()
    }

    /// A provisional engine that takes over after a failed build uses the player's book.
    pub(crate) fn follow_built(&mut self) {
        if let Some(built) = self.opponent.as_mut().and_then(EngineWorker::try_built) {
            match built {
                Ok(took) => {
                    // In the place of an engine that could not be built.
                    if let Some(engine) = &self.opponent
                        && engine.name() == Provisional::NAME
                    {
                        self.identity = Identity {
                            name: Provisional::NAME.to_string(),
                            maia_elo: None,
                        };
                        if let Some(book) = self.book.as_mut() {
                            book.serve();
                        }
                    }
                    info!("engine: {} built in {took:.1?}", self.name());
                }
                Err(e) => warn!("engine: {e}"),
            }
        }
        // The opponent in memory, for the log of an engine built beside it.
        let beside = match self.opponent {
            Some(_) => self.identity.name.as_str(),
            None => "no opponent (put away)",
        };
        for (what, worker) in [
            (
                "analysis: Gaia",
                self.analyst.as_mut().map(|a| &mut a.worker),
            ),
            ("tutor: its Maia", self.tutors_maia.as_mut()),
        ] {
            match worker.and_then(EngineWorker::try_built) {
                Some(Ok(took)) => info!("{what} built in {took:.1?}, beside {beside}"),
                Some(Err(e)) => warn!("{what}: {e}"),
                None => {}
            }
        }
    }

    /// In Gaia's place, a computer's engine and the device's own take turns as the computer
    /// answers or not: the screen names the one that plays.
    pub(crate) fn show_who_answers(&mut self, engine: String) {
        let shared = self.plays_strong() && self.engines.computer.is_some();
        if shared && engine != self.identity.name {
            info!("engine: {engine} plays, in {}'s place", self.name());
            self.identity.name = engine;
        }
    }
}

/// A failed or unfinished worker cannot take another role. A remote engine
/// and a provisional replacement must go through opponent selection again.
fn local_gaia(worker: &EngineWorker) -> bool {
    !worker.is_building() && worker.name() == femtochess_ui_model::text::GAIA
}

/// Stops what an engine does, before it changes its role: nobody waits for it any more.
fn idle(worker: &mut Option<EngineWorker>) {
    if let Some(worker) = worker {
        worker.cancel();
    }
}

/// Puts an engine away, its memory given back before this returns.
fn close(worker: &mut Option<EngineWorker>) {
    if let Some(worker) = worker.take() {
        worker.close();
    }
}

/// An engine on its own thread, started by the board: a big one built there (Gaia on its own
/// thread, [`femtochess_platform::ThreadClass::Gaia`]), a small one built before.
fn launch(
    threads: &dyn Threads,
    ready: Ready,
    replies: Sender<Reply>,
) -> std::io::Result<EngineWorker> {
    match ready {
        Ready::Built(engine) => EngineWorker::spawn_on(engine, replies, |run| {
            threads.spawn(ThreadClass::Engine, run)
        }),
        Ready::Make { thread, make } => {
            EngineWorker::build_on(make, replies, |run| threads.spawn(thread, run))
        }
    }
}
