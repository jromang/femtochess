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
    let (others, groups) = makers
        .split_last()
        .expect("the catalogue includes singletons");
    assert!(others.name.is_empty());
    for maker in groups {
        assert!(!maker.name.is_empty() && maker.families.len() > 1);
    }
    for [first, second] in groups.array_windows() {
        assert!(
            first.families.len() > second.families.len()
                || (first.families.len() == second.families.len() && first.name < second.name)
        );
    }
    let sets: Vec<&str> = others
        .families
        .iter()
        .map(|&f| PROGRAMS[families()[f].parent].set)
        .collect();
    assert!(sets.contains(&"turochamp"), "{sets:?}");
    let commodore = makers
        .iter()
        .find(|maker| maker.name == "Commodore")
        .expect("Chessmate and VIC-20 Sargon II share a maker");
    for set in ["chmate", "vicsarg2"] {
        let family = family_of(set);
        assert!(commodore.families.iter().any(|&f| &families()[f] == family));
    }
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
