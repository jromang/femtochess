use super::support::*;
use super::updates::*;
use super::*;

pub(super) fn web_updater(
    card: &Path,
    releases: &Releases,
    asked: &Arc<Mutex<Vec<String>>>,
) -> App {
    let mut device = app_updating(card, &SharedStore::default(), releases, asked);
    device.update_config.automatic = false;
    wifi_up(&mut device);
    device
}

pub(super) fn web_update_request(device: &mut App, op: &str) -> serde_json::Value {
    use serde_json::json;
    let state = device
        .browser_action(&json!({"op":"state"}), false)
        .expect("live");
    json!({"op":op,"lang":"fr","revision":device.ui.update_revision(),
        "id":state["id"],"ply":state["ply"],"position":state["fen"]})
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one scenario, told from start to end"
)]
fn web_updates_share_the_selection_and_stop_before_restart() {
    use serde_json::json;
    let card = empty_card("web-update");
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut device = web_updater(&card, &releases, &asked);
    let status = json!({"op":"updateStatus","lang":"fr"});
    assert!(device.browser_action(&status, true).is_none());
    let initial = device.browser_action(&status, false).expect("status");
    assert_eq!(initial["version"], "0.1.0");
    assert_eq!(initial["check"], "Vérifier");
    assert_eq!(device.ui.language(), ui_model::Language::En);
    let check = web_update_request(&mut device, "check");
    assert!(device.browser_action(&check, true).is_none());
    assert!(device.browser_action(&check, false).is_some());
    assert!(device.browser_action(&check, false).is_none());
    tick_until(&mut device, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });

    // A failed recheck must not allow a download against the previous plan.
    let key = format!("{RELEASES}/latest.json.sig");
    let signature = releases
        .bodies
        .lock()
        .expect("server")
        .insert(key.clone(), vec![0; 64])
        .expect("signature");
    let check = web_update_request(&mut device, "check");
    assert!(device.browser_action(&check, false).is_some());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Failed(UpdateFailure::Signature)
        )
    });
    let failed = device.browser_action(&status, false).expect("status");
    assert_eq!(failed["problem"], true);
    assert!(failed["download"].is_null());
    let download = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&download, false).is_none());
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(key, signature);
    let retry = web_update_request(&mut device, "check");
    assert!(device.browser_action(&retry, false).is_some());
    tick_until(&mut device, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    let plan = device.browser_action(&status, false).expect("plan");
    assert_eq!(plan["rows"][1]["selected"], false);
    let stale = web_update_request(&mut device, "downloadUpdate");
    device.command(Command::ToggleOffer(0));
    assert!(device.browser_action(&stale, false).is_none());
    device.command(Command::ToggleOffer(0));
    let mut choice = web_update_request(&mut device, "updateChoice");
    choice["value"] = json!(0);
    choice["selected"] = json!(true);
    assert!(device.browser_action(&choice, false).is_some());
    assert!(device.browser_action(&choice, false).is_none());
    assert_eq!(
        device.browser_action(&status, false).expect("chosen")["rows"][1]["selected"],
        true
    );
    // Lose the connection halfway through the image. Keep the choice, discard partial files.
    let url = "https://files.test/femtochess.bin";
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(url.into(), IMAGE[..8].to_vec());
    let interrupted = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&interrupted, false).is_some());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Failed(UpdateFailure::Cut)
        )
    });
    let failed = device.browser_action(&status, false).expect("interrupted");
    assert_eq!(failed["problem"], true);
    assert_eq!(failed["rows"][1]["selected"], true);
    assert!(failed["download"].is_string());
    assert!(!card.join("update/femtochess.bin").exists());
    assert!(!card.join("books/notes.txt").exists());
    releases
        .bodies
        .lock()
        .expect("server")
        .insert(url.into(), IMAGE.to_vec());
    let download = web_update_request(&mut device, "downloadUpdate");
    assert!(device.browser_action(&download, false).is_some());
    assert!(device.browser_action(&download, false).is_none());
    tick_until(&mut device, |app| {
        matches!(
            app.ui().update_state(),
            UpdateState::Ready { firmware: true }
        )
    });
    assert_eq!(
        std::fs::read(card.join("update/femtochess.bin")).expect("image"),
        IMAGE
    );
    assert_eq!(
        std::fs::read(card.join("books/notes.txt")).expect("content"),
        NOTES
    );
    let ready = device.browser_action(&status, false).expect("ready");
    assert_eq!(ready["ready"], true);
    assert!(ready["download"].is_null());
    for op in [
        "restartToUpdate",
        "restart",
        "install",
        "downloadUpdate",
        "check",
    ] {
        let request = web_update_request(&mut device, op);
        assert!(device.browser_action(&request, false).is_none());
    }
    let open = web_update_request(&mut device, "updates");
    assert!(device.browser_action(&open, false).is_some());
    assert!(matches!(shown(&device), ui_model::View::Updates(_)));
    device.tick();
    device.tick();
    assert!(asked.lock().expect("firmware").is_empty());
    assert_eq!(device.power(), None);
    std::fs::remove_dir_all(card).expect("cleanup");
}

#[test]
fn web_update_progress_is_cancellable_and_a_game_blocks_changes() {
    use serde_json::json;
    let card = empty_card("web-update-game");
    let mut device = web_updater(&card, &Releases::default(), &Arc::default());
    let status = json!({"op":"updateStatus"});
    let progress = |done| UpdateState::Downloading {
        done,
        total: 100,
        file: "private/books/demo.bin".into(),
    };
    device.ui.on_update(progress(25), Duration::ZERO);
    let data = device.browser_action(&status, false).expect("progress");
    assert_eq!(data["progress"], 0.25);
    assert!(!data.to_string().contains("private/"));
    let cancel = web_update_request(&mut device, "cancelUpdate");
    device.ui.on_update(progress(50), Duration::ZERO);
    assert!(device.browser_action(&cancel, false).is_some());
    device
        .ui
        .on_update(UpdateState::Failed(UpdateFailure::Cut), Duration::ZERO);
    assert!(device.browser_action(&cancel, false).is_none());
    let start = device.session.play_on(
        &femtochess_core::game::Game::new(),
        Color::Black,
        Orientation::WhiteBottom,
        femtochess_core::commands::Mode::Normal,
        Duration::ZERO,
    );
    assert!(!start.is_empty());
    assert!(device.ui.game_in_progress(&device.session));
    let active = device.browser_action(&status, false).expect("game");
    assert!(active["check"].is_null());
    assert_eq!(active["open"], false);
    for op in ["updates", "check", "downloadUpdate", "updateChoice"] {
        let request = web_update_request(&mut device, op);
        assert!(device.browser_action(&request, false).is_none());
    }
    assert!(
        !card.exists(),
        "a blocked request must leave the card untouched"
    );
}
