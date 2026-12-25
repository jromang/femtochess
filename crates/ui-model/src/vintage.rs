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
        elo: p.elo.map(text::about_elo).unwrap_or_default(),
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
        families.filter(|f| !on.versions(f).is_empty()).count()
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
            let mut items: Vec<VintageItem> = makers()
                .iter()
                .enumerate()
                .map(|(m, maker)| {
                    let mut programs = maker.families.iter().map(|&f| &families()[f]);
                    let on_card = offered(&mut programs);
                    VintageItem::Row(VintageRow {
                        name: maker_name(lang, maker),
                        detail: text::maker_programs(lang, maker.families.len(), on_card),
                        elo: String::new(),
                        side: RowSide::More,
                        selected: false,
                        missing: on_card == 0,
                        command: Command::OpenVintageMaker(m),
                    })
                })
                .collect();
            items.push(VintageItem::Note(text::not_affiliated(lang)));
            items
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
mod tests {
    use super::*;
    use femtochess_core::preferences::VINTAGE;

    const EN: Language = Language::En;

    fn all() -> Vec<String> {
        VINTAGE
            .iter()
            .map(std::string::ToString::to_string)
            .collect()
    }

    fn rows(items: &[VintageItem]) -> Vec<&VintageRow> {
        items
            .iter()
            .filter_map(|item| match item {
                VintageItem::Row(row) => Some(row),
                _ => None,
            })
            .collect()
    }

    fn family_of(set: &str) -> &'static Family {
        index(set).and_then(family).expect(set)
    }

    #[test]
    fn names_lose_their_year() {
        let at = |set| index(set).expect(set);
        assert_eq!(name(at("sexpertc")), "Super Expert C 3.6");
        assert_eq!(name(at("fexcel12")), "Excellence EP12 4 MHz");
        assert_eq!(name(at("feagv4")), "Elite Avant Garde 2265");
        assert_eq!(name(at("arbv2")), "Sargon 4.0", "no year to take away");
        assert_eq!(name(at("turochamp")), "Turochamp");
    }

    #[test]
    fn a_program_shows_its_strongest_then_newest_version() {
        let family = family_of("sexpertc");
        assert_eq!(family.members.len(), 7);
        let shown = recommended(&family.members).map(|i| PROGRAMS[i].set);
        assert_eq!(shown, Some("sexpertc"), "C 3.6, the first of the 2040s");
        assert_eq!(family_title(family), "Super Expert");
        let c = index("sexpertc").expect("C 3.6");
        assert_eq!(version_name(family, c), "C 3.6");
        // Without C's ROMs: A, the strongest of 1988 too.
        let installed: Vec<String> = ["sexperta", "sexperta1", "sexpertb"]
            .map(String::from)
            .to_vec();
        let (versions, shown) = super::shown(family, &OnCard::new(&installed));
        assert_eq!((versions.len(), PROGRAMS[shown].set), (3, "sexperta"));
        // Dominator 2.04 and 2.05, of the same strength and year: MAME's parent, 2.05.
        let shown = recommended(&family_of("sdtor").members).map(|i| PROGRAMS[i].set);
        assert_eq!(shown, Some("sdtor"));

        let mm2 = family_of("mm2");
        assert_eq!(family_title(mm2), "MM II");
        assert_eq!(version_name(mm2, mm2.parent), "MM II", "the whole name");
        assert_eq!(version_name(mm2, mm2.members[1]), "v3.00");
    }

    #[test]
    fn the_makers_of_several_programs_then_the_others() {
        let makers = makers();
        let names: Vec<&str> = makers.iter().map(|m| m.name).collect();
        assert_eq!(
            names[0], "Saitek & SciSys",
            "the maker of the most programs first"
        );
        assert_eq!(names.last(), Some(&""), "the others last");
        for pair in makers[..makers.len() - 1].windows(2) {
            assert!(pair[0].families.len() >= pair[1].families.len());
        }
        let others = &makers[makers.len() - 1];
        let sets: Vec<&str> = others
            .families
            .iter()
            .map(|&f| PROGRAMS[families()[f].parent].set)
            .collect();
        assert!(
            sets.contains(&"turochamp") && sets.contains(&"chmate"),
            "{sets:?}"
        );
        // Every program in one group.
        let count: usize = makers.iter().map(|m| m.families.len()).sum();
        assert_eq!(count, families().len());
    }

    #[test]
    fn the_strength_tab_shows_the_nearest_programs_first() {
        let draft = Preferences::default();
        let mut picker = Picker::open(&draft, &all());
        assert_eq!(picker.tab, VintageTab::Strength, "nothing chosen yet");
        assert_eq!(picker.elo, 1500, "Maia's level: Turochamp has no rating");
        picker.step(true);
        picker.step(true);
        let view = picker_view(EN, &picker, &draft, &all());
        assert_eq!((view.near, view.elo.as_str()), (text::near(EN), "1700"));
        let elos: Vec<u32> = rows(&view.items)
            .iter()
            .filter_map(|r| r.elo.strip_prefix('≈')?.parse().ok())
            .collect();
        for pair in elos.windows(2) {
            assert!(pair[0].abs_diff(1700) <= pair[1].abs_diff(1700), "{elos:?}");
        }
        let programs = rows(&view.items);
        assert!(programs.len() > elos.len(), "unrated programs included");
        assert!(
            programs[elos.len()..].iter().all(|row| row.elo.is_empty()),
            "all unrated programs last"
        );
        for _ in 0..40 {
            picker.step(false);
        }
        assert_eq!(picker.elo, elo_range().0, "no weaker than the catalogue");
    }

    #[test]
    fn a_maker_lists_its_programs_by_year_then_those_not_on_the_card() {
        let draft = Preferences::default();
        // Only two of Mephisto's machines on the card: MM IV and Amsterdam.
        let installed: Vec<String> = ["turochamp", "microchess", "mm4", "mm4tk", "amsterd"]
            .map(String::from)
            .to_vec();
        let mut picker = Picker::open(&draft, &installed);
        picker.tab(VintageTab::Maker, &draft, &installed);
        let view = picker_view(EN, &picker, &draft, &installed);
        let makers = rows(&view.items);
        let index = makers
            .iter()
            .position(|m| m.name == "Mephisto")
            .expect("Mephisto");
        let programs = super::makers()
            .iter()
            .find(|m| m.name == "Mephisto")
            .map_or(0, |m| m.families.len());
        assert_eq!(makers[index].detail, text::maker_programs(EN, programs, 2));
        assert!(!makers[index].missing);
        let fidelity = makers
            .iter()
            .find(|r| r.name == "Fidelity")
            .expect("Fidelity");
        assert!(fidelity.missing);
        assert_eq!(
            view.items.last(),
            Some(&VintageItem::Note(text::not_affiliated(EN)))
        );

        picker.open_maker(index);
        let view = picker_view(EN, &picker, &draft, &installed);
        assert_eq!(view.screen, VintageScreen::Maker);
        assert_eq!(
            (view.title.as_str(), &view.status),
            ("Mephisto", &text::by_year(EN))
        );
        let headings: Vec<&str> = view
            .items
            .iter()
            .filter_map(|item| match item {
                VintageItem::Heading(h) => Some(h.as_str()),
                _ => None,
            })
            .collect();
        let not_on_card = text::not_on_card(EN, programs - 2);
        assert_eq!(headings, ["1985", "1987", not_on_card.as_str()]);
        let mephisto = rows(&view.items);
        assert_eq!(mephisto[0].name, "Amsterdam");
        assert_eq!(mephisto[1].name, "MM IV TurboKit", "its strongest version");
        assert_eq!(mephisto[1].side, RowSide::Versions(2));
        assert!(mephisto[2..].iter().all(|r| r.missing));
        assert!(picker.back(), "back to the makers");
        assert_eq!(picker.maker, None);
        assert!(!picker.back(), "then the picker closes");
    }

    #[test]
    fn the_recent_tab_keeps_a_row_whose_star_is_taken_away() {
        let installed = all();
        let mut draft = Preferences {
            vintage: "mm4".into(),
            vintage_recent: vec!["mm4".into(), "amsterd".into()],
            vintage_favourites: vec!["fexcelp".into(), "nonesuch".into()],
            ..Preferences::default()
        };
        let picker = Picker::open(&draft, &installed);
        assert_eq!(picker.tab, VintageTab::Recent);
        let view = picker_view(EN, &picker, &draft, &installed);
        let names: Vec<(&str, RowSide, bool)> = rows(&view.items)
            .iter()
            .map(|r| (r.name.as_str(), r.side, r.selected))
            .collect();
        let star = |set: &str, on| RowSide::Star {
            on,
            command: Command::ToggleFavourite(index(set).expect(set)),
        };
        assert_eq!(
            names,
            [
                ("Par Excellence", star("fexcelp", true), false),
                ("MM IV", star("mm4", false), true),
                ("Amsterdam", star("amsterd", false), false),
            ]
        );
        draft.toggle_favourite("fexcelp");
        let view = picker_view(EN, &picker, &draft, &installed);
        assert_eq!(
            rows(&view.items)[0].side,
            star("fexcelp", false),
            "still there"
        );
    }

    #[test]
    fn a_programs_versions_recommended_first() {
        let installed = all();
        let draft = Preferences {
            vintage: "sexpertb".into(),
            ..Preferences::default()
        };
        let mut picker = Picker::open(&draft, &installed);
        let parent = index("sexpertc").expect("Super Expert");
        picker.open_versions(parent, &installed);
        let view = picker_view(EN, &picker, &draft, &installed);
        assert_eq!(view.screen, VintageScreen::Versions);
        assert_eq!(view.title, "Super Expert");
        let versions: Vec<(&str, &str, &str, RowSide)> = rows(&view.items)
            .iter()
            .map(|r| (r.name.as_str(), r.detail.as_str(), r.elo.as_str(), r.side))
            .collect();
        let recommended = format!("1990 · {}", text::recommended(EN));
        assert_eq!(
            versions[..2],
            [
                ("C 3.6", recommended.as_str(), "≈2040", RowSide::None),
                ("C 3.0", "1990", "≈2040", RowSide::None),
            ]
        );
        assert!(versions.contains(&("B", "1988", "≈2010", RowSide::Chosen)));
        assert!(picker.back());
        assert_eq!(picker.family, None);
        // A program with a single version has no versions' screen.
        picker.open_versions(index("supercon").expect("supercon"), &installed);
        assert_eq!(picker.family, None);
    }

    /// B&P 25.2, as strong and newer, by two: its versions' list says so.
    #[test]
    fn a_version_by_other_hands_names_them() {
        let installed = all();
        let draft = Preferences::default();
        let mut picker = Picker::open(&draft, &installed);
        picker.open_versions(index("bup").expect("B&P"), &installed);
        let view = picker_view(EN, &picker, &draft, &installed);
        let details: Vec<(&str, &str)> = rows(&view.items)
            .iter()
            .map(|r| (r.name.as_str(), r.detail.as_str()))
            .collect();
        let newest = format!("2025 · U. Rathsman, L. Hjorth · {}", text::recommended(EN));
        assert_eq!(details[..2], [("25.2", newest.as_str()), ("B&P", "1985")]);
    }
}
