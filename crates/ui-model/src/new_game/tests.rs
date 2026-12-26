use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::preferences::{
    CADENCES, ColorChoice, Opponent, Pace, Preferences, VINTAGE, vintage_levels,
};
use femtochess_core::session::{Session, Settings};
use femtochess_core::shakmaty::{Board, Color};

use crate::{
    Command, Found, Language, NewGameView, RowSide, Ui, View, VintageItem, VintageModule,
    VintageRow, VintageScreen, VintageTab, VintageView, cadence, text, view,
};

const EN: Language = Language::En;

fn new_game(s: &Session, ui: &Ui) -> NewGameView {
    match view(s, ui, "Maia", Duration::ZERO) {
        View::NewGame(v) => v,
        other => panic!("not the New game screen: {other:?}"),
    }
}

fn picker(s: &Session, ui: &Ui) -> VintageView {
    match view(s, ui, "Maia", Duration::ZERO) {
        View::Vintage(v) => v,
        other => panic!("not the picker: {other:?}"),
    }
}

/// The command of the picker's row named `name`.
fn row_command(v: &VintageView, name: &str) -> Command {
    v.items
        .iter()
        .find_map(|item| match item {
            VintageItem::Row(row) if row.name == name => Some(row.command),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {name} in {v:?}"))
}

#[test]
fn new_game_cycles_verified_modules_and_remembers_an_empty_slot() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences {
            opponent: Opponent::Vintage,
            vintage: "mm4".into(),
            ..Default::default()
        },
        vec![Opponent::Vintage],
        1,
    );
    ui.found(Found::Vintages(vec!["mm4".into()]));
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenNewGame, t);
    assert!(new_game(&s, &ui).program_module.is_empty());
    ui.found(Found::VintageModules(vec![
        VintageModule {
            host: "mm4",
            set: "hg440",
            name: "HG 440",
            automatic: true,
        },
        VintageModule {
            host: "mm5",
            set: "hg550",
            name: "HG 550",
            automatic: true,
        },
    ]));
    assert!(new_game(&s, &ui).program_module.contains("HG 440"));
    ui.apply(&mut s, Command::NextVintageModule, t);
    assert_eq!(
        new_game(&s, &ui).program_module,
        text::vintage_no_module(EN)
    );
    assert_eq!(ui.preferences().vintage_module, "auto");
    ui.apply(&mut s, Command::Start, t);
    assert_eq!(ui.preferences().vintage_module, "none");
    ui.apply(&mut s, Command::OpenNewGame, t);
    ui.apply(&mut s, Command::NextVintageModule, t);
    assert!(new_game(&s, &ui).program_module.contains("HG 440"));
    ui.apply(&mut s, Command::Start, t);
    assert_eq!(ui.preferences().vintage_module, "hg440");
}

#[test]
fn the_vintage_opponent_shows_its_program_on_a_card_that_opens_the_picker() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences::default(),
        vec![Opponent::HumanLike, Opponent::Vintage],
        1,
    );
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenNewGame, t);
    let v = new_game(&s, &ui);
    assert_eq!((v.program.as_str(), v.machine.is_none()), ("", true));
    assert!(v.opponents[2].enabled && !v.opponents[1].enabled);
    ui.apply(&mut s, Command::Opponent(Opponent::Vintage), t);
    let v = new_game(&s, &ui);
    let card = v.machine.expect("the machine's card");
    assert_eq!(
        (card.name.as_str(), card.detail.as_str(), card.elo.as_str()),
        ("Turochamp", "1948 · A. Turing, D. Champernowne", "")
    );
    assert_eq!(
        (card.side, card.command),
        (RowSide::More, Command::OpenVintagePicker)
    );
    assert_eq!(v.program_level, "", "Turochamp has no levels");
    assert_eq!(v.program_note, text::vintage_about(EN, "turochamp"));

    // Nothing chosen yet: the picker opens on the Strength tab; the Recent tab says why.
    ui.apply(&mut s, Command::OpenVintagePicker, t);
    let p = picker(&s, &ui);
    assert!(p.tabs[1].selected);
    assert_eq!(
        (p.title, p.status),
        (text::vintage(EN), text::on_card(EN, 2))
    );
    ui.apply(&mut s, Command::VintageTab(VintageTab::Recent), t);
    assert_eq!(
        picker(&s, &ui).items,
        [VintageItem::Note(text::no_recent(EN))]
    );
    ui.apply(&mut s, Command::VintageTab(VintageTab::Strength), t);
    let command = row_command(&picker(&s, &ui), "MicroChess");
    let applied = ui.apply(&mut s, command, t);
    assert!(
        applied.preferences_changed,
        "the recent ones are kept at once"
    );
    let v = new_game(&s, &ui);
    assert_eq!(v.machine.map(|m| m.name), Some("MicroChess".to_string()));
    assert_eq!(
        (v.program_level, v.program_pace),
        (
            text::level_number(EN, 3),
            text::vintage_pace(EN, Pace::Move(100))
        )
    );
    for _ in 0..3 {
        ui.apply(&mut s, Command::Weaker, t);
    }
    let v = new_game(&s, &ui);
    assert_eq!(
        (v.program_level, v.program_pace),
        (
            text::level_number(EN, 1),
            text::vintage_pace(EN, Pace::Move(3))
        )
    );
    let applied = ui.apply(&mut s, Command::Start, t);
    assert!(applied.preferences_changed);
    let prefs = ui.preferences();
    assert_eq!(prefs.opponent, Opponent::Vintage);
    assert_eq!(
        (prefs.vintage.as_str(), prefs.vintage_level),
        ("microchess", 1)
    );
    assert_eq!(prefs.vintage_recent, ["microchess"]);
}

/// Back goes up a level: a program's versions, a maker's programs, the tabs, New game.
/// A star is kept even when no game starts.
#[test]
fn the_picker_goes_back_a_level_at_a_time() {
    let mut s = Session::new(Settings::default());
    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "mm4".into(),
        vintage_recent: vec!["mm4".into()],
        ..Preferences::default()
    };
    let mut ui = Ui::new(prefs, vec![Opponent::Vintage], 1);
    ui.found(Found::Vintages(
        VINTAGE
            .iter()
            .map(std::string::ToString::to_string)
            .collect(),
    ));
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenNewGame, t);
    ui.apply(&mut s, Command::OpenVintagePicker, t);
    let p = picker(&s, &ui);
    assert!(p.tabs[0].selected, "on the Recent tab");
    let mm4 = femtochess_core::vintage::PROGRAMS
        .iter()
        .position(|p| p.set == "mm4")
        .expect("MM IV");
    let applied = ui.apply(&mut s, Command::ToggleFavourite(mm4), t);
    assert!(applied.preferences_changed);
    assert_eq!(ui.preferences().vintage_favourites, ["mm4"]);

    ui.apply(&mut s, Command::VintageTab(VintageTab::Maker), t);
    let command = row_command(&picker(&s, &ui), "Mephisto");
    ui.apply(&mut s, command, t);
    let p = picker(&s, &ui);
    assert_eq!(
        (p.screen, p.title.as_str()),
        (VintageScreen::Maker, "Mephisto")
    );
    let command = row_command(&p, "MM IV TurboKit");
    ui.apply(&mut s, command, t);
    let p = picker(&s, &ui);
    assert_eq!(
        (p.screen, p.title.as_str()),
        (VintageScreen::Versions, "MM IV")
    );
    ui.apply(&mut s, Command::CloseVintagePicker, t);
    assert_eq!(picker(&s, &ui).screen, VintageScreen::Maker);
    ui.apply(&mut s, Command::CloseVintagePicker, t);
    let p = picker(&s, &ui);
    assert!(p.screen == VintageScreen::Tabs && p.tabs[2].selected);
    ui.apply(&mut s, Command::CloseVintagePicker, t);
    new_game(&s, &ui);

    // A version chosen: back on New game with it.
    ui.apply(&mut s, Command::OpenVintagePicker, t);
    ui.apply(&mut s, Command::VintageTab(VintageTab::Strength), t);
    let p = picker(&s, &ui);
    ui.apply(&mut s, row_command(&p, "MM IV TurboKit"), t);
    let command = row_command(&picker(&s, &ui), "MM IV");
    ui.apply(&mut s, command, t);
    let v = new_game(&s, &ui);
    assert_eq!(v.machine.map(|m| m.name), Some("MM IV".to_string()));
    ui.apply(&mut s, Command::CloseNewGame, t);
    assert_eq!(ui.preferences().vintage_favourites, ["mm4"], "kept");
}

/// Every vintage program has its own name and, but Turochamp, its levels.
#[test]
fn every_vintage_program_has_a_name_and_levels() {
    let text = |set| (text::vintage_name(set), text::vintage_about(EN, set));
    let turochamp = text("turochamp");
    for program in &VINTAGE[1..] {
        assert_ne!(text(program), turochamp, "{program} has no name");
        assert!(
            !vintage_levels(program).is_empty(),
            "{program} has no levels"
        );
    }
}

#[test]
fn a_machine_without_its_rom_is_offered_greyed_and_cannot_start() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences::default(),
        vec![Opponent::HumanLike, Opponent::Vintage],
        1,
    );
    // Only MM V's ROM on the card.
    ui.found(Found::Vintages(
        ["turochamp", "microchess", "mm5"]
            .map(String::from)
            .to_vec(),
    ));
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenNewGame, t);
    ui.apply(&mut s, Command::Opponent(Opponent::Vintage), t);
    ui.apply(&mut s, Command::OpenVintagePicker, t);
    ui.apply(&mut s, Command::VintageTab(VintageTab::Maker), t);
    let command = row_command(&picker(&s, &ui), "Mephisto");
    ui.apply(&mut s, command, t);
    // MM V, then the others greyed.
    let p = picker(&s, &ui);
    let rows: Vec<&VintageRow> = p
        .items
        .iter()
        .filter_map(|item| match item {
            VintageItem::Row(row) => Some(row),
            _ => None,
        })
        .collect();
    assert_eq!((rows[0].name.as_str(), rows[0].missing), ("MM V", false));
    assert!(rows[1..].iter().all(|r| r.missing));
    ui.apply(&mut s, row_command(&p, "Rebel 5.0"), t);
    let v = new_game(&s, &ui);
    let card = v.machine.expect("the machine's card");
    assert_eq!((card.name.as_str(), card.missing), ("Rebel 5.0", true));
    assert!(v.program_missing && !v.can_start);
    assert_eq!(v.program_note, text::rom_missing(EN));
    assert_eq!(v.program_level, "", "no level without the program");
    let applied = ui.apply(&mut s, Command::Start, t);
    assert!(!applied.preferences_changed && applied.effects.is_empty());
    new_game(&s, &ui);
    assert!(
        ui.preferences().vintage_recent.is_empty(),
        "not among the recent ones"
    );
}

/// A vintage game's clocks are its machine's, from its level: a time a move, a game, a
/// number of moves in a time; the cadence chosen for the other opponents is kept.
#[test]
fn a_vintage_game_keeps_its_machines_clocks() {
    let minutes = |m: u64| Duration::from_secs(m * 60);
    let cases = [
        ("mm5", 1, Cadence::MoveTime(Duration::from_secs(5))),
        (
            "mm5",
            7,
            Cadence::Game(TimeControl {
                base: minutes(5),
                increment: Duration::ZERO,
            }),
        ),
        (
            "mm4a",
            11,
            Cadence::Tournament {
                moves: 40,
                base: minutes(120),
                then: minutes(120),
                increment: Duration::ZERO,
            },
        ),
    ];
    for (program, level, expected) in cases {
        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: program.to_string(),
            vintage_level: level,
            ..Preferences::default()
        };
        let chosen = prefs.cadence;
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Vintage], 1);
        ui.found(Found::Vintages(
            ["turochamp", "microchess", program]
                .map(String::from)
                .to_vec(),
        ));
        let t = Duration::ZERO;
        ui.apply(&mut s, Command::OpenNewGame, t);
        ui.apply(&mut s, Command::Start, t);
        assert_eq!(s.settings().cadence, expected, "{program} level {level}");
        assert_eq!(ui.preferences().cadence, chosen, "the chosen cadence kept");
    }
}

#[test]
fn the_strong_opponent_is_gaia_at_full_strength() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(
        Preferences::default(),
        vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage],
        1,
    );
    let t = Duration::ZERO;
    ui.apply(&mut s, Command::OpenNewGame, t);
    ui.apply(&mut s, Command::Opponent(Opponent::Strong), t);
    let draft = |ui: &Ui| ui.stack.new_game.as_ref().map(|open| open.draft.clone());
    let before = draft(&ui);
    // Nothing to change: no level, no Elo, no other program.
    for c in [
        Command::Weaker,
        Command::Stronger,
        Command::OpenVintagePicker,
    ] {
        ui.apply(&mut s, c, t);
    }
    assert_eq!(draft(&ui), before);
    let View::NewGame(v) = view(&s, &ui, "Gaia", t) else {
        panic!("new game")
    };
    assert!(v.opponents[1].selected && v.opponents[1].enabled);
    assert_eq!(v.program, "Gaia");
    assert_eq!(v.program_detail, text::gaia_about(EN));
    assert_eq!((v.program_level.as_str(), v.machine), ("", None));
    assert!(v.can_start);
}

#[test]
fn the_new_game_screen_keeps_its_choices() {
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 7);
    let t = Duration::from_millis;
    s.on_board(
        &codes_from_board(&Board::new(), Orientation::WhiteBottom),
        t(0),
    );

    ui.apply(&mut s, Command::OpenNewGame, t(10));
    for c in [
        Command::Weaker,
        Command::Weaker,
        Command::Weaker,
        Command::Weaker,
    ] {
        ui.apply(&mut s, c, t(20));
    }
    ui.apply(&mut s, Command::Opponent(Opponent::Strong), t(30));
    ui.apply(&mut s, Command::Color(ColorChoice::Black), t(40));
    // The clock screen: a tournament.
    ui.apply(&mut s, Command::OpenClock, t(50));
    ui.apply(&mut s, Command::ClockMode(1), t(51));
    let View::Clock(c) = view(&s, &ui, "Maia", t(51)) else {
        panic!("clock view")
    };
    assert_eq!((c.tiles.len(), c.columns), (9, 3));
    assert_eq!(
        (c.tiles[6].label.as_str(), c.tiles[6].sub.as_str()),
        ("40/90'", "+30' · +30s")
    );
    ui.apply(&mut s, Command::PickClock(6), t(52));
    let View::NewGame(v) = view(&s, &ui, "Maia", t(60)) else {
        panic!("new game view")
    };
    assert_eq!(
        (v.elo.as_str(), v.time_control.as_str()),
        ("1100", "40/90+30")
    );
    let tournament = CADENCES[1][6];
    assert_eq!(v.clock_label, cadence::summary(EN, tournament).0);
    assert!(
        v.opponents[0].selected && !v.opponents[1].enabled,
        "strong is not available"
    );
    assert!(v.colors[2].selected);

    let applied = ui.apply(&mut s, Command::Start, t(70));
    assert!(applied.preferences_changed);
    assert_eq!(s.human(), Color::Black);
    assert_eq!(s.settings().cadence.text(), "40/90/30+30");
    assert_eq!(ui.preferences().elo, 1100);
    assert!(!matches!(view(&s, &ui, "Maia", t(80)), View::NewGame(_)));

    ui.apply(&mut s, Command::OpenNewGame, t(90));
    ui.apply(&mut s, Command::SetElo(2580), t(91));
    ui.apply(&mut s, Command::CloseNewGame, t(92));
    assert_eq!(ui.preferences().elo, 1100, "closing keeps the old choices");
}
