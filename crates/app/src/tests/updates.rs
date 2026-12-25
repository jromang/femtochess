use super::support::*;
use super::*;

/// The firmware's side of the updates: its version, and what it was asked (installs, confirms);
/// why its last install failed, said once.
#[derive(Clone, Debug)]
pub(super) struct FakeUpdate {
    pub(super) version: String,
    pub(super) asked: Arc<Mutex<Vec<String>>>,
    pub(super) failed: Option<String>,
}

impl Update for FakeUpdate {
    fn version(&self) -> String {
        self.version.clone()
    }

    fn install(&mut self, image: &str) -> std::io::Result<()> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(format!("install {image}"));
        }
        Ok(())
    }

    fn confirm(&mut self) -> std::io::Result<()> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push("confirm".into());
        }
        Ok(())
    }

    fn failed_install(&mut self) -> Option<String> {
        self.failed.take()
    }
}

/// The releases' server: each URL's body, and the URLs asked.
#[derive(Clone, Debug, Default)]
pub(super) struct Releases {
    pub(super) bodies: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    pub(super) asked: Arc<Mutex<Vec<String>>>,
}

impl Http for Releases {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(request.url.to_string());
        }
        let body = self
            .bodies
            .lock()
            .ok()
            .and_then(|bodies| bodies.get(request.url).cloned());
        Ok(HttpResponse {
            status: if body.is_some() { 200 } else { 404 },
            body: Box::new(std::io::Cursor::new(body.unwrap_or_default())),
        })
    }
}

pub(super) const RELEASES: &str = "https://releases.test/main";
/// Release 0.2.0's firmware image, and its one file for the card.
pub(super) const IMAGE: &[u8] = b"FemtoChess 0.2.0";
pub(super) const NOTES: &[u8] = b"Notes of release 0.2.0";

impl Releases {
    /// Release 0.2.0 published, signed with the test key: a firmware, and a file for the card.
    pub(super) fn publish() -> Releases {
        use ed25519_dalek::Signer as _;
        use sha2::Digest as _;
        let sha = |bytes: &[u8]| femtochess_sdpack::hex(&sha2::Sha256::digest(bytes));
        let version = |v: &str| femtochess_sdpack::Version::parse(v).expect("a version");
        let manifest = femtochess_sdpack::Manifest {
            schema: 2,
            release: Some(version("0.2.0")),
            comment: None,
            firmware: Some(femtochess_sdpack::Firmware {
                board: femtochess_update::BOARD.into(),
                version: version("0.2.0"),
                url: "https://files.test/femtochess.bin".into(),
                size: IMAGE.len() as u64,
                sha256: sha(IMAGE),
            }),
            items: vec![femtochess_sdpack::Item {
                id: "notes".into(),
                title: "Release notes".into(),
                detail: String::new(),
                default: true,
                files: vec![femtochess_sdpack::File {
                    path: "books/notes.txt".into(),
                    url: Some("https://files.test/notes.txt".into()),
                    join: None,
                    parts: Vec::new(),
                    size: NOTES.len() as u64,
                    sha256: sha(NOTES),
                }],
            }],
        };
        let json = manifest.to_json();
        let seed = femtochess_sdpack::parse_key(include_bytes!("../../../sdpack/keys/test.key"))
            .expect("the test key");
        let signature = ed25519_dalek::SigningKey::from_bytes(&seed).sign(&json);
        let releases = Releases::default();
        if let Ok(mut bodies) = releases.bodies.lock() {
            bodies.insert(format!("{RELEASES}/latest.json"), json);
            bodies.insert(
                format!("{RELEASES}/latest.json.sig"),
                signature.to_bytes().to_vec(),
            );
            bodies.insert("https://files.test/femtochess.bin".into(), IMAGE.to_vec());
            bodies.insert("https://files.test/notes.txt".into(), NOTES.to_vec());
        }
        releases
    }

    pub(super) fn asked(&self) -> usize {
        self.asked.lock().map_or(0, |asked| asked.len())
    }
}

/// The application on `card` with Wi-Fi, its releases from `releases` (trusting the test key),
/// its firmware 0.1.0 (`asked` gets what the firmware's side is asked), `store` as its NVS.
pub(super) fn app_updating(
    card: &Path,
    store: &SharedStore,
    releases: &Releases,
    asked: &Arc<Mutex<Vec<String>>>,
) -> App {
    let mut capabilities = capabilities(false);
    capabilities.wifi = true;
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(store.clone()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: None,
        board_requests: None,
        speaker: None,
        phone: None,
        network: Some(Network {
            http: Arc::new(releases.clone()),
            ..silent_network()
        }),
        free_space: Some(Arc::new(|| Ok(1 << 30))),
        update: Some(Box::new(FakeUpdate {
            version: "0.1.0".into(),
            asked: asked.clone(),
            failed: None,
        })),
    };
    let config = Config {
        seed: 1,
        updates: Updates {
            source: femtochess_update::Source {
                base: RELEASES.into(),
                trusted: femtochess_sdpack::Trusted::ReleaseAndTest,
                board: femtochess_update::BOARD.into(),
            },
            automatic: true,
        },
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The Wi-Fi up, as its service would say once on a network.
pub(super) fn wifi_up(app: &mut App) {
    // Its first news (no network remembered) first.
    tick_until(app, |app| *app.ui().wifi() != WifiState::Starting);
    app.ui.on_wifi(WifiState::Connected {
        ssid: "Home".into(),
        ip: std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 20)),
    });
}

/// With Wi-Fi up, the application looks for a release by itself, once that day; the player
/// downloads it from Settings › Updates, then says to install it: the firmware is installed and
/// the board restarts.
#[test]
fn a_release_found_downloaded_and_installed_as_the_player_says() {
    let card = empty_card("update");
    let store = SharedStore::default();
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    assert_eq!(app.version(), "0.1.0");
    app.tick();
    assert_eq!(releases.asked(), 0, "not without Wi-Fi");
    wifi_up(&mut app);
    tick_until(&mut app, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    assert_eq!(
        app.ui().notice(app.now()),
        Some("FemtoChess 0.2.0 is available: Settings › Updates")
    );
    assert_eq!(
        store.get(CHECKED_KEY).as_deref(),
        Some(DEC_15_2330.to_string().as_bytes()),
        "the check's time kept"
    );
    // Not again that day.
    let asked_before = releases.asked();
    for _ in 0..5 {
        app.tick();
    }
    assert_eq!(releases.asked(), asked_before);
    // Downloaded from the settings.
    app.command(Command::OpenSettings);
    app.command(Command::OpenUpdates);
    let ui_model::View::Updates(page) = shown(&app) else {
        panic!("the updates' page")
    };
    assert_eq!(page.headline, "FemtoChess 0.2.0 is available");
    // The card has no record: the release's notes are offered; taken.
    let rows: Vec<(&str, Option<bool>)> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.ticked))
        .collect();
    assert_eq!(
        rows,
        [("Firmware 0.2.0", None), ("Release notes", Some(false))]
    );
    app.command(Command::ToggleOffer(0));
    app.command(Command::DownloadUpdate);
    tick_until(&mut app, |app| {
        *app.ui().update_state() == UpdateState::Ready { firmware: true }
    });
    let read = |path: &str| std::fs::read(card.join(path)).ok();
    assert_eq!(read("update/femtochess.bin").as_deref(), Some(IMAGE));
    assert_eq!(read("books/notes.txt").as_deref(), Some(NOTES));
    assert!(read("femtochess/pack.json").is_some(), "the card's record");
    // Installed as the player says, its screen drawn first; then the board restarts.
    app.command(Command::RestartToUpdate);
    assert_eq!(*app.ui().update_state(), UpdateState::Installing);
    app.tick();
    assert!(asked.lock().is_ok_and(|a| a.is_empty()));
    app.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["install update/femtochess.bin"]
    );
    assert_eq!(app.power(), Some(Power::Restart));
    let _ = std::fs::remove_dir_all(card);
}

/// A check made the day before at this start: none by itself until a day has passed.
#[test]
fn no_check_by_itself_twice_a_day() {
    let card = empty_card("update-day");
    let mut store = SharedStore::default();
    let _ = store.set(CHECKED_KEY, (DEC_15_2330 - 3600).to_string().as_bytes());
    let releases = Releases::publish();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    wifi_up(&mut app);
    for _ in 0..5 {
        app.tick();
    }
    assert_eq!(releases.asked(), 0);
    assert_eq!(*app.ui().update_state(), UpdateState::Idle);
    // A day later: checked.
    let _ = store.set(CHECKED_KEY, (DEC_15_2330 - 86_400).to_string().as_bytes());
    let mut app = app_updating(&card, &store, &releases, &asked);
    wifi_up(&mut app);
    tick_until(&mut app, |app| {
        matches!(app.ui().update_state(), UpdateState::Available(_))
    });
    let _ = std::fs::remove_dir_all(card);
}

/// A new firmware's first start: said once, and confirmed after a while; the next start says
/// nothing, and is confirmed after a while too (a board's rescue counts it as one that did not
/// fail), the version kept as it was.
#[test]
fn a_new_firmware_is_said_once_and_confirmed_after_a_while() {
    let card = empty_card("update-confirm");
    let mut store = SharedStore::default();
    let _ = store.set(RAN_KEY, b"0.0.9");
    let releases = Releases::default();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut app = app_updating(&card, &store, &releases, &asked);
    assert_eq!(
        app.ui().notice(app.now()),
        Some("Updated to FemtoChess 0.1.0")
    );
    app.tick();
    assert!(asked.lock().is_ok_and(|a| a.is_empty()), "not yet");
    app.confirm_after = Duration::ZERO;
    app.tick();
    app.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["confirm"]
    );
    assert_eq!(store.get(RAN_KEY).as_deref(), Some(&b"0.1.0"[..]));
    let mut again = app_updating(&card, &store, &releases, &asked);
    again.confirm_after = Duration::ZERO;
    assert_eq!(again.ui().notice(again.now()), None);
    again.tick();
    again.tick();
    assert_eq!(
        asked.lock().map(|a| a.clone()).unwrap_or_default(),
        ["confirm", "confirm"]
    );
    assert_eq!(store.get(RAN_KEY).as_deref(), Some(&b"0.1.0"[..]));
    let _ = std::fs::remove_dir_all(card);
}

/// An install the board did not make (or a firmware it went back from): Home and the updates'
/// page say so, once.
#[test]
fn a_failed_install_is_said_once() {
    let card = empty_card("update-failed-install");
    let store = SharedStore::default();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut capabilities = capabilities(false);
    capabilities.wifi = true;
    let app = App::new(
        Config {
            seed: 1,
            ..Config::default()
        },
        Parts {
            capabilities,
            card: card.clone(),
            store: Box::new(store.clone()),
            clock: Box::new(TestClock::at(Some(DEC_15_2330))),
            uptime: Box::new(Instant::now()),
            secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
            threads: Arc::new(StdThreads),
            board: None,
            board_requests: None,
            speaker: None,
            phone: None,
            network: None,
            free_space: None,
            update: Some(Box::new(FakeUpdate {
                version: "0.1.0".into(),
                asked: asked.clone(),
                failed: Some("the image's SHA-256 is not the manifest's".into()),
            })),
        },
    )
    .expect("an application");
    assert_eq!(
        app.ui().notice(app.now()),
        Some("The new firmware could not be installed.")
    );
    assert!(matches!(
        app.ui().update_state(),
        UpdateState::Failed(femtochess_update::Failure::Install)
    ));
    let _ = std::fs::remove_dir_all(card);
}
