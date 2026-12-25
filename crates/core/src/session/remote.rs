//! An online game: the moves, the clocks and the end come from the server.

use std::time::Duration;

use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

use super::play::{Kind, Play};
use super::{Announcement, Effect, Note, Phase, Session};
use crate::clock::{Cadence, TimeControl};
use crate::game::{Game, GameEnd};

impl Session {
    /// Starts an online game from `start` and the moves already played (a game resumed): the
    /// human plays `human`. The board is read in the orientation closest to the position, and
    /// must match it before moves count.
    pub fn start_remote(
        &mut self,
        start: Chess,
        moves: &[UciMove],
        human: Color,
        control: TimeControl,
        now: Duration,
    ) -> Vec<Effect> {
        let mut game = Game::from_position(start);
        for uci in moves {
            match uci.to_move(game.current()) {
                Ok(m) => {
                    game.play(m);
                }
                Err(_) => break,
            }
        }
        self.orientation = self.closest_orientation(game.current().board(), human);
        self.actual = self.board_seen(self.orientation);
        let mut effects = self.begin(Play {
            sync: true,
            ..Play::new(Kind::Remote, game, human, Cadence::Game(control))
        });
        self.set_note(Note::NewGame, now);
        self.announce(Announcement::NewGame);
        effects.extend(self.continue_play(now));
        effects.extend(self.recheck(now));
        self.flush(effects)
    }

    /// An online game: the server's moves since the start. The opponent's new move is to be
    /// played on the board; the player's move not yet acknowledged is waited for; any other
    /// history (a takeback, a refused move) replaces the game's, and the board must follow.
    pub fn on_remote_moves(&mut self, moves: &[UciMove], now: Duration) -> Vec<Effect> {
        if !self.play.online() {
            return Vec::new();
        }
        let mut position = self.play.game.positions()[0].clone();
        let mut server = Vec::with_capacity(moves.len());
        for uci in moves {
            let Ok(m) = uci.to_move(&position) else {
                return Vec::new();
            };
            position.play_unchecked(m);
            server.push(m);
        }
        let local = self.play.game.moves();
        // The player's last move, sent but not yet in the server's history.
        let in_flight = local.len() == server.len() + 1
            && local.starts_with(&server)
            && self.play.game.positions()[server.len()].turn() == self.play.human;
        let effects = if server == local || in_flight {
            Vec::new()
        } else if server.len() == local.len() + 1 && server.starts_with(local) {
            let m = server[local.len()];
            match self.play.phase {
                Phase::EngineThinking => self.opponent_moved(m, now),
                _ => Vec::new(),
            }
        } else {
            let start = self.play.game.positions()[0].clone();
            self.play.game = Game::from_position(start);
            for m in server {
                self.play.game.play(m);
            }
            self.play.mismatch = None;
            self.play.sync = true;
            let mut effects = self.continue_play(now);
            effects.extend(self.recheck(now));
            effects
        };
        self.flush(effects)
    }

    pub(super) fn opponent_moved(&mut self, m: Move, now: Duration) -> Vec<Effect> {
        // The player's time runs from the opponent's move, as on the server.
        self.play.clock.start(self.play.human, now);
        self.play.phase = Phase::EngineMoveToPlay(m);
        let chosen = self.describe(m, true);
        self.announce(Announcement::EngineMove(chosen));
        self.recheck(now)
    }

    /// An online game: the server's clocks.
    pub fn on_remote_clock(&mut self, white: Duration, black: Duration, now: Duration) {
        if self.play.remote() {
            self.play.clock.set(white, black, now);
        }
    }

    /// An online game: the server ended it.
    pub fn on_remote_end(&mut self, end: GameEnd, now: Duration) -> Vec<Effect> {
        if !self.play.online() {
            return Vec::new();
        }
        let effects = self.game_over(end, now);
        self.flush(effects)
    }
}
