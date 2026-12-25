//! `--vintage-demo DIR`: walks the vintage opponent's picker from the New game screen: the
//! Recent tab and a star, the Strength tab with − and +, the Maker tab, a maker's programs, a
//! program's versions, a machine without its ROM; a finger scrolls the lists and taps rows.
//! Chooses a machine, starts the game, saves each screen as a PPM image and quits.
//!
//! Each step takes its machine from what the card holds. A step the card cannot show (every ROM
//! on the card, no program with several versions) is skipped, with a note on the standard error;
//! a step that never sees its screen stops the demo.

use std::path::PathBuf;
use std::time::Duration;

use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc};

use crate::demo::snapshot;
use femtochess_ui::{
    DeviceWindow, HomeTouches, ItemData, ItemKind, NewGameTouches, OpponentTouches, RowEnd,
    ScreenId, VintageTouches,
};
use femtochess_ui_model::{Language, text};

/// The screens waited for.
const NEW_GAME: ScreenId = ScreenId::NewGame;
const TABS: ScreenId = ScreenId::VintageTabs;
const MAKER: ScreenId = ScreenId::VintageMaker;
const VERSIONS: ScreenId = ScreenId::VintageVersions;

/// Where the lists start: under the title bar and the tabs (and the Strength tab's Elo), under
/// the title bar alone on a maker's programs.
const LIST_TOP: f32 = 144.0;
const STRENGTH_LIST_TOP: f32 = 216.0;
const MAKER_LIST_TOP: f32 = 72.0;
const ROW: f32 = 84.0;

/// The program whose versions the demo shows, and its maker, when the card has them.
const VERSIONS_MAKER: &str = "Novag";
const VERSIONS_PROGRAM: &str = "Super Expert";

/// How long a step waits for its screen before the demo gives up.
const STALL: Duration = Duration::from_secs(60);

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
pub(crate) struct VintageDemo {
    dir: PathBuf,
    step: usize,
    since: Duration,
    finger: Option<Finger>,
}

impl VintageDemo {
    pub(crate) fn new(dir: PathBuf) -> VintageDemo {
        VintageDemo {
            dir,
            step: 0,
            since: Duration::ZERO,
            finger: None,
        }
    }

    /// Advances the script; returns `false` once it is over.
    /// `language`: the screens', whose texts the script looks for.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(
        &mut self,
        now: Duration,
        language: Language,
        device: &DeviceWindow,
    ) -> bool {
        if self.finger.is_some() {
            self.move_finger(device);
            self.since = now;
            return true;
        }
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "vintage demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(400);
        let next = match self.step {
            // The game on the board is ready: New game, against Maia, then Gaia, then a vintage
            // opponent.
            0 if waited > Duration::from_millis(1500) => {
                invoke(device, |d| {
                    d.global::<HomeTouches>().invoke_play();
                    d.global::<NewGameTouches>().invoke_pick_opponent(0);
                });
                self.step = 100;
                self.since = now;
                return true;
            }
            100 if screen == NEW_GAME && settled => {
                self.save(device, "00-new-game-maia");
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_pick_opponent(1);
                });
                true
            }
            101 if settled => {
                self.save(device, "00-new-game-gaia");
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_pick_opponent(2);
                });
                self.step = 1;
                self.since = now;
                return true;
            }
            1 if screen == NEW_GAME && settled => {
                self.save(device, "01-new-game-vintage");
                invoke(device, |d| {
                    d.global::<OpponentTouches>().invoke_open_picker();
                });
                true
            }
            2 if screen == TABS && settled => {
                self.save(device, "02-picker-opens");
                invoke(device, |d| d.global::<VintageTouches>().invoke_pick_tab(0));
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
                invoke(device, |d| d.global::<VintageTouches>().invoke_pick_tab(1));
                true
            }
            5 if settled => {
                self.save(device, "05-strength");
                invoke(device, |d| {
                    d.global::<VintageTouches>().invoke_weaker();
                    d.global::<VintageTouches>().invoke_weaker();
                });
                true
            }
            6 if settled => {
                self.save(device, "06-strength-weaker");
                invoke(device, |d| {
                    for _ in 0..6 {
                        d.global::<VintageTouches>().invoke_stronger();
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
                let Some(at) = first(&rows(device.get_vintage_tabs().items), has_versions) else {
                    invoke(device, |d| d.global::<VintageTouches>().invoke_pick_tab(2));
                    self.skip_to(
                        11,
                        now,
                        "no program has several versions on the card: no \
                         09-versions-from-strength, 10-back-to-strength",
                    );
                    return true;
                };
                choose_row(device, at);
                true
            }
            9 if screen == VERSIONS && settled => {
                self.save(device, "09-versions-from-strength");
                invoke(device, |d| d.global::<VintageTouches>().invoke_back());
                true
            }
            10 if screen == TABS && settled => {
                self.save(device, "10-back-to-strength");
                invoke(device, |d| d.global::<VintageTouches>().invoke_pick_tab(2));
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
            // Back at the top, a finger opens the first maker with a machine whose ROM is not on
            // the card, else the first maker.
            13 if settled => {
                let at =
                    lacking_a_rom(language, &rows(device.get_vintage_tabs().items)).unwrap_or(0);
                self.touch_row(device, at, LIST_TOP);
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
                let Some(at) = without_rom(&rows(device.get_vintage_maker().items)) else {
                    // Back to New game, and to the picker, as after such a machine.
                    invoke(device, |d| {
                        d.global::<VintageTouches>().invoke_back();
                        d.global::<VintageTouches>().invoke_back();
                        d.global::<OpponentTouches>().invoke_open_picker();
                    });
                    self.skip_to(
                        17,
                        now,
                        "every machine's ROM is on the card: no 15-new-game-no-rom",
                    );
                    return true;
                };
                choose_row(device, at);
                true
            }
            // The first recent machine again (a row acts once its list is shown); with none
            // recent, the picker is on the Strength tab: its first program of one version.
            16 if screen == NEW_GAME && settled => {
                self.save(device, "15-new-game-no-rom");
                invoke(device, |d| {
                    d.global::<OpponentTouches>().invoke_open_picker();
                });
                true
            }
            17 if screen == TABS && settled => {
                let one = |row: &ItemData| !has_versions(row);
                let Some(at) = first(&rows(device.get_vintage_tabs().items), one) else {
                    invoke(device, |d| d.global::<VintageTouches>().invoke_back());
                    self.skip_to(18, now, "no program of one version on the card to choose");
                    return true;
                };
                choose_row(device, at);
                true
            }
            // Its versions, by its maker: the one of the game ticked; another one chosen.
            18 if screen == NEW_GAME && settled => {
                invoke(device, |d| {
                    d.global::<OpponentTouches>().invoke_open_picker();
                    d.global::<VintageTouches>().invoke_pick_tab(2);
                });
                true
            }
            // Novag, else the first maker with programs on the card.
            19 if screen == TABS && settled => {
                let makers = rows(device.get_vintage_tabs().items);
                let Some(at) = with_programs(&makers, VERSIONS_MAKER) else {
                    invoke(device, |d| d.global::<VintageTouches>().invoke_back());
                    self.skip_to(
                        22,
                        now,
                        "no maker has a program on the card: no 16-novag, 17-versions",
                    );
                    return true;
                };
                if makers[at].name != VERSIONS_MAKER {
                    eprintln!(
                        "vintage demo: no program of {VERSIONS_MAKER} on the card: 16-novag opens \
                         {} instead",
                        makers[at].name
                    );
                }
                choose_row(device, at);
                true
            }
            // Super Expert's versions, else those of another program with several.
            20 if screen == MAKER && settled => {
                self.save(device, "16-novag");
                let programs = rows(device.get_vintage_maker().items);
                let Some(at) = with_versions(&programs, VERSIONS_PROGRAM) else {
                    // A program of one version, chosen at once.
                    match first(&programs, |row| !row.missing) {
                        Some(at) => choose_row(device, at),
                        None => invoke(device, |d| {
                            d.global::<VintageTouches>().invoke_back();
                            d.global::<VintageTouches>().invoke_back();
                        }),
                    }
                    let why = format!(
                        "no program of {} has several versions on the card: no 17-versions",
                        device.get_vintage_maker().title
                    );
                    self.skip_to(22, now, &why);
                    return true;
                };
                if !programs[at].name.starts_with(VERSIONS_PROGRAM) {
                    eprintln!(
                        "vintage demo: {VERSIONS_PROGRAM} has fewer than two versions on the \
                         card: 17-versions opens {} instead",
                        programs[at].name
                    );
                }
                choose_row(device, at);
                true
            }
            // The fourth version, or the last one when fewer.
            21 if screen == VERSIONS && settled => {
                self.save(device, "17-versions");
                if let Some(at) = fourth_or_last(&rows(device.get_vintage_versions().items)) {
                    choose_row(device, at);
                }
                true
            }
            22 if screen == NEW_GAME && settled => {
                self.save(device, "18-new-game-chosen");
                invoke(device, |d| {
                    d.global::<OpponentTouches>().invoke_stronger();
                    d.global::<OpponentTouches>().invoke_stronger();
                });
                true
            }
            23 if settled => {
                self.save(device, "19-new-game-level");
                invoke(device, |d| d.global::<NewGameTouches>().invoke_start());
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

    /// On to the step `step`, the card lacking what the steps between need: `why` on the
    /// standard error.
    fn skip_to(&mut self, step: usize, now: Duration, why: &str) {
        eprintln!("vintage demo: {why}");
        self.step = step;
        self.since = now;
    }

    /// A finger dragged from `y` to `to`, across the middle of the screen.
    fn drag(&mut self, device: &DeviceWindow, y: f32, to: f32) {
        self.press(device, 240.0, y, to, 8, 6);
    }

    /// A finger's touch at `x`, `y`.
    fn tap(&mut self, device: &DeviceWindow, x: f32, y: f32) {
        self.press(device, x, y, y, 0, 3);
    }

    /// A finger's touch on the row `at` of a list of rows from `top`, scrolled to its top; a row
    /// below the screen acts as a touch on it would.
    fn touch_row(&mut self, device: &DeviceWindow, at: usize, top: f32) {
        let y = top + (at as f32 + 0.5) * ROW;
        if y + ROW / 2.0 <= femtochess_ui::HEIGHT as f32 {
            self.tap(device, 200.0, y);
        } else {
            choose_row(device, at);
        }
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

/// The row `at` of the picker's list acts, as a touch on it would.
fn choose_row(device: &DeviceWindow, at: usize) {
    if let Ok(at) = i32::try_from(at) {
        invoke(device, move |d| {
            d.global::<VintageTouches>().invoke_pick_row(at);
        });
    }
}

/// A list of the picker, as the screen shows it.
fn rows(items: ModelRc<ItemData>) -> Vec<ItemData> {
    items.iter().collect()
}

/// The place of a list's first machine (or maker) that is `wanted`.
fn first(rows: &[ItemData], wanted: impl Fn(&ItemData) -> bool) -> Option<usize> {
    rows.iter()
        .position(|row| row.kind == ItemKind::Row && wanted(row))
}

/// A program whose row opens its versions on the card.
fn has_versions(row: &ItemData) -> bool {
    row.end == RowEnd::Versions
}

/// The Maker tab's first maker with a program whose ROM is not on the card: one with none on
/// the card, or whose line does not say all are ("28 programs · 26 on the card").
fn lacking_a_rom(language: Language, makers: &[ItemData]) -> Option<usize> {
    first(makers, |maker| {
        maker.missing || !all_on_card(language, &maker.detail)
    })
}

/// A maker's line that says all its programs are on the card: "28 programs · 28 on the card".
fn all_on_card(language: Language, line: &str) -> bool {
    line.split(' ')
        .next()
        .and_then(|n| n.parse().ok())
        .is_some_and(|n| line == text::maker_programs(language, n, n))
}

/// A maker's first program without its ROM.
fn without_rom(programs: &[ItemData]) -> Option<usize> {
    first(programs, |program| program.missing)
}

/// The maker `name` when the card has some of its programs, else the first maker that has.
fn with_programs(makers: &[ItemData], name: &str) -> Option<usize> {
    first(makers, |maker| maker.name == name && !maker.missing)
        .or_else(|| first(makers, |maker| !maker.missing))
}

/// The program `name` ("Super Expert") when it has several versions on the card, else the
/// first program that has.
fn with_versions(programs: &[ItemData], name: &str) -> Option<usize> {
    first(programs, |program| {
        has_versions(program) && program.name.starts_with(name)
    })
    .or_else(|| first(programs, has_versions))
}

/// A program's fourth version, or its last one when it has fewer.
fn fourth_or_last(versions: &[ItemData]) -> Option<usize> {
    let places: Vec<usize> = (0..versions.len())
        .filter(|&i| versions[i].kind == ItemKind::Row)
        .collect();
    places.get(3).or(places.last()).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(name: &str, end: RowEnd, missing: bool) -> ItemData {
        ItemData {
            kind: ItemKind::Row,
            name: name.into(),
            end,
            missing,
            ..ItemData::default()
        }
    }

    fn heading(text: &str) -> ItemData {
        ItemData {
            kind: ItemKind::Heading,
            name: text.into(),
            ..ItemData::default()
        }
    }

    /// A line of the Maker tab, as the picker writes it.
    fn maker(name: &str, programs: usize, on_card: usize) -> ItemData {
        ItemData {
            kind: ItemKind::Row,
            name: name.into(),
            detail: text::maker_programs(Language::En, programs, on_card).into(),
            end: RowEnd::More,
            missing: on_card == 0,
            ..ItemData::default()
        }
    }

    fn makers() -> Vec<ItemData> {
        vec![
            maker("Mephisto", 43, 41),
            maker("Fidelity", 28, 28),
            maker("Novag", 23, 23),
            maker(&text::other_makers(Language::En), 40, 40),
            ItemData {
                kind: ItemKind::Note,
                name: text::not_affiliated(Language::En).into(),
                ..ItemData::default()
            },
        ]
    }

    /// #159: every ROM on the card, the step looked for a machine without its ROM and touched
    /// a heading instead.
    #[test]
    fn a_machine_without_its_rom_only_when_the_card_lacks_one() {
        let mut mephisto = vec![
            heading("1980"),
            program("Mephisto", RowEnd::None, false),
            heading("1981"),
            program("ESB II", RowEnd::Versions, false),
        ];
        assert_eq!(without_rom(&mephisto), None);
        mephisto.push(heading(&text::not_on_card(Language::En, 2)));
        mephisto.push(program("Glasgow", RowEnd::None, true));
        mephisto.push(program("Mondial 68000XL", RowEnd::None, true));
        assert_eq!(without_rom(&mephisto), Some(5));
    }

    #[test]
    fn the_first_maker_lacking_a_rom_else_none() {
        let mut makers = makers();
        let lacking_a_rom = |makers: &[ItemData]| lacking_a_rom(Language::En, makers);
        let all_on_card = |line: &str| all_on_card(Language::En, line);
        assert_eq!(lacking_a_rom(&makers), Some(0), "Mephisto lacks two");
        makers[0] = maker("Mephisto", 43, 43);
        assert_eq!(lacking_a_rom(&makers), None, "every ROM on the card");
        makers[2] = maker("Novag", 23, 22);
        assert_eq!(lacking_a_rom(&makers), Some(2));
        makers[1] = maker("Fidelity", 28, 0);
        assert_eq!(
            lacking_a_rom(&makers),
            Some(1),
            "none of its programs on the card"
        );

        assert!(all_on_card(&text::maker_programs(Language::En, 1, 1)));
        assert!(!all_on_card(&text::maker_programs(Language::En, 4, 3)));
        assert!(!all_on_card(&text::maker_programs(Language::En, 4, 0)));
        assert!(!all_on_card(""));
    }

    #[test]
    fn novag_else_a_maker_with_programs_on_the_card() {
        let mut makers = makers();
        assert_eq!(with_programs(&makers, VERSIONS_MAKER), Some(2));
        makers[2] = maker("Novag", 23, 0);
        assert_eq!(with_programs(&makers, VERSIONS_MAKER), Some(0));
        makers[0] = maker("Mephisto", 43, 0);
        makers[1] = maker("Fidelity", 28, 0);
        assert_eq!(
            with_programs(&makers, VERSIONS_MAKER),
            Some(3),
            "the others"
        );
        makers[3] = maker(&text::other_makers(Language::En), 40, 0);
        assert_eq!(with_programs(&makers, VERSIONS_MAKER), None);
    }

    #[test]
    fn super_experts_versions_else_another_programs() {
        let mut novag = vec![
            heading("1984"),
            program("Super Constellation", RowEnd::None, false),
            program("Constellation", RowEnd::Versions, false),
            heading("1988"),
            program("Super Expert", RowEnd::Versions, false),
            heading(&text::not_on_card(Language::En, 1)),
            program("Super VIP", RowEnd::None, true),
        ];
        assert_eq!(with_versions(&novag, VERSIONS_PROGRAM), Some(4));
        // A single version of Super Expert on the card.
        novag[4].end = RowEnd::None;
        assert_eq!(with_versions(&novag, VERSIONS_PROGRAM), Some(2));
        novag[2].end = RowEnd::None;
        assert_eq!(with_versions(&novag, VERSIONS_PROGRAM), None);
        assert_eq!(first(&novag, |row| !row.missing), Some(1), "chosen instead");
    }

    #[test]
    fn the_fourth_version_else_the_last() {
        let versions = |n: usize| -> Vec<ItemData> {
            (0..n)
                .map(|i| program(&i.to_string(), RowEnd::None, false))
                .collect()
        };
        assert_eq!(fourth_or_last(&versions(7)), Some(3));
        assert_eq!(fourth_or_last(&versions(4)), Some(3));
        assert_eq!(fourth_or_last(&versions(2)), Some(1));
        assert_eq!(fourth_or_last(&versions(0)), None);
    }
}
