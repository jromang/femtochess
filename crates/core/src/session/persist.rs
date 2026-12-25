//! What a power cut must not lose, and the game it interrupted.

use std::time::Duration;

use shakmaty::{ByColor, Chess, Color, Position};

use super::{Announcement, Effect, Kept, Note, Phase, Session, facing};
use crate::clock::ChessClock;
use crate::interrupted::Interrupted;

impl Session {
    /// Offers a game a power cut interrupted ([`crate::interrupted`]), before the board is
    /// read: its first snapshot takes it up if the board shows it; otherwise the player chooses,
    /// [`Session::resume_interrupted`] or [`Session::forget_interrupted`], and no game starts
    /// meanwhile. Only before a game.
    pub fn offer_interrupted(&mut self, game: Interrupted) {
        if self.phase == Phase::WaitingForStart {
            self.orientation = game.orientation;
            self.pending = Some(game);
        }
    }

    /// The interrupted game offered, while the player has not chosen.
    pub fn interrupted_offer(&self) -> Option<&Interrupted> {
        self.pending.as_ref()
    }

    /// Takes up the interrupted game offered, whatever the board shows: its corrections show at
    /// once, and the clock waits until the board is right.
    pub fn resume_interrupted(&mut self, now: Duration) -> Vec<Effect> {
        let Some(kept) = self.pending.take() else {
            return Vec::new();
        };
        let mut effects = self.take_up(kept, now);
        // The board must show the game before anything on it counts: an earlier position is
        // not a takeback here.
        self.sync = true;
        effects.extend(self.recheck(now));
        self.wrong_at_once(now);
        self.flush(effects)
    }

    /// Leaves the interrupted game offered: it is no longer kept, and the board is read as
    /// usual (the starting position starts a game).
    pub fn forget_interrupted(&mut self, now: Duration) -> Vec<Effect> {
        let mut effects = self.leave_interrupted();
        if effects.is_empty() {
            return effects;
        }
        if let Some(codes) = self.codes {
            effects.extend(self.board_changed(&codes, now));
        }
        self.flush(effects)
    }

    /// The interrupted game offered is left (another game starts, or the player chose so): it
    /// is no longer kept.
    pub(super) fn leave_interrupted(&mut self) -> Vec<Effect> {
        if self.pending.take().is_none() {
            return Vec::new();
        }
        self.kept = None;
        vec![Effect::Persist(None)]
    }

    /// The interrupted game's state put back: its moves, sides, time control, mode and clocks;
    /// the engine's move still to be made, or the side to move's turn.
    pub(super) fn take_up(&mut self, kept: Interrupted, now: Duration) -> Vec<Effect> {
        let mut effects = self.cancel_search();
        effects.extend(self.stop_analysis());
        self.remote = false;
        self.forget_record();
        self.game_id += 1;
        self.game = kept.game;
        self.human = kept.human;
        self.orientation = kept.orientation;
        self.turned = kept.human != facing(kept.orientation);
        self.switches.clear();
        self.aids = kept.aids;
        self.cadence = kept.cadence;
        self.settings.cadence = kept.cadence;
        self.settings.mode = kept.mode;
        self.clock = ChessClock::for_cadence(kept.cadence);
        self.clock.restore(kept.time, kept.moves);
        self.mismatch = None;
        self.paused = None;
        self.sync = false;
        self.command = None;
        self.set_note(Note::GameResumed, now);
        self.announce(Announcement::GameResumed);
        match kept.engine_move {
            Some(m) if !self.watching() && self.game.current().is_legal(m) => {
                self.phase = Phase::EngineMoveToPlay(m);
            }
            _ => effects.extend(self.continue_play(now)),
        }
        effects
    }

    /// The game in progress as a power cut must not lose it; `None` without one (no move yet,
    /// over, online).
    pub fn interrupted(&self) -> Option<Interrupted> {
        self.kept_key()?;
        Some(Interrupted {
            game: self.game.clone(),
            human: self.human,
            orientation: self.orientation,
            cadence: self.cadence,
            mode: self.settings.mode,
            time: ByColor {
                white: self.clock.banked(Color::White),
                black: self.clock.banked(Color::Black),
            },
            moves: ByColor {
                white: self.clock.moves_made(Color::White),
                black: self.clock.moves_made(Color::Black),
            },
            engine_move: match self.phase {
                Phase::EngineMoveToPlay(m) => Some(m),
                _ => None,
            },
            aids: self.aids,
        })
    }

    pub(super) fn kept_key(&self) -> Option<Kept> {
        let playing = matches!(
            self.phase,
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        );
        let started = self.game.ply_count() > 0 || self.game.positions()[0] != Chess::default();
        (playing && started && !self.remote && !self.replaying()).then(|| {
            (
                self.game_id,
                self.game.ply_count(),
                self.game.moves().last().copied(),
                self.phase,
                self.settings.mode,
                self.human,
            )
        })
    }
}
