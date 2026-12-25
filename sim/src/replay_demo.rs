//! `--replay-demo DIR`: the recorded games (#91), on a card of its own in `DIR/card`, where the
//! run writes its games (the engines and the books are the `--sd` card's). The script is the
//! board's reader: it shows the pieces.
//!
//! - Home with its Games tile, the games the board saved, one of them stepped through on the
//!   screen (its arrow held, let go, touched) to a mistake with the tutor's comment;
//! - replayed on the board from there: the position to set up, the next move, a wrong one, then
//!   back on the screen where the board was;
//! - analysed from there, when the card has Gaia's network, and Home;
//! - the PGN files, a file's games, and one replayed on the board to its mate;
//! - a game taken over: the opponent plays on.
//!
//! Saves each screen as a PPM image and quits; a step that never sees what it waits for stops
//! the run.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::game::Game;
use femtochess_core::reader::{BoardEvent, BoardRequest};
use femtochess_core::record::Record;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Board, Position, Square};
use femtochess_ui::{
    AnalysisTouches, DeviceWindow, GamesTouches, HomeTouches, ReplayTouches, ScreenId,
};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);

/// The screens waited for.
const GAME: ScreenId = ScreenId::Game;
const ANALYSIS: ScreenId = ScreenId::Analysis;
const HOME: ScreenId = ScreenId::Home;
const GAMES: ScreenId = ScreenId::Games;
const REPLAY: ScreenId = ScreenId::Replay;

const TITLE: &str = "Chessnut Air";
/// The mistake of [`PLAYED`]: 5. Nxe5.
const MISTAKE: usize = 9;

/// A game the board saved, with the tutor's comments.
const PLAYED: &str = r#"[White "Player"]
[Black "Maia 1500"]
[Result "0-1"]
[Date "2026.12.23"]
[ECO "C78"]
[Opening "Ruy Lopez: Morphy Defense"]

1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. Nxe5 $2 { +0.2 → −2.3. Better: O-O (+0.3). 0.1% of
players at 1500 play it. } ( 5. O-O Be7 ) 5... Nxe5 6. d4 Ng6 7. O-O Be7 8. f4 O-O 9. e5 Ne8
10. Nc3 d6 0-1
"#;
/// The Opera Game (Paris, 1858).
const OPERA: &str = r#"[Event "Paris"]
[White "Paul Morphy"]
[Black "Duke Karl / Count Isouard"]
[Date "1858.??.??"]
[Result "1-0"]

1. e4 e5 2. Nf3 d6 3. d4 Bg4 4. dxe5 Bxf3 5. Qxf3 dxe5 6. Bc4 Nf6 7. Qb3 Qe7 8. Nc3 c6 9. Bg5 b5
10. Nxb5 cxb5 11. Bxb5+ Nbd7 12. O-O-O Rd8 13. Rxd7 Rxd7 14. Rd1 Qe6 15. Bxd7+ Nxd7
16. Qb8+ Nxb8 17. Rd8# 1-0
"#;

/// Writes the run's card in `dir`: its games, and the engines and books of the card `sd`.
pub(crate) fn prepare(dir: &Path, sd: &Path) -> std::io::Result<PathBuf> {
    let card = dir.join("card");
    let games = card.join("games");
    std::fs::create_dir_all(&games)?;
    std::fs::write(games.join("2026-12-23-101500.pgn"), PLAYED)?;
    for (name, white, black, result, date, opening) in [
        (
            "2026-12-22-203000",
            "Super Expert C 3.6",
            "Player",
            "1/2-1/2",
            "2026.12.22",
            "Sicilian Defense",
        ),
        (
            "2026-12-20-180000",
            "Player",
            "Gaia",
            "0-1",
            "2026.12.20",
            "Queen's Gambit Declined",
        ),
        (
            "2026-12-19-091000",
            "Player",
            "Maia 1400",
            "1-0",
            "2026.12.19",
            "Italian Game",
        ),
        (
            "game-0001",
            "Player",
            "Maia 1300",
            "*",
            "????.??.??",
            "King's Pawn Game",
        ),
    ] {
        let pgn = format!(
            "[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n[Date \"{date}\"]\n\
             [Opening \"{opening}\"]\n\n1. e4 {result}\n"
        );
        std::fs::write(games.join(format!("{name}.pgn")), pgn)?;
    }
    std::fs::write(games.join("Classics.pgn"), format!("{OPERA}\n{PLAYED}"))?;
    std::fs::write(games.join("Opera Game.pgn"), OPERA)?;
    std::fs::write(games.join("Notes.pgn"), "[FEN \"not a position\"]\n\n*\n")?;
    #[cfg(unix)]
    for folder in ["engines", "books"] {
        let (from, to) = (sd.join(folder), card.join(folder));
        if from.is_dir() && !to.exists() {
            std::os::unix::fs::symlink(from.canonicalize()?, to)?;
        }
    }
    #[cfg(not(unix))]
    let _ = sd;
    Ok(card)
}

#[derive(Debug)]
pub(crate) struct ReplayDemo {
    dir: PathBuf,
    board: Sender<BoardEvent>,
    _requests: Receiver<BoardRequest>,
    played: Game,
    opera: Game,
    /// The moves of the Opera Game shown on the board.
    ply: usize,
    step: u32,
    since: Duration,
}

impl ReplayDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Sender<BoardEvent>,
        requests: Receiver<BoardRequest>,
    ) -> ReplayDemo {
        let game = |pgn: &str| Record::read(pgn.as_bytes()).map_or_else(Game::new, |r| r.game);
        ReplayDemo {
            dir,
            board,
            _requests: requests,
            played: game(PLAYED),
            opera: game(OPERA),
            ply: 0,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let session = app.session();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "replay demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(300);
        let next = match self.step {
            0 if screen == HOME => {
                let _ = self.board.send(BoardEvent::Connected {
                    trademark: TITLE.into(),
                });
                self.show(&Board::new());
                true
            }
            1 if screen == HOME && settled => {
                self.save(device, "01-home");
                invoke(device, |d| d.global::<HomeTouches>().invoke_pick_tile(1));
                true
            }
            2 if screen == GAMES && settled => {
                self.save(device, "02-games");
                invoke(device, |d| d.global::<GamesTouches>().invoke_pick_row(0));
                true
            }
            3 if screen == REPLAY && settled => {
                self.save(device, "03-first-position");
                // The next move's arrow, held.
                touch(device, true);
                self.step = 30;
                self.since = now;
                return true;
            }
            30 if shown_ply(device) >= 3 => {
                touch(device, false);
                true
            }
            31 if waited > Duration::from_millis(100) => {
                self.ply = shown_ply(device);
                true
            }
            // Let go, it stops there; then one touch, one move, up to the mistake.
            32 if waited > Duration::from_millis(800) => {
                if shown_ply(device) != self.ply {
                    eprintln!("replay demo: the arrow let go still steps: stopped");
                    return false;
                }
                touch(device, true);
                touch(device, false);
                true
            }
            33 if settled => {
                if shown_ply(device) != self.ply + 1 {
                    eprintln!("replay demo: a touch on the arrow is not one move: stopped");
                    return false;
                }
                let left = MISTAKE.saturating_sub(self.ply + 1);
                invoke(device, move |d| {
                    for _ in 0..left {
                        d.global::<ReplayTouches>().invoke_step(true);
                    }
                });
                self.ply = 0;
                self.step = 4;
                self.since = now;
                return true;
            }
            4 if settled => {
                self.save(device, "04-mistake");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            5 if session.replaying() && settled => {
                self.save(device, "05-position-to-set-up");
                self.show(self.played.positions()[MISTAKE].board());
                true
            }
            6 if !session.to_set_up() && settled => {
                self.save(device, "06-move-to-play");
                // Another knight's move than the game's.
                let mut wrong = self.played.positions()[MISTAKE].board().clone();
                if let Some(knight) = wrong.remove_piece_at(Square::C6) {
                    wrong.set_piece_at(Square::D4, knight);
                }
                self.show(&wrong);
                true
            }
            7 if session.corrections().is_some() && settled => {
                self.save(device, "07-another-move");
                self.show(self.played.positions()[MISTAKE + 1].board());
                true
            }
            8 if session.game().ply_count() == MISTAKE + 1 && settled => {
                invoke(device, |d| d.global::<GamesTouches>().invoke_back());
                true
            }
            9 if !session.replaying() && screen == REPLAY && settled => {
                self.save(device, "08-back-on-the-screen");
                if device.get_replay().actions.row_count() < 2 {
                    eprintln!("replay demo: no Gaia on the card: no 09-analysis");
                    invoke(device, |d| d.global::<GamesTouches>().invoke_back());
                    self.step = 12;
                    self.since = now;
                    return true;
                }
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(1);
                });
                true
            }
            10 if screen == ANALYSIS && waited > Duration::from_secs(3) => {
                self.save(device, "09-analysis");
                invoke(device, |d| {
                    d.global::<AnalysisTouches>().invoke_pick_action(0);
                });
                true
            }
            11 if screen == HOME && settled => {
                invoke(device, |d| d.global::<HomeTouches>().invoke_pick_tile(1));
                true
            }
            12 if screen == GAMES && settled => {
                invoke(device, |d| d.global::<GamesTouches>().invoke_pick_tab(1));
                true
            }
            13 if settled => {
                self.save(device, "10-pgn-files");
                invoke(device, |d| d.global::<GamesTouches>().invoke_pick_row(0));
                true
            }
            14 if settled => {
                self.save(device, "11-a-file-s-games");
                self.show(&Board::new());
                invoke(device, |d| d.global::<GamesTouches>().invoke_pick_row(0));
                true
            }
            15 if screen == REPLAY && settled => {
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            // The Opera Game, played on the board to its end.
            16 if session.replaying() && session.game().ply_count() == self.ply => {
                if self.ply == self.opera.ply_count() {
                    true
                } else {
                    self.ply += 1;
                    self.show(self.opera.positions()[self.ply].board());
                    self.since = now;
                    false
                }
            }
            17 if session.phase() == Phase::Replayed && settled => {
                self.save(device, "12-end");
                // Three moves back, on the board.
                self.show(self.opera.positions()[self.ply - 3].board());
                true
            }
            18 if matches!(session.phase(), Phase::EngineMoveToPlay(_)) && settled => {
                self.save(device, "13-back-on-the-board");
                invoke(device, |d| {
                    d.global::<ReplayTouches>().invoke_pick_action(0);
                });
                true
            }
            19 if !session.replaying() && screen == GAME && settled => {
                self.save(device, "14-taken-over");
                return false;
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    /// The pieces as `board` stands, White at the bottom.
    fn show(&self, board: &Board) {
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let _ = self.board.send(BoardEvent::Pieces(codes));
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

/// The moves played in the position on the screen: "9 / 20".
fn shown_ply(device: &DeviceWindow) -> usize {
    let caption = device.get_replay().caption;
    caption
        .split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// A finger on the next move's arrow, or lifted from it.
fn touch(device: &DeviceWindow, down: bool) {
    invoke(device, move |d| {
        let position = LogicalPosition::new(120.0, 416.0);
        let button = PointerEventButton::Left;
        let event = if down {
            WindowEvent::PointerPressed { position, button }
        } else {
            WindowEvent::PointerReleased { position, button }
        };
        d.window().dispatch_event(event);
    });
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
