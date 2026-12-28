//! The live game and the player's progress, as a browser is told them.

use femtochess_core::pgn;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Color, EnPassantMode, fen::Fen};
use femtochess_web::api::{self, Side, State};

use crate::App;

/// How many of the last games' ratings are told.
const HISTORY: usize = 10;

fn side(color: Color) -> Side {
    match color {
        Color::White => Side::White,
        Color::Black => Side::Black,
    }
}

impl App {
    pub(super) fn web_state(&self, spectator: bool) -> State {
        let s = &self.session;
        let g = s.game();
        let now = self.now();
        let remaining = |c| s.clock().remaining(c, now).as_millis() as u64;
        let mut state = State {
            theme: self.ui.preferences().web_theme.key(),
            id: s.game_id(),
            ply: g.ply_count(),
            fen: Fen::from_position(g.current(), EnPassantMode::Always).to_string(),
            clock: [remaining(Color::White), remaining(Color::Black)],
            running: s.clock().running().map(side),
            timed: s.clock().timed(),
            phase: match s.phase() {
                Phase::WaitingForStart => api::Phase::Waiting,
                Phase::HumanToMove => api::Phase::Turn,
                Phase::EngineThinking => api::Phase::Thinking,
                Phase::EngineMoveToPlay(_) => api::Phase::Move,
                Phase::Replayed | Phase::Over(_) => api::Phase::End,
            },
            paused: s.suspended(),
            opening: self
                .ui
                .opening(s)
                .map(|o| format!("{} · {}", o.eco, o.name)),
            last: g.last_san().map(|san| san.to_string()),
            opponent: if s.browser_opponent() || s.two_players() {
                self.invited_name()
            } else {
                self.opponent().to_string()
            },
            human: side(s.human()),
            online: s.remote(),
            guest: spectator,
            lesson: None,
            invited: s.browser_opponent().then(|| s.browser_turn()),
            keyboard: None,
            broadcast: None,
            panel: None,
            player_name: if spectator || s.remote() {
                None
            } else {
                self.ui
                    .local_players()
                    .map(|list| list.name(list.active).unwrap_or("Guest").to_owned())
            },
            player: if spectator || s.remote() {
                None
            } else {
                self.player_tag()
            },
            result: match s.phase() {
                Phase::Over(end) => pgn::result(Some(end)),
                _ => "*",
            },
            highlight: g.moves().last().map(|m| {
                (
                    m.from().map(|square| square.to_string()),
                    m.to().to_string(),
                )
            }),
            switch_sides: None,
            move_now: None,
            connected: None,
            calibration: None,
            actual: None,
            occupied: None,
            expected: None,
            pending: None,
            lines: None,
            review_ready: None,
            practice_ready: None,
        };
        if !spectator {
            self.add_players_state(&mut state);
        }
        state
    }

    /// What only the paired browser is told.
    fn add_players_state(&self, state: &mut State) {
        let s = &self.session;
        state.keyboard = self.keyboard_available().then(|| self.keyboard_active());
        state.panel = Some(self.panel.active() || self.can_open_panel());
        state.broadcast = self.ui.broadcast_status(s).map(|status| {
            use femtochess_ui_model::BroadcastStatus;
            match status {
                BroadcastStatus::Available => api::Broadcast::Available,
                BroadcastStatus::Confirm => api::Broadcast::Confirm,
                BroadcastStatus::Starting => api::Broadcast::Starting,
                BroadcastStatus::Live(url) => api::Broadcast::Live(url),
                BroadcastStatus::Failed => api::Broadcast::Failed,
            }
        });
        state.switch_sides = Some(self.ui.switches_sides() && s.can_switch_sides());
        state.move_now = Some(self.ui.moves_now() && s.can_move_now());
        state.connected = Some(self.board.occupancy().is_some() || !s.board_lost());
        if matches!(self.board.status(), femtochess_ui_model::LinkStatus::Connected(id)
            if id == femtochess_eboard_proto::certabo::LEARNING)
        {
            state.calibration = Some(api::Calibration::Certabo);
        }
        if let Some(fields) = self.board.occupancy() {
            // Such a board always has White at its bottom, a8 through h1.
            let taken = fields.iter().map(|&taken| if taken { '1' } else { '0' });
            state.occupied = Some(taken.collect());
        } else if !s.board_lost() {
            state.actual = s.actual_board().map(ToString::to_string);
        }
        state.expected = Some(s.expected_board().to_string());
        if self.keyboard_active() {
            state.connected = Some(true);
            state.occupied = None;
            state.calibration = None;
        }
        if let Phase::EngineMoveToPlay(m) = s.phase() {
            let position = s.game().current().clone();
            state.pending = Some(SanPlus::from_move(position, m).to_string());
        }
        if !s.remote() && !s.browser_opponent() {
            state.lines = Some(self.ui.engine_lines(s));
            state.review_ready = Some(self.review_ready());
            state.practice_ready = Some(self.practice_ready());
        }
    }

    pub(super) fn web_progress(&self) -> api::Progress {
        let e = self.ui.estimate();
        // The estimate keeps newest-first changes between rounded ratings.
        let mut elo = i64::from(e.elo().unwrap_or_default());
        let mut history: Vec<_> = e
            .last
            .iter()
            .take(HISTORY)
            .map(|game| {
                let after = elo;
                elo -= i64::from(game.change);
                after
            })
            .collect();
        history.reverse();
        let puzzles = self.ui.puzzle_progress().map(|p| api::PuzzleProgress {
            elo: p.rating.rating.round() as u32,
            solved: p.solved,
            failed: p.failed,
            streak: p.streak,
            history: p.history.clone(),
        });
        api::Progress {
            elo: e.elo(),
            games: e.games,
            provisional: e.provisional(),
            history,
            puzzles,
        }
    }
}
