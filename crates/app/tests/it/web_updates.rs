//! The updates from the browser: the screen's own plan, which only the device installs.

use femtochess_core::shakmaty::Board;
use femtochess_ui_model::{Command, Language, UpdateFailure, UpdateState, View};
use femtochess_web::Outcome;
use femtochess_web::api::{Answer, Command as Asked, Question, Reply, Updates, WebError};

use crate::support::{
    Card, Device, FakeUpdate, IMAGE, NOTES, Releases, Setup, connected, updating,
};
use crate::updates::available;

/// A device that looks for releases only when asked.
fn updater<'a>(card: &'a Card, releases: &Releases, firmware: &FakeUpdate) -> Setup<'a> {
    let mut setup = updating(card, releases, firmware);
    setup.config.updates.automatic = false;
    setup
}

/// The updates, as a French browser shows them.
fn status(device: &mut Device) -> Updates {
    let question = Question::Updates {
        page: 0,
        language: "fr".into(),
    };
    match device.ask(question) {
        Ok(Answer::Updates(updates)) => *updates,
        other => panic!("no updates: {other:?}"),
    }
}

/// A command on the release's plan as it stands.
fn change(device: &mut Device, command: impl Fn(u32) -> Asked) -> Outcome {
    let command = command(device.ui().update_revision());
    device.order(command)
}

fn open(revision: u32) -> Asked {
    Asked::OpenUpdates { revision }
}

fn check(revision: u32) -> Asked {
    Asked::CheckUpdates { revision }
}

fn download(revision: u32) -> Asked {
    Asked::DownloadUpdate { revision }
}

fn cancel(revision: u32) -> Asked {
    Asked::CancelUpdate { revision }
}

/// Takes the first item offered.
fn take(revision: u32) -> Asked {
    Asked::ChooseOffer {
        revision,
        offer: 0,
        selected: true,
    }
}

fn failed(failure: UpdateFailure) -> impl Fn(&UpdateState) -> bool {
    move |state| *state == UpdateState::Failed(failure.clone())
}

#[test]
fn checking_an_installed_item_proposes_a_signed_repair_without_overwriting_user_files() {
    use femtochess_web::api::Verification;
    let card = Card::new("web-verify");
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.2.0");
    let path = "books/notes.txt";
    let extra = "books/personal.bin";
    card.write(path, NOTES);
    card.write(extra, b"private");
    let mut device = connected(updater(&card, &releases, &firmware), &releases);
    let current = |state: &UpdateState| matches!(state, UpdateState::UpToDate { .. });
    let verify = |revision| Asked::VerifyItem {
        revision,
        id: "notes".into(),
    };
    assert_eq!(change(&mut device, check), Ok(Reply::Done));
    device.until_update(current);
    let list = status(&mut device).installed;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].size, NOTES.len() as u64);
    assert_eq!(list[0].status, Verification::Unchecked);
    assert_eq!(
        change(&mut device, |revision| Asked::VerifyItem {
            revision,
            id: extra.into()
        }),
        Err(WebError::NotOffered)
    );
    assert_eq!(change(&mut device, verify), Ok(Reply::Done));
    device.until_update(current);
    assert_eq!(
        status(&mut device).installed[0].status,
        Verification::Matches
    );
    let mut damaged = NOTES.to_vec();
    damaged.reverse();
    card.write(path, &damaged);
    let before = releases.asked();
    let revision = device.ui().update_revision();
    assert_eq!(device.order(verify(revision)), Ok(Reply::Done));
    assert_eq!(device.order(verify(revision)), Err(WebError::StaleUpdate));
    device.until_update(available);
    assert_eq!(
        status(&mut device).installed[0].status,
        Verification::Repair
    );
    assert_eq!(releases.asked(), before);
    assert_eq!(card.files()[path], damaged);
    assert_eq!(change(&mut device, download), Ok(Reply::Done));
    device.until_update(|state| *state == UpdateState::Ready { firmware: false });
    let files = card.files();
    assert_eq!(files[path], NOTES);
    assert_eq!(files[extra], b"private");
    assert!(!files.contains_key("update/femtochess.bin"));
}

#[test]
fn web_updates_share_the_selection_and_stop_before_restart() {
    let card = Card::new("web-update");
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.1.0");
    let mut device = connected(updater(&card, &releases, &firmware), &releases);
    device.ticks(2);
    assert_eq!(releases.asked(), 0, "not by itself");
    let initial = status(&mut device);
    assert_eq!(initial.version, "0.1.0");
    assert_eq!(
        initial.check,
        Some(femtochess_ui_model::text::updates_check_now(Language::Fr))
    );
    assert_eq!(device.ui().language(), Language::En);
    let seen = device.ui().update_revision();
    assert_eq!(device.order(check(seen)), Ok(Reply::Done));
    assert_eq!(device.order(check(seen)), Err(WebError::StaleUpdate));
    device.until_update(available);

    // A failed recheck must not allow a download against the previous plan.
    let url = Releases::signature_url();
    let signature = releases.serve(&url, &[0; 64]).expect("a signature");
    assert_eq!(change(&mut device, check), Ok(Reply::Done));
    device.until_update(failed(UpdateFailure::Signature));
    let refused = status(&mut device);
    assert!(refused.problem);
    assert_eq!(refused.download, None);
    assert_eq!(change(&mut device, download), Err(WebError::StaleUpdate));
    releases.serve(&url, &signature);
    assert_eq!(change(&mut device, check), Ok(Reply::Done));
    device.until_update(available);
    assert_eq!(status(&mut device).rows[1].selected, Some(false));
    let stale = download(device.ui().update_revision());
    device.touch(Command::ToggleOffer(0));
    assert_eq!(device.order(stale), Err(WebError::StaleUpdate));
    device.touch(Command::ToggleOffer(0));
    let seen = device.ui().update_revision();
    assert_eq!(device.order(take(seen)), Ok(Reply::Done));
    assert_eq!(device.order(take(seen)), Err(WebError::StaleUpdate));
    assert_eq!(status(&mut device).rows[1].selected, Some(true));
    // The same choice again changes nothing, and is no failure.
    assert_eq!(change(&mut device, take), Ok(Reply::Done));
    assert_eq!(status(&mut device).rows[1].selected, Some(true));

    // Lose the connection halfway through the image. Keep the choice, discard partial files.
    releases.serve(Releases::IMAGE_URL, &IMAGE[..8]);
    assert_eq!(change(&mut device, download), Ok(Reply::Done));
    device.until_update(failed(UpdateFailure::Cut));
    let cut = status(&mut device);
    assert!(cut.problem && cut.download.is_some());
    assert_eq!(cut.rows[1].selected, Some(true));
    assert!(!card.join("update/femtochess.bin").exists());
    assert!(!card.join("books/notes.txt").exists());
    releases.serve(Releases::IMAGE_URL, IMAGE);
    let seen = device.ui().update_revision();
    assert_eq!(device.order(download(seen)), Ok(Reply::Done));
    assert_eq!(device.order(download(seen)), Err(WebError::StaleUpdate));
    device.until_update(|state| *state == UpdateState::Ready { firmware: true });
    let files = card.files();
    assert_eq!(files["update/femtochess.bin"], IMAGE);
    assert_eq!(files["books/notes.txt"], NOTES);

    // Only the device installs: no command of a browser's does.
    let ready = status(&mut device);
    assert!(ready.ready);
    assert_eq!(ready.download, None);
    for command in [download, check] {
        assert_eq!(change(&mut device, command), Err(WebError::StaleUpdate));
    }
    assert_eq!(change(&mut device, open), Ok(Reply::Done));
    assert!(matches!(device.view(), View::Updates(_)));
    device.ticks(2);
    assert!(firmware.asked().is_empty());
    assert_eq!(device.power(), None);
}

#[test]
fn web_update_progress_is_cancellable_and_a_game_blocks_changes() {
    let card = Card::new("web-update-game");
    // The notes are a quarter of the release.
    let (image, notes) = ([7; 12], [9; 4]);
    let releases = Releases::publish_files(&image, &notes);
    let mut device = connected(
        updater(&card, &releases, &FakeUpdate::of("0.1.0")),
        &releases,
    );
    assert_eq!(change(&mut device, check), Ok(Reply::Done));
    device.until_update(available);
    device.touch(Command::ToggleOffer(0));
    let body = releases.stall(Releases::IMAGE_URL);
    assert_eq!(change(&mut device, download), Ok(Reply::Done));
    let cancelled = cancel(device.ui().update_revision());
    device.until_update(|state| {
        matches!(state, UpdateState::Downloading { done, total, .. } if (*done, *total) == (4, 16))
    });
    body.until_read();
    let data = status(&mut device);
    assert_eq!(data.progress, Some(0.25));
    let told = format!("{data:?}");
    assert!(
        !told.contains("books/") && !told.contains("update/"),
        "{told}"
    );
    // The progress alone leaves the same download cancellable.
    assert_eq!(device.order(cancelled.clone()), Ok(Reply::Done));
    body.cut();
    device.until_update(failed(UpdateFailure::Cut));
    assert_eq!(device.order(cancelled), Err(WebError::StaleUpdate));

    device.show(&Board::new());
    device.play("e2e4");
    device.until(|device| device.plies() == 1);
    assert!(device.ui().game_in_progress(device.session()));
    let before = card.files();
    let active = status(&mut device);
    assert_eq!(active.check, None);
    assert!(!active.open);
    for command in [open, check, download, take] {
        assert_eq!(change(&mut device, command), Err(WebError::GameInProgress));
    }
    device.ticks(2);
    assert_eq!(
        card.files(),
        before,
        "a blocked request must leave the card untouched"
    );
}
