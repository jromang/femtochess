//! A recorded game: replayed on the board, analysed, or taken over.

use std::time::Duration;

use shakmaty::Color;

use super::{Announcement, Effect, Phase, Session, facing};
use crate::commands::Mode;
use crate::game::Game;

impl Session {
    /// Replays `game`, a recorded one, on the board from its position after `plies` moves: each
    /// move, of both sides, is shown to be played on the board as the engine's are, without a
    /// clock, up to the last ([`Phase::Replayed`]). The board must show the position first; taking
    /// moves back on it goes back in the game. The pieces are read from the side closest to the
    /// position, else `human`'s. Nothing is saved. Not during an online game.
    pub fn start_replay(
        &mut self,
        game: &Game,
        plies: usize,
        human: Color,
        now: Duration,
    ) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.load(game, plies, human, now);
        self.replay = Some(game.moves().to_vec());
        self.sync = true;
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// Whether a recorded game is replayed on the board.
    pub fn replaying(&self) -> bool {
        self.replay.is_some()
    }

    /// How many of the game's first moves come from a recorded game taken over or analysed.
    pub fn recorded_plies(&self) -> usize {
        self.loaded.len()
    }

    /// The player takes over the game being replayed, from its position: they play the side
    /// facing them, the engine the other one, on new clocks, in `mode`. A new game, its first
    /// moves the recorded one's; saved once a move is played.
    pub fn take_over(&mut self, mode: Mode, now: Duration) -> Vec<Effect> {
        if !self.replaying() || self.game.end().is_some() {
            return Vec::new();
        }
        let game = self.game.clone();
        let orientation = self.orientation;
        self.play_on(&game, facing(orientation), orientation, mode, now)
    }

    /// Analyses `game`, a recorded one, from its position after `plies` moves: at once, whatever
    /// the board shows, which is followed from when it shows the position. Not during an online
    /// game.
    pub fn analyse_from(
        &mut self,
        game: &Game,
        plies: usize,
        human: Color,
        now: Duration,
    ) -> Vec<Effect> {
        if self.remote && !matches!(self.phase, Phase::Over(_)) {
            return Vec::new();
        }
        let mut effects = self.load(game, plies, human, now);
        self.settings.mode = Mode::Analysis;
        self.off_board = true;
        self.sync = true;
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// The next move of the game replayed, said once the board shows the position before it.
    pub(super) fn announce_replayed(&mut self) {
        if self.replaying()
            && !self.sync
            && let Phase::EngineMoveToPlay(m) = self.phase
        {
            let next = self.describe(m, true);
            self.announce(Announcement::EngineMove(next));
        }
    }

    /// The game is no longer, or not, one from a recorded game.
    pub(super) fn forget_record(&mut self) {
        self.replay = None;
        self.loaded.clear();
        self.off_board = false;
    }
}
