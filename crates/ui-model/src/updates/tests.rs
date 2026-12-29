use super::*;
use crate::{Found, Power, UpdateRequest, View, view};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::Settings;
use femtochess_core::shakmaty::{Board, Square};
use femtochess_platform::Capabilities;
use femtochess_update::{NewFile, NewFirmware, Offer, Version};

const EN: Language = Language::En;

const T: Duration = Duration::ZERO;

fn version(text: &str) -> Version {
    Version::parse(text).expect("a version")
}

/// Release 0.2.0: its firmware, Maia's new weights, two voices, a file withdrawn, the Dutch
/// voices offered.
fn release() -> Available {
    let file = |item: &str, path: &str, size| NewFile {
        item: item.into(),
        path: path.into(),
        size,
    };
    Available {
        release: version("0.2.0"),
        firmware: Some(NewFirmware {
            sha256: "1".repeat(64),
            version: version("0.2.0"),
            size: 13_885_488,
        }),
        files: vec![
            file(
                "Maia-3 5M",
                "engines/maia3/maia3-5m-int8.safetensors",
                5_363_496,
            ),
            file("English voices", "voices/en-al.opus", 812_000),
            file("English voices", "voices/en-al.json", 4_000),
        ],
        bytes: 13_885_488 + 5_363_496 + 812_000 + 4_000,
        removed: 1,
        offered: vec![Offer {
            id: "voice-nl".into(),
            title: "Dutch voices".into(),
            detail: "Christina, Dirk-Jan, Henri".into(),
            size: 2_400_000,
        }],
    }
}

fn ui() -> (Session, Ui) {
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    ui.found(Found::Firmware("0.1.0".into()));
    (Session::new(Settings::default()), ui)
}

/// The settings list's last row: Updates.
fn row(s: &Session, ui: &Ui) -> (String, String) {
    let View::Settings(list) = view(s, ui, "Maia", T) else {
        panic!("the settings")
    };
    let row = list.rows.last().expect("a row");
    assert_eq!(row.command, Command::OpenUpdates);
    (row.label.clone(), row.value.clone())
}

fn page(s: &Session, ui: &Ui) -> UpdatesView {
    match view(s, ui, "Maia", T) {
        View::Updates(page) => page,
        other => panic!("not the updates' page: {other:?}"),
    }
}

fn commands(actions: &[Action]) -> Vec<Command> {
    actions.iter().map(|a| a.command).collect()
}

/// The settings' last row: the firmware's version, and where its updates stand.
#[test]
fn the_row_says_the_version_and_where_the_updates_stand() {
    let (mut s, mut ui) = ui();
    ui.apply(&mut s, Command::OpenSettings, T);
    assert_eq!(
        row(&s, &ui),
        (text::updates(EN), text::updates_not_checked(EN, "0.1.0"))
    );
    for (state, value) in [
        (State::Checking, text::updates_checking(EN, "0.1.0")),
        (
            State::UpToDate {
                version: version("0.1.0"),
            },
            text::updates_up_to_date(EN, "0.1.0"),
        ),
        (
            State::Available(Box::new(release())),
            text::updates_available(EN, "0.2.0"),
        ),
        (
            State::Downloading {
                done: 9_000_000,
                total: 20_000_000,
                file: "voices/en-al.opus".into(),
            },
            text::updates_downloading(EN, &text::percent(EN, 45.0)),
        ),
        (
            State::Ready { firmware: true },
            text::updates_ready(EN, "0.2.0"),
        ),
        (
            State::Ready { firmware: false },
            text::updates_ready_files(EN),
        ),
        (
            State::Failed(Failure::Cut),
            text::updates_failed(EN, "0.1.0"),
        ),
    ] {
        ui.on_update(state, T);
        assert_eq!(row(&s, &ui).1, value);
    }
    // A release that only offers items: up to date.
    let mut offers = release();
    offers.firmware = None;
    offers.files.clear();
    offers.removed = 0;
    ui.on_update(State::Available(Box::new(offers)), T);
    assert_eq!(row(&s, &ui).1, text::updates_up_to_date(EN, "0.1.0"));
    // In French.
    ui.apply(&mut s, Command::SetLanguage(Language::Fr), T);
    ui.on_update(
        State::Downloading {
            done: 9_000_000,
            total: 20_000_000,
            file: String::new(),
        },
        T,
    );
    assert_eq!(
        row(&s, &ui).1,
        text::updates_downloading(Language::Fr, "45\u{a0}%")
    );
}

/// A release found: said on Home and under its Settings tile; its page lists what it brings,
/// the offered items to tick; the download asked with them.
#[test]
fn a_release_from_its_news_to_its_download() {
    let (mut s, mut ui) = ui();
    ui.on_update(
        State::Available(Box::new(release())),
        Duration::from_secs(5),
    );
    assert_eq!(
        ui.notice(Duration::from_secs(14)),
        Some(text::updates_notice(EN, "0.2.0").as_str())
    );
    assert_eq!(ui.notice(Duration::from_secs(15)), None, "for a while");
    let View::Home(home) = view(&s, &ui, "Maia", T) else {
        panic!("Home")
    };
    assert_eq!(home.tiles[5].detail, text::updates_available(EN, "0.2.0"));
    // The same release again: no news.
    ui.on_update(
        State::Available(Box::new(release())),
        Duration::from_secs(20),
    );
    assert_eq!(ui.notice(Duration::from_secs(21)), None);

    ui.apply(&mut s, Command::OpenSettings, T);
    ui.apply(&mut s, Command::OpenUpdates, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.title, text::updates(EN));
    assert_eq!(shown.headline, text::updates_release(EN, "0.2.0"));
    assert_eq!(shown.text, text::updates_text_available(EN, "0.1.0"));
    let rows: Vec<(&str, &str, Option<bool>)> = shown
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.value.as_str(), r.ticked))
        .collect();
    let mb = |megabytes, places| text::megabytes(EN, megabytes, places);
    assert_eq!(
        rows,
        [
            (
                text::updates_firmware_row(EN, "0.2.0").as_str(),
                mb(13.9, 1).as_str(),
                None
            ),
            (
                "Maia-3 5M",
                &format!("maia3-5m-int8.safetensors · {}", mb(5.4, 1)),
                None
            ),
            (
                "English voices",
                &format!("{} · {}", text::updates_files(EN, 2), mb(0.82, 2)),
                None
            ),
            (
                &text::updates_withdrawn(EN),
                &text::updates_removed(EN, 1),
                None
            ),
            (
                "Dutch voices",
                &format!("{} · Christina, Dirk-Jan, Henri", mb(2.4, 1)),
                Some(false)
            ),
        ]
    );
    assert_eq!(
        commands(&shown.actions),
        [Command::DownloadUpdate, Command::CheckUpdates]
    );
    let download = |megabytes| text::updates_download(EN, &mb(megabytes, 1));
    assert_eq!(shown.actions[0].label, download(20.1));
    // The Dutch voices taken: in the download, and its size.
    let tick = shown.rows[4].command.expect("its touch");
    ui.apply(&mut s, tick, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.rows[4].ticked, Some(true));
    assert_eq!(shown.actions[0].label, download(22.5));
    let applied = ui.apply(&mut s, Command::DownloadUpdate, T);
    assert_eq!(
        applied.update,
        [UpdateRequest::Download {
            accepted: vec!["voice-nl".into()]
        }]
    );
}

/// The download asked, with an item taken: its progress, its cancel; then the install, as the
/// player says.
#[test]
fn a_download_then_its_install() {
    let (mut s, mut ui) = ui();
    ui.on_update(State::Available(Box::new(release())), T);
    let tick = Command::ToggleOffer(0);
    for command in [Command::OpenUpdates, tick, Command::DownloadUpdate] {
        ui.apply(&mut s, command, T);
    }
    let mb = |megabytes| text::megabytes(EN, megabytes, 1);
    // Under way: its progress, Cancel.
    ui.on_update(
        State::Downloading {
            done: 3_100_000,
            total: 22_464_984,
            file: "engines/maia3/maia3-5m-int8.safetensors".into(),
        },
        T,
    );
    let shown = page(&s, &ui);
    assert_eq!(
        shown.headline,
        text::updates_downloading_release(EN, "0.2.0")
    );
    let progress = text::updates_progress(EN, &mb(3.1), &mb(22.5));
    assert_eq!(
        shown.text,
        format!("{progress} · maia3-5m-int8.safetensors")
    );
    assert!(shown.progress.is_some_and(|p| (p - 0.138).abs() < 0.001));
    assert_eq!(commands(&shown.actions), [Command::CancelUpdate]);
    // Ticks wait for the end; a check too.
    ui.apply(&mut s, tick, T);
    assert_eq!(page(&s, &ui).rows[4].ticked, Some(true));
    assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
    let applied = ui.apply(&mut s, Command::CancelUpdate, T);
    assert_eq!(applied.update, [UpdateRequest::Cancel]);
    // Ready: the install, as the player says; then the board restarts.
    ui.on_update(State::Ready { firmware: true }, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.headline, text::updates_ready_headline(EN, "0.2.0"));
    assert!(shown.rows.is_empty());
    assert_eq!(commands(&shown.actions), [Command::RestartToUpdate]);
    let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
    assert!(applied.install && applied.power.is_none());
    let shown = page(&s, &ui);
    assert_eq!(shown.headline, text::updates_installing(EN, "0.2.0"));
    assert!(shown.actions.is_empty());
    assert!(!ui.update_idle());
}

/// The card's new files alone: Restart to use them, which restarts the board.
#[test]
fn the_cards_files_alone_are_used_after_a_restart() {
    let (mut s, mut ui) = ui();
    ui.apply(&mut s, Command::OpenSettings, T);
    ui.apply(&mut s, Command::OpenUpdates, T);
    ui.on_update(State::Ready { firmware: false }, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.headline, text::updates_ready_files_headline(EN));
    assert_eq!(commands(&shown.actions), [Command::RestartToUpdate]);
    let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
    assert_eq!(applied.power, Some(Power::Restart));
    assert!(!applied.install);
}

/// Not checked, checked, a failure: the version, the check, what went wrong and the way to
/// try again; the sizes as the language writes them.
#[test]
fn checks_and_failures() {
    let (mut s, mut ui) = ui();
    ui.apply(&mut s, Command::OpenSettings, T);
    ui.apply(&mut s, Command::OpenUpdates, T);
    let shown = page(&s, &ui);
    assert_eq!(
        (shown.headline, shown.text),
        (
            text::updates_firmware(EN, "0.1.0"),
            text::updates_text_not_checked(EN)
        )
    );
    assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
    let applied = ui.apply(&mut s, Command::CheckUpdates, T);
    assert_eq!(applied.update, [UpdateRequest::Check]);
    ui.on_update(State::Checking, T);
    assert!(page(&s, &ui).actions.is_empty());
    ui.on_update(State::Failed(Failure::Offline), T);
    let shown = page(&s, &ui);
    assert!(shown.problem);
    assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
    assert_eq!(shown.actions[0].label, text::try_again(EN));
    ui.on_update(
        State::UpToDate {
            version: version("0.1.0"),
        },
        T,
    );
    assert_eq!(
        page(&s, &ui).text,
        text::updates_text_up_to_date(EN, "0.1.0")
    );
    // A download that failed: tried again.
    ui.on_update(State::Available(Box::new(release())), T);
    ui.on_update(
        State::Failed(Failure::Space {
            needed: 21_100_000,
            free: 900_000,
        }),
        T,
    );
    let shown = page(&s, &ui);
    assert_eq!(
        shown.text,
        text::update_failed_space(
            EN,
            &text::megabytes(EN, 21.1, 1),
            &text::megabytes(EN, 0.9, 2)
        )
    );
    assert_eq!(
        commands(&shown.actions),
        [Command::DownloadUpdate, Command::CheckUpdates]
    );
    assert_eq!(shown.actions[0].label, text::try_again(EN));
    assert_eq!(shown.rows.len(), 5, "what it was to bring");
    ui.on_update(State::Failed(Failure::File("voices/en-al.opus".into())), T);
    assert_eq!(
        page(&s, &ui).text,
        text::update_failed_file(EN, "en-al.opus")
    );
    ui.apply(&mut s, Command::SetLanguage(Language::De), T);
    ui.on_update(
        State::Failed(Failure::Space {
            needed: 21_100_000,
            free: 900_000,
        }),
        T,
    );
    assert_eq!(
        page(&s, &ui).text,
        text::update_failed_space(Language::De, "21,1\u{a0}MB", "0,90\u{a0}MB")
    );
}

/// Without Wi-Fi, no check (the row still says the version); without a card, no download;
/// during a game, neither, nor an install.
#[test]
fn what_the_device_or_the_game_does_not_allow() {
    let (mut s, mut ui) = ui();
    let mut capabilities: Capabilities = crate::device::everything();
    capabilities.set(Part::Wifi, false);
    ui.set_capabilities(capabilities.clone());
    ui.apply(&mut s, Command::OpenSettings, T);
    assert_eq!(row(&s, &ui).1, text::updates_not_checked(EN, "0.1.0"));
    ui.apply(&mut s, Command::OpenUpdates, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.text, text::part_absent(EN, Part::Wifi));
    assert!(shown.actions.is_empty());
    assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
    // No card: the check, not the download.
    capabilities.set(Part::Wifi, true);
    capabilities.set(Part::Card, false);
    ui.set_capabilities(capabilities);
    ui.on_update(State::Available(Box::new(release())), T);
    let shown = page(&s, &ui);
    assert_eq!(shown.text, text::part_absent(EN, Part::Card));
    assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
    assert!(
        ui.apply(&mut s, Command::DownloadUpdate, T)
            .update
            .is_empty()
    );
    // A game in progress: nothing until it is over.
    ui.set_capabilities(crate::device::everything());
    let board = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
    s.on_board(&board(&Board::new()), T);
    let mut moved = Board::new();
    if let Some(pawn) = moved.remove_piece_at(Square::E2) {
        moved.set_piece_at(Square::E4, pawn);
    }
    s.on_board(&board(&moved), Duration::from_secs(1));
    assert!(ui.game_in_progress(&s));
    let shown = page(&s, &ui);
    assert_eq!(shown.text, text::updates_after_the_game(EN));
    assert!(shown.actions.is_empty());
    assert!(
        ui.apply(&mut s, Command::DownloadUpdate, T)
            .update
            .is_empty()
    );
    assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
    ui.on_update(State::Ready { firmware: true }, T);
    let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
    assert!(!applied.install);
    assert_eq!(*ui.update_state(), State::Ready { firmware: true });
}

/// After an update: said on Home, for a while.
#[test]
fn an_update_done_is_said_on_home() {
    let (s, mut ui) = ui();
    ui.updated("0.2.0", T);
    let View::Home(home) = view(&s, &ui, "Maia", Duration::from_secs(9)) else {
        panic!("Home")
    };
    assert_eq!(home.notice, text::updates_updated(EN, "0.2.0"));
    assert_eq!(home.tiles[5].detail, text::settings_detail(EN));
}

/// The board's own screen while it writes a new firmware: in the preferences' language,
/// English for a code it does not have; its bar where the board says.
#[test]
fn the_install_screen_speaks_the_preferences_language() {
    let View::Updates(fr) = installing_view("fr", "0.2.0", 0.0) else {
        panic!("the updates' page")
    };
    assert_eq!(fr.headline, text::updates_installing(Language::Fr, "0.2.0"));
    assert_eq!(fr.text, text::updates_text_writing(Language::Fr));
    assert_eq!(fr.progress, Some(0.0));
    assert!(fr.actions.is_empty() && fr.rows.is_empty() && !fr.problem);
    let View::Updates(en) = installing_view("xx", "0.2.0", 2.0) else {
        panic!("the updates' page")
    };
    assert_eq!(en.headline, text::updates_installing(EN, "0.2.0"));
    assert_eq!(en.text, text::updates_text_writing(EN));
    assert_eq!(en.progress, Some(1.0));
}

/// A firmware the board did not install, or went back from: said on Home and on the page.
#[test]
fn a_failed_install_is_said_on_home_and_on_the_page() {
    let (mut s, mut ui) = ui();
    ui.install_failed(T);
    let View::Home(home) = view(&s, &ui, "Maia", Duration::from_secs(9)) else {
        panic!("Home")
    };
    assert_eq!(home.notice, failed(EN, &Failure::Install));
    ui.apply(&mut s, Command::OpenUpdates, T);
    let shown = page(&s, &ui);
    assert_eq!(shown.text, failed(EN, &Failure::Install));
    assert!(shown.problem);
}

#[test]
fn firmware_needs_external_power_at_download_and_install() {
    use crate::HostEvent;
    use femtochess_platform::battery::{Battery, Level, Reading, Supply};
    let (mut s, mut ui) = ui();
    let power = |supply| {
        HostEvent::Battery(Battery::Connected(Reading {
            supply,
            millivolts: 3900,
            milliamps: 200,
        }))
    };
    ui.on_update(State::Available(Box::new(release())), T);
    ui.apply(&mut s, Command::OpenUpdates, T);
    ui.on(&mut s, power(Supply::Battery(Level::Good)), T);
    assert!(!commands(&page(&s, &ui).actions).contains(&Command::DownloadUpdate));
    assert!(
        ui.apply(&mut s, Command::DownloadUpdate, T)
            .update
            .is_empty()
    );
    ui.on(&mut s, power(Supply::External), T);
    assert!(
        !ui.apply(&mut s, Command::DownloadUpdate, T)
            .update
            .is_empty()
    );
    ui.on_update(State::Ready { firmware: true }, T);
    ui.on(&mut s, power(Supply::Battery(Level::Medium)), T);
    assert!(!ui.apply(&mut s, Command::RestartToUpdate, T).install);
    ui.on(&mut s, power(Supply::Charging), T);
    assert!(ui.apply(&mut s, Command::RestartToUpdate, T).install);
}
