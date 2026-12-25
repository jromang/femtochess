//! The updates from the browser: the screen's own plan, which only the device installs.

use femtochess_core::shakmaty::Board;
use femtochess_ui_model::{Command, Language, UpdateFailure, UpdateState, View};
use serde_json::{Value, json};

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

/// `op` on the release's plan as it stands.
fn change(device: &mut Device, op: &str) -> Value {
    let mut request = device.request(op);
    request["lang"] = json!("fr");
    request["revision"] = json!(device.ui().update_revision());
    request
}

fn failed(failure: UpdateFailure) -> impl Fn(&UpdateState) -> bool {
    move |state| *state == UpdateState::Failed(failure.clone())
}

#[test]
fn web_updates_share_the_selection_and_stop_before_restart() {
    let card = Card::new("web-update");
    let releases = Releases::publish();
    let firmware = FakeUpdate::of("0.1.0");
    let mut device = connected(updater(&card, &releases, &firmware), &releases);
    device.ticks(2);
    assert_eq!(releases.asked(), 0, "not by itself");
    let status = json!({"op":"updateStatus","lang":"fr"});
    assert!(device.guest(&status).is_null());
    let initial = device.web(&status);
    assert_eq!(initial["version"], "0.1.0");
    assert_eq!(
        initial["check"],
        json!(femtochess_ui_model::text::updates_check_now(Language::Fr))
    );
    assert_eq!(device.ui().language(), Language::En);
    let check = change(&mut device, "check");
    assert!(device.guest(&check).is_null());
    assert_eq!(device.web(&check), json!(true));
    assert!(device.web(&check).is_null());
    device.until_update(available);

    // A failed recheck must not allow a download against the previous plan.
    let url = Releases::signature_url();
    let signature = releases.serve(&url, &[0; 64]).expect("a signature");
    let check = change(&mut device, "check");
    assert_eq!(device.web(&check), json!(true));
    device.until_update(failed(UpdateFailure::Signature));
    let refused = device.web(&status);
    assert_eq!(refused["problem"], true);
    assert!(refused["download"].is_null());
    let download = change(&mut device, "downloadUpdate");
    assert!(device.web(&download).is_null());
    releases.serve(&url, &signature);
    let retry = change(&mut device, "check");
    assert_eq!(device.web(&retry), json!(true));
    device.until_update(available);
    assert_eq!(device.web(&status)["rows"][1]["selected"], false);
    let stale = change(&mut device, "downloadUpdate");
    device.touch(Command::ToggleOffer(0));
    assert!(device.web(&stale).is_null());
    device.touch(Command::ToggleOffer(0));
    let mut choice = change(&mut device, "updateChoice");
    choice["value"] = json!(0);
    choice["selected"] = json!(true);
    assert_eq!(device.web(&choice), json!(true));
    assert!(device.web(&choice).is_null());
    assert_eq!(device.web(&status)["rows"][1]["selected"], true);

    // Lose the connection halfway through the image. Keep the choice, discard partial files.
    releases.serve(Releases::IMAGE_URL, &IMAGE[..8]);
    let interrupted = change(&mut device, "downloadUpdate");
    assert_eq!(device.web(&interrupted), json!(true));
    device.until_update(failed(UpdateFailure::Cut));
    let cut = device.web(&status);
    assert_eq!(cut["problem"], true);
    assert_eq!(cut["rows"][1]["selected"], true);
    assert!(cut["download"].is_string());
    assert!(!card.join("update/femtochess.bin").exists());
    assert!(!card.join("books/notes.txt").exists());
    releases.serve(Releases::IMAGE_URL, IMAGE);
    let download = change(&mut device, "downloadUpdate");
    assert_eq!(device.web(&download), json!(true));
    assert!(device.web(&download).is_null());
    device.until_update(|state| *state == UpdateState::Ready { firmware: true });
    let files = card.files();
    assert_eq!(files["update/femtochess.bin"], IMAGE);
    assert_eq!(files["books/notes.txt"], NOTES);

    // Only the device installs.
    let ready = device.web(&status);
    assert_eq!(ready["ready"], true);
    assert!(ready["download"].is_null());
    for op in [
        "restartToUpdate",
        "restart",
        "install",
        "downloadUpdate",
        "check",
    ] {
        let request = change(&mut device, op);
        assert!(device.web(&request).is_null(), "{op}");
    }
    let open = change(&mut device, "updates");
    assert_eq!(device.web(&open), json!(true));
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
    let status = json!({"op":"updateStatus"});
    let check = change(&mut device, "check");
    assert_eq!(device.web(&check), json!(true));
    device.until_update(available);
    device.touch(Command::ToggleOffer(0));
    let body = releases.stall(Releases::IMAGE_URL);
    let download = change(&mut device, "downloadUpdate");
    assert_eq!(device.web(&download), json!(true));
    let cancel = change(&mut device, "cancelUpdate");
    device.until_update(|state| {
        matches!(state, UpdateState::Downloading { done, total, .. } if (*done, *total) == (4, 16))
    });
    body.until_read();
    let data = device.web(&status);
    assert_eq!(data["progress"], 0.25);
    let told = data.to_string();
    assert!(
        !told.contains("books/") && !told.contains("update/"),
        "{told}"
    );
    // The progress alone leaves the same download cancellable.
    assert_eq!(device.web(&cancel), json!(true));
    body.cut();
    device.until_update(failed(UpdateFailure::Cut));
    assert!(device.web(&cancel).is_null());

    device.show(&Board::new());
    device.play("e2e4");
    device.until(|device| device.plies() == 1);
    assert!(device.ui().game_in_progress(device.session()));
    let before = card.files();
    let active = device.web(&status);
    assert!(active["check"].is_null());
    assert_eq!(active["open"], false);
    for op in ["updates", "check", "downloadUpdate", "updateChoice"] {
        let request = change(&mut device, op);
        assert!(device.web(&request).is_null(), "{op}");
    }
    device.ticks(2);
    assert_eq!(
        card.files(),
        before,
        "a blocked request must leave the card untouched"
    );
}
