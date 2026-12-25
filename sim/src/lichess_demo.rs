//! `--lichess-demo DIR`: plays a short casual game against the Lichess AI (level 1, White) on
//! the emulated board, with the account signed in on this PC, then resigns; saves each screen
//! as a PPM image and quits. An end-to-end check of online play without a real board.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_core::board::codes_from_board;
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Move, Position};
use femtochess_eboard_proto::BoardEmulator;
use slint::ComponentHandle;

use crate::demo::snapshot;
use crate::links::lock;
use femtochess_ui::{
    AiTouches, DeviceWindow, GameTouches, HomeTouches, LobbyTouches, NewGameTouches, ScreenId,
};

/// Our moves, in this order when legal.
const OPENING: [&str; 8] = [
    "e2e4", "g1f3", "f1c4", "b1c3", "d2d3", "e1g1", "c1g5", "h2h3",
];

/// Moves played before resigning.
const MOVES: usize = 4;

/// Longest wait for any step.
const PATIENCE: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Start,
    Lobby,
    Ai,
    Challenge,
    Waiting,
    Playing,
    Resigning,
    Resigned,
}

#[derive(Debug)]
pub(crate) struct LichessDemo {
    dir: PathBuf,
    board: Arc<Mutex<BoardEmulator>>,
    step: Step,
    since: Duration,
    played: usize,
    /// The opponent's move last captured.
    shown: Option<Move>,
}

impl LichessDemo {
    pub(crate) fn new(dir: PathBuf, board: Arc<Mutex<BoardEmulator>>) -> LichessDemo {
        LichessDemo {
            dir,
            board,
            step: Step::Start,
            since: Duration::ZERO,
            played: 0,
            shown: None,
        }
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }

    fn to(&mut self, step: Step, now: Duration) {
        self.step = step;
        self.since = now;
    }

    /// Advances the script; returns `false` once it is over.
    pub(crate) fn advance(
        &mut self,
        session: &Session,
        now: Duration,
        device: &DeviceWindow,
    ) -> bool {
        let waited = now.saturating_sub(self.since);
        if waited > PATIENCE {
            eprintln!("Lichess demo: stuck at {:?}", self.step);
            self.save(
                device,
                &format!("29-lichess-stuck-{:?}", self.step).to_lowercase(),
            );
            return false;
        }
        let weak = device.as_weak();
        match self.step {
            // Time for the saved sign-in to be checked.
            Step::Start if waited > Duration::from_secs(4) => {
                let _ = weak.upgrade_in_event_loop(|d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_open_lichess();
                });
                self.to(Step::Lobby, now);
            }
            Step::Lobby if waited > Duration::from_secs(1) => match device.get_screen() {
                ScreenId::Lobby => {
                    self.save(device, "20-lichess-lobby");
                    let _ = weak.upgrade_in_event_loop(|d| {
                        d.global::<LobbyTouches>().invoke_open_ai();
                        d.global::<AiTouches>().invoke_pick_level(1);
                        d.global::<AiTouches>().invoke_pick_color(0);
                    });
                    self.to(Step::Ai, now);
                }
                ScreenId::Lichess => {
                    eprintln!("Lichess demo: not signed in on this PC");
                    self.save(device, "20-lichess-signed-out");
                    return false;
                }
                _ => {}
            },
            Step::Ai
                if device.get_screen() == ScreenId::Ai && waited > Duration::from_millis(500) =>
            {
                self.save(device, "21-lichess-ai");
                let _ = weak.upgrade_in_event_loop(|d| d.global::<AiTouches>().invoke_start());
                self.to(Step::Challenge, now);
            }
            Step::Challenge if device.get_screen() == ScreenId::Seeking => {
                self.save(device, "22-lichess-starting");
                self.to(Step::Waiting, now);
            }
            Step::Challenge | Step::Waiting
                if session.remote()
                    && session.phase() == Phase::HumanToMove
                    && session.corrections().is_none()
                    && waited > Duration::from_secs(1) =>
            {
                self.save(device, "23-lichess-game");
                self.to(Step::Playing, now);
            }
            Step::Playing => match session.phase() {
                Phase::HumanToMove if waited > Duration::from_millis(1500) => {
                    if self.played >= MOVES {
                        let _ = weak.upgrade_in_event_loop(|d| {
                            d.global::<GameTouches>().invoke_pick_action(1);
                        });
                        self.to(Step::Resigning, now);
                    } else {
                        self.play_ours(session);
                        self.played += 1;
                        self.since = now;
                    }
                }
                Phase::EngineMoveToPlay(m) if waited > Duration::from_millis(800) => {
                    if self.shown.is_none() {
                        self.save(device, "24-lichess-opponent-move");
                    }
                    self.shown = Some(m);
                    let codes = codes_from_board(&session.expected_board(), session.orientation());
                    lock(&self.board).set_all(&codes);
                    self.since = now;
                }
                Phase::Over(_) => {
                    self.save(device, "26-lichess-over");
                    return false;
                }
                _ => {}
            },
            Step::Resigning if waited > Duration::from_secs(1) => {
                self.save(device, "25-lichess-resign");
                let _ =
                    weak.upgrade_in_event_loop(|d| d.global::<GameTouches>().invoke_pick_action(1));
                self.to(Step::Resigned, now);
            }
            Step::Resigned
                if matches!(session.phase(), Phase::Over(_))
                    && waited > Duration::from_millis(1500) =>
            {
                self.save(device, "26-lichess-over");
                return false;
            }
            _ => {}
        }
        true
    }

    /// Plays our next move on the emulated board.
    fn play_ours(&self, session: &Session) {
        let position = session.game().current();
        let legal = position.legal_moves();
        let chosen = OPENING
            .iter()
            .find_map(|uci| uci.parse::<UciMove>().ok()?.to_move(position).ok())
            .or_else(|| legal.first().copied());
        let Some(m) = chosen else {
            return;
        };
        eprintln!("Lichess demo: playing {}", UciMove::from_standard(m));
        let mut after = position.clone();
        after.play_unchecked(m);
        let codes = codes_from_board(after.board(), session.orientation());
        lock(&self.board).set_all(&codes);
    }
}
