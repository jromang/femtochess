use super::support::*;
use super::*;

/// A loudspeaker at 24 kHz that keeps what it is given to play, for the test to take its samples.
struct TestSpeaker(Arc<Mutex<Option<Arc<dyn AudioSource>>>>);

impl AudioOut for TestSpeaker {
    fn sample_rate(&self) -> u32 {
        24_000
    }

    fn play(&mut self, source: Arc<dyn AudioSource>) {
        if let Ok(mut given) = self.0.lock() {
            *given = Some(source);
        }
    }
}

/// Everything `source` plays until nothing more is to come, 256 samples at a time.
fn take_all(source: &dyn AudioSource) -> Vec<i16> {
    let mut out = Vec::new();
    loop {
        let mut chunk = [0i16; 256];
        let more = source.fill(&mut chunk);
        out.extend(chunk);
        if !more {
            return out;
        }
    }
}

/// The engine's move is heard as before the voice had its own thread: its cue, then the voice's
/// sentence (with the English man's voice, which the preferences' "en-m" stands for), sample for sample, and the application's tick does not wait for the
/// decoding.
#[test]
#[ignore = "needs the fetched data"]
fn the_engines_move_is_heard_its_cue_then_the_voice() {
    let card = empty_card("heard");
    let source = femtochess_test_support::data("");
    let voices = card_voices(&FolderFiles::new(source.clone()));
    let (sound, index) = voice::paths(voices.pack("en-m").expect("an English man's voice"));
    std::fs::create_dir_all(card.join(voice::DIR)).expect("folder");
    for path in [&sound, &index] {
        std::fs::copy(source.join(path), card.join(path)).expect("copied");
    }
    let given = Arc::new(Mutex::new(None));
    let speaker = given.clone();
    let mut capabilities = capabilities(true);
    capabilities.audio_out = true;
    let (events, board) = mpsc::channel();
    let parts = Parts {
        capabilities,
        card: card.clone(),
        store: Box::new(SharedStore::default()),
        clock: Box::new(TestClock::at(Some(DEC_15_2330))),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(MemorySecrets::default()) as Box<dyn Secrets>),
        threads: Arc::new(StdThreads),
        board: Some(board),
        board_requests: None,
        speaker: Some(Box::new(move || {
            Ok(Box::new(TestSpeaker(speaker)) as Box<dyn AudioOut>)
        })),
        phone: None,
        network: None,
        free_space: None,
        update: None,
    };
    let config = Config {
        seed: 1,
        ..Config::default()
    };
    let mut app = App::new(config, parts).expect("the application");
    let source = given
        .lock()
        .expect("given")
        .clone()
        .expect("the loudspeaker plays the application's sounds");
    assert!(app.voice.is_some());
    // The board turned round: the player has Black, the engine opens. What the start says is
    // taken before the engine has moved (it thinks for 0.8 s at least).
    let codes = codes_from_board(&Board::new(), Orientation::BlackBottom);
    events.send(BoardEvent::Pieces(codes)).expect("sent");
    app.tick();
    take_all(source.as_ref());
    let mut longest = Duration::ZERO;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !matches!(app.session().phase(), Phase::EngineMoveToPlay(_)) {
        assert!(Instant::now() < deadline, "the engine did not move");
        let tick = Instant::now();
        app.tick();
        longest = longest.max(tick.elapsed());
        std::thread::sleep(Duration::from_millis(10));
    }
    let Phase::EngineMoveToPlay(m) = app.session().phase() else {
        panic!("the engine's move to play");
    };
    let mut expected = femtochess_audio::synth::render(Cue::EngineMove, 24_000);
    let files = FolderFiles::new(card.clone());
    let voices = card_voices(&files);
    let mut pack = open_voice(&files, voices.pack("en-m").expect("a pack"))
        .and_then(|open| open())
        .expect("the voice");
    let ids = voice::move_clips(app.session().game().current(), m);
    let said = pack.sentence(&ids, 24_000).expect("read");
    expected.extend(said.expect("said"));
    let player = app.speaker.as_ref().expect("the loudspeaker");
    while !player.decoded() {
        assert!(Instant::now() < deadline, "the voice decodes too slowly");
        std::thread::sleep(Duration::from_millis(2));
    }
    let played = take_all(source.as_ref());
    assert!(played.len() >= expected.len());
    assert!(
        played[..expected.len()] == expected[..],
        "not the same sound"
    );
    assert!(played[expected.len()..].iter().all(|&s| s == 0));
    eprintln!("the longest tick: {longest:?}");
    let _ = std::fs::remove_dir_all(card);
}
