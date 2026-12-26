//! The updates: a release found, downloaded and installed as the player says; what a new firmware
//! says and confirms.

use std::time::Duration;

use femtochess_app::{CONFIRM_AFTER, POWER_DELAY};
use femtochess_core::shakmaty::Board;
use femtochess_platform::WallClock;
use femtochess_sdpack::hex;
use femtochess_ui_model::{Command, Power, UpdateState, View, text};
use sha2::{Digest, Sha256};

use crate::support::{
    Card, DEC_15_2330, Device, FakeUpdate, IMAGE, NOTES, Releases, Setup, TestClock, connected,
    updating,
};

pub(crate) fn available(state: &UpdateState) -> bool {
    matches!(state, UpdateState::Available(_))
}

/// With Wi-Fi up, the application looks for a release by itself, once that day; the player
/// downloads it from Settings › Updates, then says to install it: the firmware is installed and
/// the board restarts.
#[test]
fn a_release_found_downloaded_and_installed_as_the_player_says() {
    let card = Card::new("update");
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.1.0");
    let mut device = connected(updating(&card, &releases, &firmware), &releases);
    let language = device.ui().language();
    assert_eq!(device.version(), "0.1.0");
    device.tick();
    device.until_update(available);
    assert_eq!(
        device.ui().notice(device.now()),
        Some(text::updates_notice(language, "0.2.0").as_str())
    );
    // Not again that day.
    let asked = releases.asked();
    device.ticks(5);
    assert_eq!(releases.asked(), asked);
    // Downloaded from the settings.
    device.touch(Command::OpenSettings);
    device.touch(Command::OpenUpdates);
    let View::Updates(page) = device.view() else {
        panic!("the updates' page")
    };
    assert_eq!(page.headline, text::updates_release(language, "0.2.0"));
    // The card has no record: the release's notes are offered; taken.
    let rows: Vec<(&str, Option<bool>)> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.ticked))
        .collect();
    let image = text::updates_firmware_row(language, "0.2.0");
    assert_eq!(
        rows,
        [(image.as_str(), None), ("Release notes", Some(false))]
    );
    device.touch(Command::ToggleOffer(0));
    device.touch(Command::DownloadUpdate);
    device.until_update(|state| *state == UpdateState::Ready { firmware: true });
    let files = card.files();
    assert_eq!(files["update/femtochess.bin"], IMAGE);
    assert_eq!(files["books/notes.txt"], NOTES);
    assert!(files.contains_key("femtochess/pack.json"), "its record");
    // Installed as the player says, its screen drawn first; then the board restarts.
    device.touch(Command::RestartToUpdate);
    assert_eq!(*device.ui().update_state(), UpdateState::Installing);
    device.tick();
    assert!(firmware.asked().is_empty());
    device.tick();
    let sha256 = hex(&Sha256::digest(IMAGE));
    let asked = format!("install update/femtochess.bin 0.2.0 {sha256}");
    assert_eq!(firmware.asked(), [asked]);
    assert_eq!(device.power(), Some(Power::Restart));
    assert_eq!(device.power_due(), None, "its notice first");
    device.pass(POWER_DELAY);
    assert_eq!(device.power_due(), Some(Power::Restart));
}

/// A check made less than a day before this start: none by itself until a day has passed.
#[test]
fn no_check_by_itself_twice_a_day() {
    let card = Card::new("update-day");
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.1.0");
    let first = updating(&card, &releases, &firmware);
    let store = first.store.clone();
    let mut clock = first.clock.clone();
    let on = |clock: &TestClock| {
        let mut setup = updating(&card, &releases, &firmware).store(&store);
        setup.clock = clock.clone();
        setup
    };
    let mut device = connected(first, &releases);
    device.tick();
    device.until_update(available);
    drop(device);

    clock.set(DEC_15_2330 + 3600).expect("set");
    let releases = Releases::publish();
    let mut device = connected(on(&clock), &releases);
    device.ticks(5);
    assert_eq!(releases.asked(), 0);
    assert_eq!(*device.ui().update_state(), UpdateState::Idle);
    drop(device);

    // A day later: checked.
    clock.set(DEC_15_2330 + 86_400).expect("set");
    let mut device = connected(on(&clock), &releases);
    device.tick();
    device.until_update(available);
}

/// A new firmware's first start: said once, and confirmed after a while; the next start says
/// nothing, and is confirmed after a while too (a board's rescue counts it as one that did not
/// fail), the version kept as it was.
#[test]
fn a_new_firmware_is_said_once_and_confirmed_after_a_while() {
    let card = Card::new("update-confirm");
    let store = Setup::on(&card).store;
    let ran = |update: &FakeUpdate| {
        let mut setup = Setup::on(&card).store(&store);
        setup.update = Some(Box::new(update.clone()));
        let mut device = setup.start();
        let notice = device.ui().notice(device.now()).map(str::to_string);
        device.tick();
        assert!(update.asked().is_empty(), "not yet");
        device.pass(CONFIRM_AFTER);
        device.tick();
        assert_eq!(update.asked(), ["confirm"]);
        notice
    };
    assert_eq!(ran(&FakeUpdate::of("0.0.9")), None, "the first ever");
    let language = Setup::on(&card).start().ui().language();
    assert_eq!(
        ran(&FakeUpdate::of("0.1.0")),
        Some(text::updates_updated(language, "0.1.0"))
    );
    for _ in 0..2 {
        assert_eq!(ran(&FakeUpdate::of("0.1.0")), None);
    }
}

/// A new firmware switched off before it is confirmed is still new at its next start.
#[test]
fn a_new_firmware_is_said_again_until_it_is_confirmed() {
    let card = Card::new("update-unconfirmed");
    let store = Setup::on(&card).store;
    let start = |version| {
        let mut setup = Setup::on(&card).store(&store);
        setup.update = Some(Box::new(FakeUpdate::of(version)));
        setup.start()
    };
    let mut old = start("0.0.9");
    old.pass(CONFIRM_AFTER);
    for _ in 0..2 {
        let mut new = start("0.1.0");
        new.pass(CONFIRM_AFTER.saturating_sub(Duration::from_secs(1)));
        assert!(new.ui().notice(Duration::ZERO).is_some());
    }
}

/// An install the board did not make (or a firmware it went back from): Home and the updates'
/// page say so, once.
#[test]
fn a_failed_install_is_said_once() {
    let card = Card::new("update-failed-install");
    let mut setup = Setup::without_board(&card);
    setup.update = Some(Box::new(FakeUpdate::after_a_failure("0.1.0")));
    let device = setup.start();
    let failure = femtochess_update::Failure::Install;
    let said = device.ui().language().text(failure.id());
    assert_eq!(device.ui().notice(device.now()), Some(said.as_str()));
    assert_eq!(*device.ui().update_state(), UpdateState::Failed(failure));
}

/// The day's check waits for the end of the game: none by itself while one is played.
#[test]
fn no_check_by_itself_during_a_game() {
    let card = Card::new("update-game");
    card.add_engines();
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.1.0");
    let mut device = connected(updating(&card, &releases, &firmware), &releases);
    device.show(&Board::new());
    device.play("e2e4");
    device.until(Device::engine_moved);
    assert_eq!(releases.asked(), 0);
    assert_eq!(*device.ui().update_state(), UpdateState::Idle);
    device.end_the_game();
    device.tick();
    device.until_update(available);
}

/// A device that cannot install what it downloaded says so, and does not restart.
#[test]
fn an_install_that_fails_is_said_and_nothing_restarts() {
    let card = Card::new("update-no-install");
    let releases = Releases::publish();
    let firmware = FakeUpdate::that_installs_nothing("0.1.0");
    let mut device = connected(updating(&card, &releases, &firmware), &releases);
    device.tick();
    device.until_update(available);
    for command in [
        Command::OpenSettings,
        Command::OpenUpdates,
        Command::DownloadUpdate,
    ] {
        device.touch(command);
    }
    device.until_update(|state| *state == UpdateState::Ready { firmware: true });
    device.touch(Command::RestartToUpdate);
    device.ticks(2);
    assert_eq!(firmware.asked().len(), 1, "{:?}", firmware.asked());
    let failure = femtochess_update::Failure::Install;
    assert_eq!(*device.ui().update_state(), UpdateState::Failed(failure));
    assert_eq!(device.power(), None);
}
