//! What the game asks of its engines: the opponent's moves, Gaia's analyses and hints.

use std::time::Duration;

use femtochess_core::preferences::{Preferences, TutorLevel};
use femtochess_core::session::{Failure, SearchLimits};
use femtochess_core::shakmaty::{Chess, Color};
use femtochess_engines::Limits;
use femtochess_ui_model::{EngineNews, HostEvent};
use log::info;

use crate::App;
use crate::engines::{OpponentSpec, engine_limits};
use crate::request::{EngineWorker, Info, RequestId};
use crate::roster::{MaiaSettings, Role};

/// How long Gaia thinks over a hint.
const HINT_TIME: Duration = Duration::from_millis(1500);

/// Until it is stopped.
fn endless() -> Limits {
    Limits {
        infinite: true,
        ..Limits::default()
    }
}

impl App {
    /// The opponent of the preferences, its level and its book.
    pub(super) fn apply_opponent(&mut self, prefs: &Preferences) {
        let new_computer = self.follow_computer(prefs);
        let plays = self.roster.engines().plays(prefs.opponent);
        let wanted = OpponentSpec::of(prefs, plays);
        let before = self.roster.spec().clone();
        let unanswered = self.roster.play(
            wanted,
            new_computer,
            prefs.elo,
            prefs.tutor != TutorLevel::Off,
        );
        self.roster.follow_book(prefs, self.records.files());
        self.roster.set_vintage_speed(prefs.vintage_speed);
        self.apply_maia();
        // Replaced while the game waited for its move (the computer it ran on is gone): the new
        // one is asked.
        let now = self.now();
        if let Some(RequestId::Session(id)) = unanswered {
            self.session.on_engine_failed(id, Failure::NoAnswer, now);
        }
        if *self.roster.spec() != before {
            self.session.on_engine_replaced();
        }
        if unanswered.is_some() || *self.roster.spec() != before {
            let effects = self.session.ask_again(now);
            self.run(effects);
        }
    }

    /// The computer that the preferences chose for Gaia's place: whether it is another, or none
    /// where there was one, so that Gaia's place is to be built again. Without the network, or
    /// without the token of its pairing, it stays in the preferences, unused.
    fn follow_computer(&mut self, prefs: &Preferences) -> bool {
        let chosen = prefs.computer.as_ref().filter(|_| self.has_network());
        let current = self.roster.engines().computer.as_ref();
        if chosen.map(|(id, _)| id) == current.map(|c| &c.id) {
            return false;
        }
        let there_was = current.is_some();
        let computer = chosen.and_then(|_| self.services.computer(prefs));
        let changes = there_was || computer.is_some();
        if changes {
            self.roster.set_computer(computer);
        }
        changes
    }

    /// The network, for the computers of the network: Wi-Fi, and its services started.
    fn has_network(&self) -> bool {
        self.capabilities.wifi && self.roster.engines().remote.is_some()
    }

    /// Maia's options, when it is the opponent.
    pub(super) fn apply_maia(&mut self) {
        self.roster.set_maia(self.maia_settings());
    }

    pub(super) fn maia_settings(&self) -> MaiaSettings {
        let prefs = self.ui.preferences();
        MaiaSettings {
            elo: prefs.elo,
            human_time: prefs.human_time,
            // Its opponent at the player's rating, or Maia's level when it is unknown (as the
            // reference's `Elo` option).
            opponent_elo: self.ui.player_rating().elo,
        }
    }

    /// Gaia for the analysis and the hints.
    fn analyst(&mut self) -> Option<&mut EngineWorker> {
        let elo = self.ui.preferences().elo;
        self.roster.worker(Role::Analyst, elo)
    }

    /// The opponent is to move.
    pub(super) fn search(
        &mut self,
        id: u64,
        position: Chess,
        history: Vec<Chess>,
        limits: SearchLimits,
    ) {
        // The opponent judging for the tutor: its search tells it the score after the player's
        // move.
        let heard = self.ui.tutor_hears_opponent(&self.session);
        if heard {
            let ply = self.session.game().ply_count();
            self.tutor.hear(id, ply, position.clone());
        }
        self.answers.wait(self.now());
        let infos = self.roster.infos();
        let maia = self.maia_settings();
        let request = RequestId::Session(id);
        let Some(engine) = self.roster.opponent(maia) else {
            // No thread for it now: the game waits, and it is tried again.
            let now = self.now();
            if self.session.on_engine_failed(id, Failure::NoAnswer, now) {
                self.answers.failed(now);
            }
            return;
        };
        let limits = engine_limits(limits);
        if heard {
            engine.search_reporting(request, position, history, limits, infos);
        } else {
            engine.search(request, position, history, limits);
        }
    }

    /// The opponent takes up a game that it did not play so far. A vintage machine goes through
    /// it; the others need no more than the position they search.
    pub(super) fn opponent_takes_up(
        &mut self,
        id: u64,
        history: Vec<Chess>,
        engine: Color,
        limits: SearchLimits,
    ) {
        let now = self.now();
        if self.roster.plays_vintage() {
            self.answers.hurry(now);
            let maia = self.maia_settings();
            if let Some(machine) = self.roster.opponent(maia) {
                let request = RequestId::Session(id);
                machine.take_up(request, history, engine, engine_limits(limits));
            } else if self.session.on_engine_failed(id, Failure::NoAnswer, now) {
                self.answers.failed(now);
            }
            return;
        }
        let effects = self.session.on_game_taken_up(id, now);
        self.run(effects);
    }

    /// The opponent is to play now: what it found so far.
    pub(super) fn hurry_opponent(&mut self) {
        if let Some(engine) = self.roster.current(Role::Opponent) {
            info!("game: the engine is to play now");
            engine.move_now();
            self.answers.hurry(self.now());
        }
    }

    pub(super) fn cancel_search(&mut self) {
        if let Some(engine) = self.roster.current_mut(Role::Opponent) {
            engine.cancel();
        }
    }

    /// Gaia watches the game.
    pub(super) fn analyze(&mut self, id: u64, position: Chess, history: Vec<Chess>) {
        // Lichess too: its tablebase, its players, its cloud.
        self.tell(HostEvent::Engine(EngineNews::Analysing { id }));
        let infos = self.roster.infos();
        if let Some(gaia) = self.analyst() {
            gaia.analyze(
                RequestId::Session(id),
                position,
                history,
                endless(),
                3,
                infos,
            );
        }
    }

    pub(super) fn stop_analysis(&mut self) {
        if let Some(gaia) = self.roster.current_mut(Role::Analyst) {
            gaia.cancel();
        }
        // Gaia no longer watching: Maia, put away for it, comes back while the player moves.
        if !self.session.watching() {
            self.roster.bring_back(self.maia_settings());
        }
    }

    /// Gaia thinking on the player's time: its next search finds its table full. The other
    /// engines do not keep what they found.
    pub(super) fn ponder(&mut self, id: u64, position: Chess, history: Vec<Chess>) {
        // The tutor's analysis on the opponent is its thinking on the player's time.
        let tutor = self.ui.tutor_hears_opponent(&self.session);
        if self.roster.plays_strong()
            && !tutor
            && let Some(engine) = self.roster.current_mut(Role::Opponent)
        {
            engine.search(RequestId::Session(id), position, history, endless());
        }
    }

    pub(super) fn hint(&mut self, id: u64, position: Chess, history: Vec<Chess>) {
        if let Some(gaia) = self.analyst() {
            let limits = Limits {
                movetime: Some(HINT_TIME),
                ..Limits::default()
            };
            gaia.search(RequestId::Session(id), position, history, limits);
            self.answers.hint = Some(id);
        }
    }

    /// Gaia searches a hint: not one overtaken by a move or by another request, whose answer never
    /// comes.
    pub(super) fn hinting(&self) -> bool {
        let hint = self.answers.hint.map(RequestId::Session);
        hint.is_some_and(|id| self.roster.has(Role::Analyst, id))
    }

    /// What the engines found and answered since the last tick.
    pub(super) fn follow_engines(&mut self) {
        self.roster.follow_built();
        // A book change deferred while the worker was reading the file gets another turn.
        self.roster
            .follow_book(self.ui.preferences(), self.records.files());
        while let Some(info) = self.roster.next_info() {
            // The tutor's (an opponent's search it hears too), or the session's analysis.
            if let Some(Info { id, analysis }) = self.tutor_info(info)
                && let RequestId::Session(id) = id
            {
                self.tell(HostEvent::Engine(EngineNews::Analysis { id, analysis }));
            }
        }
        while let Some(policy) = self.roster.next_policy() {
            self.tutor_policy(policy);
        }
        self.follow_replies();
        let now = self.now();
        if self.answers.asks_again(now) {
            let effects = self.session.ask_again(now);
            self.run(effects);
        }
    }
}
