//! `--capabilities-demo DIR`: the screens that follow what the device has, with what
//! `--without` and `--failed` take away: the first screen (Home, its tiles greyed with the reason,
//! its card saying why there is no board), New game (its way to Lichess), the settings list,
//! scrolled to its end. Saves each screen as a PPM image and quits.

use std::path::PathBuf;
use std::time::Duration;

use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition};

use crate::demo::snapshot;
use femtochess_ui::{DeviceWindow, HomeTouches, NewGameTouches, ScreenId};

/// The screens waited for.
const NEW_GAME: ScreenId = ScreenId::NewGame;
const SETTINGS: ScreenId = ScreenId::Settings;

#[derive(Debug)]
pub(crate) struct CapabilitiesDemo {
    dir: PathBuf,
    step: usize,
    since: Duration,
}

impl CapabilitiesDemo {
    pub(crate) fn new(dir: PathBuf) -> CapabilitiesDemo {
        CapabilitiesDemo {
            dir,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Advances the script; returns `false` once it is over.
    pub(crate) fn advance(&mut self, now: Duration, device: &DeviceWindow) -> bool {
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        let settled = waited > Duration::from_millis(400);
        let next = match self.step {
            // The board read (or found missing): the first screen, then New game.
            0 if waited > Duration::from_millis(1500) => {
                self.save(device, "00-start");
                invoke(device, |d| d.global::<HomeTouches>().invoke_play());
                true
            }
            1 if screen == NEW_GAME && settled => {
                self.save(device, "01-new-game");
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            // The settings, then their end, scrolled to.
            2 if screen == SETTINGS && settled => {
                self.save(device, "02-settings");
                invoke(device, |d| {
                    d.window().dispatch_event(WindowEvent::PointerScrolled {
                        position: LogicalPosition::new(240.0, 280.0),
                        delta_x: 0.0,
                        delta_y: -800.0,
                    });
                });
                true
            }
            3 if settled => {
                self.save(device, "03-settings-end");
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
