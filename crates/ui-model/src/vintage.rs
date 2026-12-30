//! The vintage opponent's picker: the machines whose ROM is on the card, by the ones chosen last
//! and the starred ones, by strength or by maker. One row per program (MAME's family: its parent
//! set and its clones), showing its recommended version; its versions a level below. Built from
//! the catalogue of [`femtochess_core::vintage`].

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::OnceLock;

use femtochess_core::preferences::{Preferences, default_vintage_level, vintage_levels};
use femtochess_core::vintage::{PROGRAMS, VintageProgram};

use crate::{Choice, Command, Language, text};

/// The picker's tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VintageTab {
    /// The programs chosen last and the starred ones.
    Recent,
    /// The programs nearest to an Elo.
    Strength,
    /// The makers, then a maker's programs by year.
    Maker,
}

/// A text of the screens, in a language.
pub(crate) type Text = fn(Language) -> String;

const TABS: [(VintageTab, Text); 3] = [
    (VintageTab::Recent, text::recent),
    (VintageTab::Strength, text::strength),
    (VintageTab::Maker, text::maker),
];

/// The Strength tab's step.
const ELO_STEP: u32 = 100;

/// One compatible and verified cartridge for a vintage machine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VintageModule {
    pub host: &'static str,
    pub set: &'static str,
    pub name: &'static str,
    /// An opening library loaded automatically by the host, also selectable by name.
    pub automatic: bool,
}

impl VintageModule {
    pub(crate) fn selected(&self, choice: &str) -> bool {
        choice == self.set || (choice == "auto" && self.automatic)
    }
}

/// Where the picker is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picker {
    tab: VintageTab,
    /// The Strength tab's Elo.
    elo: u32,
    /// A maker's programs: the maker's place in the Maker tab.
    maker: Option<usize>,
    /// A program's versions: its family's parent, by its place in [`PROGRAMS`].
    family: Option<usize>,
    /// The Recent tab's programs as it opened: a star taken away keeps its row meanwhile.
    recent: Vec<usize>,
}

impl Picker {
    /// The picker as it opens: on the Recent tab, else (nothing chosen yet) on the Strength tab,
    /// near the chosen program's strength, else Maia's level.
    pub(crate) fn open(draft: &Preferences, installed: &[String]) -> Picker {
        let recent = recent(draft, &OnCard::new(installed));
        let (low, high) = elo_range();
        let elo = index(&draft.vintage)
            .and_then(|i| PROGRAMS[i].elo)
            .map_or(draft.elo, u32::from);
        Picker {
            tab: if recent.is_empty() {
                VintageTab::Strength
            } else {
                VintageTab::Recent
            },
            elo: ((elo + ELO_STEP / 2) / ELO_STEP * ELO_STEP).clamp(low, high),
            maker: None,
            family: None,
            recent,
        }
    }

    pub(crate) fn tab(&mut self, tab: VintageTab, draft: &Preferences, installed: &[String]) {
        self.tab = tab;
        self.maker = None;
        self.family = None;
        if tab == VintageTab::Recent {
            self.recent = recent(draft, &OnCard::new(installed));
        }
    }

    /// The Strength tab's Elo, a step weaker or stronger.
    pub(crate) fn step(&mut self, stronger: bool) {
        let (low, high) = elo_range();
        self.elo = if stronger {
            self.elo + ELO_STEP
        } else {
            self.elo.saturating_sub(ELO_STEP)
        }
        .clamp(low, high);
    }

    pub(crate) fn open_maker(&mut self, maker: usize) {
        if maker < makers().len() {
            self.maker = Some(maker);
            self.family = None;
        }
    }

    /// A program's versions, if it has several on the card.
    pub(crate) fn open_versions(&mut self, parent: usize, installed: &[String]) {
        if let Some(family) = family(parent)
            && OnCard::new(installed).versions(family).len() > 1
        {
            self.family = Some(parent);
        }
    }

    /// Back: from a program's versions, from a maker's programs; `false` when the picker closes.
    pub(crate) fn back(&mut self) -> bool {
        self.family.take().is_some() || self.maker.take().is_some()
    }
}

/// The program `i` of [`PROGRAMS`] for the game, at its first level; first of the recent ones if
/// its ROM is on the card. `false` if there is no such program.
pub(crate) fn choose(
    draft: &mut Preferences,
    prefs: &mut Preferences,
    i: usize,
    installed: &[String],
) -> bool {
    let Some(program) = PROGRAMS.get(i) else {
        return false;
    };
    if draft.vintage != program.set {
        draft.vintage = program.set.to_string();
        draft.vintage_level = default_vintage_level(program.set);
        draft.vintage_module = "auto".into();
    }
    if installed.iter().any(|n| n == program.set) {
        draft.chose_vintage(program.set);
        prefs.chose_vintage(program.set);
    }
    true
}

/// The screen the picker shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VintageScreen {
    /// Its tabs: Recent, Strength, Maker.
    Tabs,
    /// A maker's programs.
    Maker,
    /// A program's versions.
    Versions,
}

/// The vintage machines' picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VintageView {
    pub screen: VintageScreen,
    pub title: String,
    /// At the top right: "103 on card", "by year".
    pub status: String,
    /// Recent, Strength, Maker; none on a maker's programs or a program's versions.
    pub tabs: Vec<Choice>,
    /// The Strength tab: "near", "1900", "Elo"; empty elsewhere.
    pub near: String,
    pub elo: String,
    pub elo_unit: String,
    pub items: Vec<VintageItem>,
}

/// A line of the picker's lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VintageItem {
    /// A heading: a year, "Not on the card · 19".
    Heading(String),
    Row(VintageRow),
    /// A paragraph: the note that FemtoChess is not affiliated with the makers, a hint.
    Note(String),
}

/// A machine (or a maker) of the picker's lists, and New game's card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VintageRow {
    /// "Super Expert C 3.6": its name without the year.
    pub name: String,
    /// "1990 · D. Kittinger".
    pub detail: String,
    /// "≈2040", or empty when unrated.
    pub elo: String,
    pub side: RowSide,
    /// The program of the game.
    pub selected: bool,
    /// Its ROM is not on the card: greyed.
    pub missing: bool,
    /// What a touch on the row does.
    pub command: Command,
}

/// What the right of a row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowSide {
    None,
    /// A star, its own touch target: on for a favourite.
    Star {
        on: bool,
        command: Command,
    },
    /// The program of the game, among its versions.
    Chosen,
    /// "3 ›": the program's versions on the card.
    Versions(usize),
    /// "›": a list, or the picker.
    More,
}

/// The program named `set`, by its place in [`PROGRAMS`].
pub(crate) fn index(set: &str) -> Option<usize> {
    PROGRAMS.iter().position(|p| p.set == set)
}

/// A program's name without its year: "Super Expert C 3.6".
pub(crate) fn name(i: usize) -> &'static str {
    let p = &PROGRAMS[i];
    let full = text::vintage_name(p.set);
    full.strip_suffix(p.year.to_string().as_str())
        .and_then(|n| n.strip_suffix(' '))
        .unwrap_or(full)
}

/// "1990 · D. Kittinger", or the year alone.
fn year_and_author(p: &VintageProgram) -> String {
    if p.author.is_empty() {
        p.year.to_string()
    } else {
        format!("{} · {}", p.year, p.author)
    }
}

/// The span of the Strength tab: the catalogue's ratings, to the step.
fn elo_range() -> (u32, u32) {
    let elos = PROGRAMS.iter().filter_map(|p| p.elo.map(u32::from));
    let low = elos.clone().min().unwrap_or(1000) / ELO_STEP * ELO_STEP;
    let high = elos.max().unwrap_or(2000).div_ceil(ELO_STEP) * ELO_STEP;
    (low, high)
}

/// The programs of [`PROGRAMS`] whose ROM is on the card, by place.
struct OnCard(Vec<bool>);

impl OnCard {
    fn new(installed: &[String]) -> OnCard {
        let names: HashSet<&str> = installed.iter().map(String::as_str).collect();
        OnCard(PROGRAMS.iter().map(|p| names.contains(p.set)).collect())
    }

    fn has(&self, i: usize) -> bool {
        self.0.get(i).copied().unwrap_or(false)
    }

    /// A program's versions on the card.
    fn versions(&self, family: &Family) -> Vec<usize> {
        family
            .members
            .iter()
            .copied()
            .filter(|&i| self.has(i))
            .collect()
    }
}

/// A program and its versions: MAME's parent set and its clones.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Family {
    /// The parent's place in [`PROGRAMS`].
    parent: usize,
    /// The places of its versions, in the catalogue's order.
    members: Vec<usize>,
}

/// The programs, in the order the catalogue first names them.
fn families() -> &'static [Family] {
    static FAMILIES: OnceLock<Vec<Family>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut families: Vec<Family> = Vec::new();
        for (i, p) in PROGRAMS.iter().enumerate() {
            let parent = index(p.family).unwrap_or(i);
            match families.iter_mut().find(|f| f.parent == parent) {
                Some(family) => family.members.push(i),
                None => families.push(Family {
                    parent,
                    members: vec![i],
                }),
            }
        }
        families
    })
}

/// The program whose parent is `parent`.
fn family(parent: usize) -> Option<&'static Family> {
    families().iter().find(|f| f.parent == parent)
}

/// A version's rank among its program's: the strongest first, then the newest, then MAME's
/// parent set (its main version), then the catalogue's order.
fn rank(i: usize) -> (Reverse<u16>, Reverse<u16>, bool) {
    let p = &PROGRAMS[i];
    (
        Reverse(p.elo.unwrap_or(0)),
        Reverse(p.year),
        p.set != p.family,
    )
}

/// The version a program's row shows: the first by [`rank`].
fn recommended(versions: &[usize]) -> Option<usize> {
    versions.iter().copied().min_by_key(|&i| rank(i))
}

/// A program's versions on the card, and the version its row shows: the recommended one on the
/// card, else (greyed) the recommended one of all.
fn shown(family: &Family, on: &OnCard) -> (Vec<usize>, usize) {
    let versions = on.versions(family);
    let all = if versions.is_empty() {
        &family.members
    } else {
        &versions
    };
    let shown = recommended(all).unwrap_or(family.parent);
    (versions, shown)
}

/// How many words begin every version's name ("Super Expert"): none when they share none.
fn common_words(family: &Family) -> usize {
    let mut names = family.members.iter().map(|&i| name(i));
    let first: Vec<&str> = names.next().map_or(Vec::new(), |n| n.split(' ').collect());
    names.fold(first.len(), |common, n| {
        first
            .iter()
            .zip(n.split(' '))
            .take(common)
            .take_while(|(a, b)| **a == *b)
            .count()
    })
}

/// A program's name, for its versions' screen: the words its versions share ("Super Expert"),
/// else its parent's name.
fn family_title(family: &Family) -> String {
    match common_words(family) {
        0 => name(family.parent).to_string(),
        n => name(family.parent)
            .split(' ')
            .take(n)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A version's name under its program's: "C 3.6" for "Super Expert C 3.6"; the whole name when
/// nothing is left.
fn version_name(family: &Family, i: usize) -> String {
    let rest: Vec<&str> = name(i).split(' ').skip(common_words(family)).collect();
    if rest.is_empty() {
        name(i).to_string()
    } else {
        rest.join(" ")
    }
}

/// A group of the Maker tab: a maker of several programs, or the others together.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Maker {
    /// Empty for the others.
    name: &'static str,
    /// Its programs, by their place among [`families`].
    families: Vec<usize>,
}

/// The Maker tab's groups: the makers of several programs, those of more first, then the
/// makers of one program and the programs without a maker together.
fn makers() -> &'static [Maker] {
    static MAKERS: OnceLock<Vec<Maker>> = OnceLock::new();
    MAKERS.get_or_init(|| {
        let mut makers: Vec<Maker> = Vec::new();
        for (f, family) in families().iter().enumerate() {
            let maker = PROGRAMS[family.parent].maker;
            match makers.iter_mut().find(|m| m.name == maker) {
                Some(m) => m.families.push(f),
                None => makers.push(Maker {
                    name: maker,
                    families: vec![f],
                }),
            }
        }
        let (mut groups, single): (Vec<Maker>, Vec<Maker>) = makers
            .into_iter()
            .partition(|m| !m.name.is_empty() && m.families.len() > 1);
        groups.sort_by(|a, b| {
            b.families
                .len()
                .cmp(&a.families.len())
                .then(a.name.cmp(b.name))
        });
        let mut others: Vec<usize> = single.into_iter().flat_map(|m| m.families).collect();
        others.sort_unstable();
        if !others.is_empty() {
            groups.push(Maker {
                name: "",
                families: others,
            });
        }
        groups
    })
}

fn maker_name(lang: Language, maker: &Maker) -> String {
    if maker.name.is_empty() {
        text::other_makers(lang)
    } else {
        maker.name.to_string()
    }
}

/// The Recent tab's programs on the card: the starred ones, then those chosen last.
fn recent(draft: &Preferences, on: &OnCard) -> Vec<usize> {
    let mut list = Vec::new();
    for name in draft.vintage_favourites.iter().chain(&draft.vintage_recent) {
        if let Some(i) = index(name)
            && on.has(i)
            && !list.contains(&i)
        {
            list.push(i);
        }
    }
    list
}

/// A row for the program `i`.
fn program_row(i: usize, draft: &Preferences, missing: bool, side: RowSide) -> VintageRow {
    let p = &PROGRAMS[i];
    VintageRow {
        name: name(i).to_string(),
        detail: year_and_author(p),
        elo: p.elo.map_or_default(text::about_elo),
        side,
        selected: draft.vintage == p.set,
        missing,
        command: Command::PickVintage(i),
    }
}

/// A program's row: its recommended version on the card, its versions a touch away; without
/// any on the card, greyed, its recommended version.
fn family_row(family: &Family, draft: &Preferences, on: &OnCard) -> VintageRow {
    let (versions, shown) = shown(family, on);
    let mut row = program_row(shown, draft, versions.is_empty(), RowSide::None);
    row.selected = family
        .members
        .iter()
        .any(|&i| PROGRAMS[i].set == draft.vintage);
    if versions.len() > 1 {
        row.side = RowSide::Versions(versions.len());
        row.command = Command::OpenVintageVersions(family.parent);
    }
    row
}

/// New game's card: the program of the game, a touch from the picker.
pub(crate) fn card(draft: &Preferences, installed: &[String]) -> VintageRow {
    let i = index(&draft.vintage).unwrap_or(0);
    let mut row = program_row(i, draft, !installed.contains(&draft.vintage), RowSide::More);
    row.command = Command::OpenVintagePicker;
    row.selected = false;
    row
}

/// New game's level line: "Level 3" and "30 s a move", or none for a program without levels.
pub(crate) fn level(lang: Language, draft: &Preferences) -> Option<(String, String)> {
    let levels = vintage_levels(&draft.vintage);
    if levels.is_empty() {
        return None;
    }
    let n = draft.vintage_level.clamp(1, levels.len() as u8);
    Some((
        text::level_number(lang, n),
        text::vintage_pace(lang, levels[usize::from(n - 1)].pace),
    ))
}

pub(crate) fn picker_view(
    lang: Language,
    picker: &Picker,
    draft: &Preferences,
    installed: &[String],
) -> VintageView {
    let on = OnCard::new(installed);
    let mut view = VintageView {
        screen: VintageScreen::Tabs,
        title: text::vintage(lang),
        status: String::new(),
        tabs: Vec::new(),
        near: String::new(),
        elo: String::new(),
        elo_unit: String::new(),
        items: Vec::new(),
    };
    if let Some(family) = picker.family.and_then(family) {
        view.screen = VintageScreen::Versions;
        view.title = family_title(family);
        view.items = versions(lang, family, draft, &on);
        return view;
    }
    if let Some(maker) = picker.maker.and_then(|m| makers().get(m)) {
        view.screen = VintageScreen::Maker;
        view.title = maker_name(lang, maker);
        view.status = text::by_year(lang);
        view.items = maker_programs(lang, maker, draft, &on);
        return view;
    }
    let offered = |families: &mut dyn Iterator<Item = &Family>| {
        families
            .filter(|f| f.members.iter().any(|&i| on.has(i)))
            .count()
    };
    view.status = text::on_card(lang, offered(&mut families().iter()));
    view.tabs = TABS
        .iter()
        .map(|&(tab, label)| Choice {
            label: label(lang),
            selected: picker.tab == tab,
            enabled: true,
        })
        .collect();
    view.items = match picker.tab {
        VintageTab::Recent => {
            let rows: Vec<VintageItem> = picker
                .recent
                .iter()
                .map(|&i| {
                    let star = RowSide::Star {
                        on: draft
                            .vintage_favourites
                            .iter()
                            .any(|n| n == PROGRAMS[i].set),
                        command: Command::ToggleFavourite(i),
                    };
                    VintageItem::Row(program_row(i, draft, false, star))
                })
                .collect();
            if rows.is_empty() {
                vec![VintageItem::Note(text::no_recent(lang))]
            } else {
                rows
            }
        }
        VintageTab::Strength => {
            view.near = text::near(lang);
            view.elo = picker.elo.to_string();
            view.elo_unit = text::elo(lang);
            nearest(picker.elo, draft, &on)
        }
        VintageTab::Maker => {
            let label = text::maker_labels(lang);
            makers()
                .iter()
                .enumerate()
                .map(|(m, maker)| {
                    let mut programs = maker.families.iter().map(|&f| &families()[f]);
                    let on_card = offered(&mut programs);
                    VintageItem::Row(VintageRow {
                        name: maker_name(lang, maker),
                        detail: label(maker.families.len(), on_card),
                        elo: String::new(),
                        side: RowSide::More,
                        selected: false,
                        missing: on_card == 0,
                        command: Command::OpenVintageMaker(m),
                    })
                })
                .chain([VintageItem::Note(text::not_affiliated(lang))])
                .collect()
        }
    };
    view
}

/// The programs on the card nearest to `elo` first; the unrated ones last.
fn nearest(elo: u32, draft: &Preferences, on: &OnCard) -> Vec<VintageItem> {
    let mut shown: Vec<(&Family, usize)> = families()
        .iter()
        .filter_map(|f| Some((f, recommended(&on.versions(f))?)))
        .collect();
    shown.sort_by_key(|&(_, i)| {
        let p = &PROGRAMS[i];
        let rated = p.elo.map(u32::from);
        (
            rated.is_none(),
            rated.map(|e| e.abs_diff(elo)),
            rated,
            p.year,
        )
    });
    shown
        .into_iter()
        .map(|(f, _)| VintageItem::Row(family_row(f, draft, on)))
        .collect()
}

/// A maker's programs by year, the year as each row shows it; then, greyed, those with no ROM
/// on the card.
fn maker_programs(
    lang: Language,
    maker: &Maker,
    draft: &Preferences,
    on: &OnCard,
) -> Vec<VintageItem> {
    let mut rows: Vec<(bool, u16, u16, VintageRow)> = maker
        .families
        .iter()
        .map(|&f| {
            let family = &families()[f];
            let (versions, shown) = shown(family, on);
            let p = &PROGRAMS[shown];
            (
                versions.is_empty(),
                p.year,
                p.elo.unwrap_or(0),
                family_row(family, draft, on),
            )
        })
        .collect();
    rows.sort_by(|a, b| {
        (a.0, a.1, a.2)
            .cmp(&(b.0, b.1, b.2))
            .then_with(|| a.3.name.cmp(&b.3.name))
    });
    let missing = rows.iter().filter(|r| r.0).count();
    let mut items = Vec::new();
    // The heading above the last row: its year, or none for those not on the card.
    let mut heading = None;
    for (absent, year, _, row) in rows {
        let wanted = (!absent).then_some(year);
        if heading != Some(wanted) {
            items.push(VintageItem::Heading(match wanted {
                Some(year) => year.to_string(),
                None => text::not_on_card(lang, missing),
            }));
            heading = Some(wanted);
        }
        items.push(VintageItem::Row(row));
    }
    items
}

/// A program's versions on the card by [`rank`], the recommended one first; the one of the game
/// ticked; the author of a version by other hands than the parent's.
fn versions(lang: Language, family: &Family, draft: &Preferences, on: &OnCard) -> Vec<VintageItem> {
    let mut versions = on.versions(family);
    versions.sort_by_key(|&i| rank(i));
    let author = PROGRAMS[family.parent].author;
    versions
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            let p = &PROGRAMS[i];
            let side = if draft.vintage == p.set {
                RowSide::Chosen
            } else {
                RowSide::None
            };
            let mut row = program_row(i, draft, false, side);
            row.name = version_name(family, i);
            if p.author == author || p.author.is_empty() {
                row.detail = p.year.to_string();
            }
            if n == 0 {
                row.detail = format!("{} · {}", row.detail, text::recommended(lang));
            }
            VintageItem::Row(row)
        })
        .collect()
}

#[cfg(test)]
mod tests;
