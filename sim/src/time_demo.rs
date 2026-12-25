//! `--time-demo DIR`: the time on the screens (#170). The device starts without a time and an
//! empty board: Home's top bar says "--:--", the clock at rest that the time is not set; its
//! button sets it by hand, to 14:32 on Wednesday 16 December 2026. Then Home with the time, and
//! with a setting chosen on the board; the board set up (the game shows) and the clock at rest,
//! which wakes to Home; Settings › Date and time, the time zones (Europe, then the Americas: New
//! York chosen), the time set by hand again, the 12-hour format and its clock at rest. Saves each
//! screen as a PPM image and quits.
//!
//! The clock at rest comes after 3 s here (`Overrides::rest_after`), not the preferences'
//! minutes.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::shakmaty::{Board, Color, Piece, Role, Square};
use femtochess_eboard_proto::BoardEmulator;
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::demo::snapshot;
use crate::links::lock;
use femtochess_core::zones::ZONES;
use femtochess_ui::{
    DeviceWindow, HomeTouches, NewGameTouches, RestTouches, ScreenId, SetValueTouches,
    SettingsTouches, TimeZonesTouches,
};
use femtochess_ui_model::{Language, text};

/// The delay before the clock at rest, in this demo.
pub(crate) const REST_AFTER: Duration = Duration::from_secs(3);
/// How long a step waits before the demo gives up.
const STALL: Duration = Duration::from_secs(30);

/// The screens waited for.
const GAME: ScreenId = ScreenId::Game;
const NEW_GAME: ScreenId = ScreenId::NewGame;
const SETTINGS: ScreenId = ScreenId::Settings;
const REST: ScreenId = ScreenId::Rest;
const TIME_ZONES: ScreenId = ScreenId::TimeZones;
const SET_TIME: ScreenId = ScreenId::SetValue;
const HOME: ScreenId = ScreenId::Home;

/// The settings list's row of the date and time, and the Date and time page's rows.
const DATE_AND_TIME_ROW: i32 = 7;
const TIME_ZONE_ROW: i32 = 0;
const TIME_ROW: i32 = 1;
const FORMAT_ROW: i32 = 2;

#[derive(Debug)]
pub(crate) struct TimeDemo {
    dir: PathBuf,
    board: Arc<Mutex<BoardEmulator>>,
    /// The screens' language, in which New York is found.
    language: Language,
    step: usize,
    since: Duration,
}

impl TimeDemo {
    pub(crate) fn new(
        dir: PathBuf,
        board: Arc<Mutex<BoardEmulator>>,
        language: Language,
    ) -> TimeDemo {
        TimeDemo {
            dir,
            board,
            language,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, now: Duration, device: &DeviceWindow) -> bool {
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "time demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(400);
        let next = match self.step {
            // The empty board read, the time unknown: Home's "--:--".
            0 if screen == HOME && waited > Duration::from_millis(1500) => {
                self.save(device, "00-home-unset");
                true
            }
            // Nothing touched: the clock at rest, without a time; its button.
            1 if screen == REST && settled => {
                self.save(device, "01-rest-unset");
                invoke(device, |d| d.global::<RestTouches>().invoke_set_by_hand());
                true
            }
            // Set by hand, from noon on 1 January 2026 to 14:32 on Wednesday 16 December.
            2 if screen == SET_TIME && settled => {
                self.save(device, "02-set-by-hand");
                invoke(device, |d| {
                    let steps = [(0, 2, true), (1, 32, true), (2, 15, true), (3, 1, false)];
                    for (field, times, up) in steps {
                        d.global::<SetValueTouches>().invoke_pick_field(field);
                        for _ in 0..times {
                            if up {
                                d.global::<SetValueTouches>().invoke_up();
                            } else {
                                d.global::<SetValueTouches>().invoke_down();
                            }
                        }
                    }
                });
                true
            }
            3 if settled => {
                self.save(device, "03-set-by-hand-done");
                invoke(device, |d| d.global::<SetValueTouches>().invoke_save());
                true
            }
            // Home with the time; then a setting on the board, the starting position with a black
            // queen on a6 (the first engine, Maia: nothing changes), which Home's card says.
            4 if screen == HOME && settled => {
                self.save(device, "04-home");
                let mut board = Board::new();
                let queen = Piece {
                    color: Color::Black,
                    role: Role::Queen,
                };
                board.set_piece_at(Square::A6, queen);
                lock(&self.board).set_all(&codes_from_board(&board, Orientation::WhiteBottom));
                self.step = 40;
                self.since = now;
                return true;
            }
            // The queen taken away, the pieces set up: a game ready, on the screen.
            40 if screen == HOME && settled => {
                self.save(device, "04a-home-setting-from-the-board");
                let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
                lock(&self.board).set_all(&codes);
                self.step = 5;
                self.since = now;
                return true;
            }
            5 if screen == GAME && settled => true,
            // Out of a game: the clock at rest; a touch wakes it to Home, then New game and the
            // settings.
            6 if screen == REST && settled => {
                self.save(device, "05-rest");
                invoke(device, |d| {
                    d.global::<RestTouches>().invoke_wake();
                    d.global::<HomeTouches>().invoke_play();
                });
                true
            }
            7 if screen == NEW_GAME && settled => {
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            // The settings, scrolled to their end: the row of the date and time.
            8 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.window().dispatch_event(WindowEvent::PointerScrolled {
                        position: LogicalPosition::new(240.0, 280.0),
                        delta_x: 0.0,
                        delta_y: -800.0,
                    });
                });
                true
            }
            9 if settled => {
                self.save(device, "06-settings");
                invoke(device, |d| {
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(DATE_AND_TIME_ROW);
                });
                true
            }
            10 if screen == SETTINGS && settled => {
                self.save(device, "07-date-and-time");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(TIME_ZONE_ROW);
                });
                true
            }
            // The time zones: Europe, on Paris; then the Americas, and New York chosen.
            11 if screen == TIME_ZONES && settled => {
                self.save(device, "08-time-zone");
                invoke(device, |d| {
                    d.global::<TimeZonesTouches>().invoke_pick_region(1);
                });
                true
            }
            12 if screen == TIME_ZONES && settled => {
                self.save(device, "09-time-zone-americas");
                let items = device.get_time_zones().items;
                let name = ZONES
                    .iter()
                    .find(|zone| zone.name == "America/New_York")
                    .map(|zone| text::city(self.language, zone))
                    .unwrap_or_default();
                let new_york = (0..items.row_count())
                    .find(|&i| items.row_data(i).is_some_and(|item| item.name == name));
                match new_york.and_then(|i| i32::try_from(i).ok()) {
                    Some(row) => invoke(device, move |d| {
                        d.global::<TimeZonesTouches>().invoke_pick_row(row);
                    }),
                    None => {
                        eprintln!("time demo: no New York among the Americas' zones");
                        return false;
                    }
                }
                true
            }
            13 if screen == SETTINGS && settled => {
                self.save(device, "10-date-and-time-new-york");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(TIME_ROW);
                });
                true
            }
            // The time set by hand, the time known: New York's.
            14 if screen == SET_TIME && settled => {
                self.save(device, "11-set-by-hand-known");
                invoke(device, |d| d.global::<SettingsTouches>().invoke_back());
                true
            }
            // The format: from "as the language", 24-hour, then 12-hour (a row's touch reads the
            // view on the screen: one a tick).
            15 | 16 if screen == SETTINGS && settled => {
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_pick_row(FORMAT_ROW);
                });
                true
            }
            17 if screen == SETTINGS && settled => {
                self.save(device, "12-date-and-time-12-hour");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<NewGameTouches>().invoke_back();
                });
                true
            }
            // The clock at rest on 12 hours, in New York.
            18 if screen == REST && settled => {
                self.save(device, "13-rest-12-hour");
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

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
