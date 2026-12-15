//! `--vintage-demo DIR`: walks the vintage opponent's picker from the New game screen: the
//! Recent tab and a star, the Strength tab with − and +, the Maker tab, a maker's programs, a
//! program's versions, a machine without its ROM; a finger scrolls the lists and taps rows.
//! Chooses a machine, starts the game, saves each screen as a PPM image and quits.

use std::path::PathBuf;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc};

use crate::demo::snapshot;
use femtochess_ui::{DeviceWindow, VintageItemData};

/// The screens' numbers in `device.slint`.
const NEW_GAME: i32 = 4;
const TABS: i32 = 18;
const MAKER: i32 = 19;
const VERSIONS: i32 = 20;

/// Where the lists start: under the title bar and the tabs (and the Strength tab's Elo), under
/// the title bar alone on a maker's programs.
const LIST_TOP: f32 = 144.0;
const STRENGTH_LIST_TOP: f32 = 216.0;
const MAKER_LIST_TOP: f32 = 72.0;
const ROW: f32 = 84.0;

/// A finger on the screen: pressed, moved a few pixels a tick, held still, lifted.
#[derive(Debug)]
struct Finger {
    x: f32,
    y: f32,
    to: f32,
    /// Ticks of moving left, then of holding still.
    moves: u32,
    hold: u32,
}

#[derive(Debug)]
pub struct VintageDemo {
    dir: PathBuf,
    step: usize,
    since: Duration,
    finger: Option<Finger>,
}

impl VintageDemo {
    pub fn new(dir: PathBuf) -> VintageDemo {
        VintageDemo {
            dir,
            step: 0,
            since: Duration::ZERO,
            finger: None,
        }
    }

    /// Advances the script; returns `false` once it is over.
    pub fn advance(&mut self, now: Duration, device: &DeviceWindow) -> bool {
        if self.finger.is_some() {
            self.move_finger(device);
            self.since = now;
            return true;
        }
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        let settled = waited > Duration::from_millis(400);
        let next = match self.step {
            // The game on the board is ready: New game, against Maia, then Gaia, then a vintage
            // opponent.
            0 if waited > Duration::from_millis(1500) => {
                invoke(device, |d| {
                    d.invoke_open_new_game();
                    d.invoke_pick_opponent(0);
                });
                self.step = 100;
                self.since = now;
                return true;
            }
            100 if screen == NEW_GAME && settled => {
                self.save(device, "00-new-game-maia");
                invoke(device, |d| d.invoke_pick_opponent(1));
                true
            }
            101 if settled => {
                self.save(device, "00-new-game-gaia");
                invoke(device, |d| d.invoke_pick_opponent(2));
                self.step = 1;
                self.since = now;
                return true;
            }
            1 if screen == NEW_GAME && settled => {
                self.save(device, "01-new-game-vintage");
                invoke(device, |d| d.invoke_open_vintage_picker());
                true
            }
            2 if screen == TABS && settled => {
                self.save(device, "02-picker-opens");
                invoke(device, |d| d.invoke_vintage_tab(0));
                true
            }
            // A finger stars the third of the recent machines.
            3 if screen == TABS && settled => {
                self.save(device, "03-recent");
                self.tap(device, 448.0, LIST_TOP + 2.5 * ROW);
                true
            }
            4 if settled => {
                self.save(device, "04-recent-starred");
                invoke(device, |d| d.invoke_vintage_tab(1));
                true
            }
            5 if settled => {
                self.save(device, "05-strength");
                invoke(device, |d| {
                    d.invoke_vintage_weaker();
                    d.invoke_vintage_weaker();
                });
                true
            }
            6 if settled => {
                self.save(device, "06-strength-weaker");
                invoke(device, |d| {
                    for _ in 0..6 {
                        d.invoke_vintage_stronger();
                    }
                });
                true
            }
            7 if settled => {
                self.save(device, "07-strength-stronger");
                self.drag(device, STRENGTH_LIST_TOP + 200.0, STRENGTH_LIST_TOP + 20.0);
                true
            }
            // The first program with several versions on the card: its versions.
            8 if settled => {
                self.save(device, "08-strength-scrolled");
                let at = first(&device.get_vp_items(), |item| item.side == 4);
                invoke(device, move |d| d.invoke_vintage_row(at));
                true
            }
            9 if screen == VERSIONS && settled => {
                self.save(device, "09-versions-from-strength");
                invoke(device, |d| d.invoke_close_vintage_picker());
                true
            }
            10 if screen == TABS && settled => {
                self.save(device, "10-back-to-strength");
                invoke(device, |d| d.invoke_vintage_tab(2));
                true
            }
            // To the end of the makers, and back to the top.
            11 if settled => {
                self.save(device, "11-makers");
                self.drag(device, LIST_TOP + 320.0, LIST_TOP - 240.0);
                true
            }
            12 if settled => {
                self.save(device, "12-makers-end");
                self.drag(device, LIST_TOP + 20.0, LIST_TOP + 560.0);
                true
            }
            // Back at the top, a finger opens the first maker.
            13 if settled => {
                self.tap(device, 200.0, LIST_TOP + 0.5 * ROW);
                true
            }
            14 if screen == MAKER && settled => {
                self.save(device, "13-maker");
                self.drag(device, MAKER_LIST_TOP + 380.0, MAKER_LIST_TOP + 60.0);
                true
            }
            // A machine without its ROM: New game says so.
            15 if settled => {
                self.save(device, "14-maker-not-on-card");
                let at = first(&device.get_vm_items(), |item| item.missing);
                invoke(device, move |d| d.invoke_vintage_row(at));
                true
            }
            // The first recent machine again (a row acts once its list is shown).
            16 if screen == NEW_GAME && settled => {
                self.save(device, "15-new-game-no-rom");
                invoke(device, |d| d.invoke_open_vintage_picker());
                true
            }
            17 if screen == TABS && settled => {
                invoke(device, |d| d.invoke_vintage_row(0));
                true
            }
            // Its versions, by its maker: the one of the game ticked; another one chosen.
            18 if screen == NEW_GAME && settled => {
                invoke(device, |d| {
                    d.invoke_open_vintage_picker();
                    d.invoke_vintage_tab(2);
                });
                true
            }
            19 if screen == TABS && settled => {
                let at = first(&device.get_vp_items(), |item| item.name == "Novag");
                invoke(device, move |d| d.invoke_vintage_row(at));
                true
            }
            20 if screen == MAKER && settled => {
                self.save(device, "16-novag");
                let items = device.get_vm_items();
                let at = first(&items, |item| item.name.starts_with("Super Expert"));
                invoke(device, move |d| d.invoke_vintage_row(at));
                true
            }
            21 if screen == VERSIONS && settled => {
                self.save(device, "17-versions");
                invoke(device, |d| d.invoke_vintage_row(3));
                true
            }
            22 if screen == NEW_GAME && settled => {
                self.save(device, "18-new-game-chosen");
                invoke(device, |d| {
                    d.invoke_stronger();
                    d.invoke_stronger();
                });
                true
            }
            23 if settled => {
                self.save(device, "19-new-game-level");
                invoke(device, |d| d.invoke_start());
                true
            }
            24 if screen != NEW_GAME && waited > Duration::from_millis(1500) => {
                self.save(device, "20-game");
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

    /// A finger dragged from `y` to `to`, across the middle of the screen.
    fn drag(&mut self, device: &DeviceWindow, y: f32, to: f32) {
        self.press(device, 240.0, y, to, 8, 6);
    }

    /// A finger's touch at `x`, `y`.
    fn tap(&mut self, device: &DeviceWindow, x: f32, y: f32) {
        self.press(device, x, y, y, 0, 3);
    }

    fn press(&mut self, device: &DeviceWindow, x: f32, y: f32, to: f32, moves: u32, hold: u32) {
        self.finger = Some(Finger {
            x,
            y,
            to,
            moves,
            hold,
        });
        pointer(
            device,
            WindowEvent::PointerPressed {
                position: LogicalPosition::new(x, y),
                button: PointerEventButton::Left,
            },
        );
    }

    fn move_finger(&mut self, device: &DeviceWindow) {
        let Some(finger) = self.finger.as_mut() else {
            return;
        };
        let event = if finger.moves > 0 {
            finger.y += (finger.to - finger.y) / finger.moves as f32;
            finger.moves -= 1;
            WindowEvent::PointerMoved {
                position: LogicalPosition::new(finger.x, finger.y),
            }
        } else if finger.hold > 0 {
            finger.hold -= 1;
            return;
        } else {
            let position = LogicalPosition::new(finger.x, finger.y);
            self.finger = None;
            WindowEvent::PointerReleased {
                position,
                button: PointerEventButton::Left,
            }
        };
        pointer(device, event);
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}

/// A finger's event, as the touch screen sends it.
fn pointer(device: &DeviceWindow, event: WindowEvent) {
    invoke(device, move |d| d.window().dispatch_event(event));
}

/// The place of a list's first machine that is `wanted`, else 0.
fn first(items: &ModelRc<VintageItemData>, wanted: impl Fn(&VintageItemData) -> bool) -> i32 {
    items
        .iter()
        .position(|item| item.kind == 0 && wanted(&item))
        .and_then(|i| i32::try_from(i).ok())
        .unwrap_or(0)
}
