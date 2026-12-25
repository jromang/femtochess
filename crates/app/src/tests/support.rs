use super::*;

/// std's threads, as the PC starts them.
#[derive(Debug)]
pub(super) struct StdThreads;

impl Threads for StdThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new().name(name.into()).spawn(run)
    }
}

/// A store in memory, shared by the applications of a test (a board switched off and on).
#[derive(Clone, Debug, Default)]
pub(super) struct SharedStore(Arc<Mutex<HashMap<String, Vec<u8>>>>);

impl Store for SharedStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &[u8]) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.insert(key.to_string(), value.to_vec());
        }
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.remove(key);
        }
        Ok(())
    }
}

/// 2026-12-15 23:30:05 UTC: 00:30 on the 16th in Paris.
pub(super) const DEC_15_2330: u64 = 1_797_377_405;

/// A wall clock that stands still at its time (none: not known), shared by its copies; set by
/// hand, it says so.
#[derive(Clone, Debug)]
pub(super) struct TestClock(Arc<Mutex<(Option<u64>, Option<TimeSource>)>>);

impl TestClock {
    pub(super) fn at(seconds: Option<u64>) -> TestClock {
        let source = seconds.map(|_| TimeSource::Network);
        TestClock(Arc::new(Mutex::new((seconds, source))))
    }
}

impl WallClock for TestClock {
    fn now(&self) -> Option<u64> {
        self.0.lock().ok()?.0
    }

    fn source(&self) -> Option<TimeSource> {
        self.0.lock().ok()?.1
    }

    fn set(&mut self, seconds: u64) -> std::io::Result<()> {
        if let Ok(mut clock) = self.0.lock() {
            *clock = (Some(seconds), Some(TimeSource::Hand));
        }
        Ok(())
    }
}

/// A board with a screen and an e-board link, nothing else: no sound, no radio.
pub(super) fn capabilities(eboard: bool) -> Capabilities {
    Capabilities {
        screen: Some(femtochess_platform::Screen {
            width: 480,
            height: 480,
            pixel_pitch_um: 99,
            touch: true,
        }),
        eboard,
        card: true,
        ble: false,
        wifi: false,
        audio_out: false,
        microphone: false,
        engine_memory: 32 << 20,
        maia_and_gaia: false,
        cores: 2,
        failed: Vec::new(),
    }
}

/// An empty card of its own, in the temporary folder.
pub(super) fn empty_card(name: &str) -> PathBuf {
    let card = std::env::temp_dir().join(format!("femtochess-app-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&card);
    card
}

/// The application on `card`, with `store` as its NVS and the e-board's events from `board`.
pub(super) fn app(card: &Path, store: SharedStore, board: Option<Receiver<BoardEvent>>) -> App {
    let capabilities = capabilities(board.is_some());
    app_with(card, store, board, capabilities)
}

/// The same, with these capabilities.
pub(super) fn app_with(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
) -> App {
    app_clocked(
        card,
        store,
        board,
        capabilities,
        TestClock::at(Some(DEC_15_2330)),
    )
}

/// The same, on `clock`.
pub(super) fn app_clocked(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
    clock: TestClock,
) -> App {
    app_overridden(
        card,
        store,
        board,
        capabilities,
        clock,
        Overrides::default(),
    )
}

/// The same, with the host's `overrides`.
pub(super) fn app_overridden(
    card: &Path,
    store: SharedStore,
    board: Option<Receiver<BoardEvent>>,
    capabilities: Capabilities,
    clock: TestClock,
    overrides: Overrides,
) -> App {
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(store),
        clock: Box::new(clock),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board,
        board_requests: None,
        speaker: None,
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        overrides,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The application on an empty card, the e-board's events from `board`, its requests to
/// `requests`.
pub(super) fn app_lit(
    card: &Path,
    board: Receiver<BoardEvent>,
    requests: Sender<BoardRequest>,
) -> App {
    let parts = Parts {
        capabilities: capabilities(true),
        card: card.to_path_buf(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: Some(board),
        board_requests: Some(requests),
        speaker: None,
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// Ticks until `done`, for at most a few seconds.
pub(super) fn tick_until(app: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(app) {
        assert!(Instant::now() < deadline, "not done in time");
        app.tick();
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn install_test_puzzle(card: &Path) {
    let mut builder = femtochess_puzzles::Builder::new();
    let added = builder.add(
        "0000H",
        "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
        "d1h5 d5g2",
        916,
        femtochess_puzzles::themes(["mateIn1"]),
    );
    assert!(added.is_some());
    let path = card.join(femtochess_puzzles::PATH);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("created");
    let mut file = std::fs::File::create(path).expect("created");
    builder.write("test", &mut file).expect("written");
}

/// Secrets shared by the applications of a test (a board switched off and on).
#[derive(Clone, Debug, Default)]
pub(super) struct SharedSecrets(Arc<Mutex<HashMap<String, String>>>);

impl Secrets for SharedSecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().ok()?.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.insert(key.to_string(), value.to_string());
        }
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        if let Ok(mut values) = self.0.lock() {
            values.remove(key);
        }
        Ok(())
    }
}

/// A radio that finds no network, nor anything on it.
#[derive(Debug)]
pub(super) struct Silent;

impl Wifi for Silent {
    fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>> {
        Ok(Vec::new())
    }

    fn connect(&mut self, _: &str, _: &str) -> Result<std::net::IpAddr, WifiFailure> {
        Err(WifiFailure::NotFound)
    }

    fn disconnect(&mut self) {}

    fn is_connected(&mut self) -> bool {
        false
    }

    fn start_access_point(&mut self, _: &str, _: &str) -> std::io::Result<std::net::IpAddr> {
        Err(std::io::ErrorKind::Unsupported.into())
    }

    fn stop_access_point(&mut self) {}
}

impl Http for Silent {
    fn send(&self, _: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        Err(std::io::ErrorKind::NotConnected.into())
    }
}

impl LocalNetwork for Silent {
    fn connect(&self, _: &str, _: u16, _: Duration) -> std::io::Result<Box<dyn Connection>> {
        Err(std::io::ErrorKind::NotConnected.into())
    }

    fn browse(&self, _: &str, _: Duration) -> Vec<Found> {
        Vec::new()
    }
}

/// The network's parts, on a radio that finds nothing.
pub(super) fn silent_network() -> Network {
    Network {
        wifi: Some(Box::new(Silent)),
        wifi_port: 0,
        http: Arc::new(Silent),
        local: Arc::new(Silent),
    }
}

/// The application on `card`, without an e-board, with `secrets` and the network's parts: Wi-Fi
/// as `capabilities` say.
pub(super) fn app_on_network(
    card: &Path,
    secrets: &SharedSecrets,
    capabilities: Capabilities,
) -> App {
    let secrets = secrets.clone();
    let parts = Parts {
        capabilities,
        card: card.to_path_buf(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(move || Box::new(secrets.clone()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: None,
        board_requests: None,
        speaker: None,
        phone: None,
        network: Some(silent_network()),
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    App::new(config, parts).expect("the application")
}

/// The preferences on the card.
pub(super) fn card_preferences(card: &Path) -> Preferences {
    let text = std::fs::read_to_string(card.join(preferences::PATH)).expect("the preferences");
    Preferences::from_toml(&text).0
}

/// What the stand-ins for Maia and Gaia saw: each one built and dropped, in order, and the most
/// of them alive at once.
#[derive(Clone, Debug, Default)]
pub(super) struct Census(Arc<Mutex<(Vec<String>, usize, usize)>>);

impl Census {
    pub(super) fn built(&self, name: &str) {
        if let Ok(mut census) = self.0.lock() {
            census.0.push(format!("{name} built"));
            census.1 += 1;
            census.2 = census.2.max(census.1);
        }
    }

    pub(super) fn dropped(&self, name: &str) {
        if let Ok(mut census) = self.0.lock() {
            census.0.push(format!("{name} dropped"));
            census.1 -= 1;
        }
    }

    pub(super) fn events(&self) -> Vec<String> {
        self.0.lock().map(|c| c.0.clone()).unwrap_or_default()
    }

    pub(super) fn most(&self) -> usize {
        self.0.lock().map(|c| c.2).unwrap_or_default()
    }

    /// The makers of the stand-ins, counted here; Gaia's network told by its file's presence.
    pub(super) fn makers(&self) -> crate::makers::Makers {
        let (maia, gaia) = (self.clone(), self.clone());
        crate::makers::Makers {
            maia: Arc::new(move |_, _, _, _| Ok(Counted::boxed("Maia", &maia))),
            gaia: Arc::new(move |_| Ok(Counted::boxed("Gaia", &gaia))),
            is_network: Arc::new(std::path::Path::exists),
        }
    }
}

/// A stand-in for Maia or Gaia: the provisional engine's moves, counted while it is alive.
pub(super) struct Counted {
    name: &'static str,
    census: Census,
    engine: femtochess_engines::provisional::Provisional,
}

impl Counted {
    pub(super) fn boxed(name: &'static str, census: &Census) -> Box<dyn Engine> {
        census.built(name);
        Box::new(Counted {
            name,
            census: census.clone(),
            engine: femtochess_engines::provisional::Provisional::new(1),
        })
    }
}

impl Engine for Counted {
    fn policy(
        &mut self,
        position: &Chess,
        _history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &femtochess_engines::StopFlag,
    ) -> Option<Vec<(femtochess_core::shakmaty::Move, f32)>> {
        if self.name != "Maia" || rating != opponent || stop.is_stopped() {
            return None;
        }
        let mv = femtochess_core::shakmaty::uci::UciMove::from_ascii(b"e2e4")
            .ok()?
            .to_move(position)
            .ok()?;
        Some(vec![(mv, if rating == 1600 { 0.625 } else { 0.375 })])
    }

    fn name(&self) -> &str {
        self.name
    }

    fn go(
        &mut self,
        position: &femtochess_core::shakmaty::Chess,
        history: &[femtochess_core::shakmaty::Chess],
        limits: &femtochess_engines::Limits,
    ) -> Option<femtochess_engines::SearchResult> {
        self.engine.go(position, history, limits)
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.census.dropped(self.name);
    }
}

/// An application whose Maia and Gaia are stand-ins counted in `census`, Maia's weights and
/// Gaia's network on its card: `opponent` plays (Maia, unless told otherwise); the e-board's
/// events from `board`, the board at its start, the player White and to move. Maia and Gaia do
/// not fit together (one big engine at a time).
pub(super) fn counted_app(
    name: &str,
    census: &Census,
    opponent: Opponent,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    counted_app_fitting(name, census, opponent, false, board, events)
}

/// [`counted_app`], Maia and Gaia fitting `together` or not.
pub(super) fn counted_app_fitting(
    name: &str,
    census: &Census,
    opponent: Opponent,
    together: bool,
    board: Receiver<BoardEvent>,
    events: &Sender<BoardEvent>,
) -> (App, PathBuf) {
    let card = empty_card(name);
    let mut caps = capabilities(true);
    caps.maia_and_gaia = together;
    let mut app = app_with(&card, SharedStore::default(), Some(board), caps);
    for file in [
        "engines/maia3/maia3-5m.safetensors",
        femtochess_gaia::NETWORK,
    ] {
        let path = card.join(file);
        std::fs::create_dir_all(path.parent().expect("its folder")).expect("a folder");
        std::fs::write(&path, b"a stand-in").expect("written");
    }
    app.engines.makers = census.makers();
    let kind = (opponent, app.kind.1.clone(), app.kind.2, app.kind.3.clone());
    app.replace_opponent(kind, 1500);
    let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    events.send(BoardEvent::Pieces(start)).expect("sent");
    tick_until(&mut app, |app| app.session().phase() == Phase::HumanToMove);
    (app, card)
}

/// Plays `uci` on the board, from the game's position.
pub(super) fn play_on_board(events: &Sender<BoardEvent>, app: &App, uci: &str) {
    use femtochess_core::shakmaty::uci::UciMove;
    let mut position = app.session().game().current().clone();
    let m = UciMove::from_ascii(uci.as_bytes())
        .expect("UCI")
        .to_move(&position)
        .expect("legal");
    femtochess_core::shakmaty::Position::play_unchecked(&mut position, m);
    let codes = codes_from_board(
        femtochess_core::shakmaty::Position::board(&position),
        Orientation::WhiteBottom,
    );
    events.send(BoardEvent::Pieces(codes)).expect("sent");
}

/// The view on the screen.
pub(super) fn shown(app: &App) -> ui_model::View {
    ui_model::view(app.session(), app.ui(), &app.opponent, app.now())
}
