//! The service against a fake server, which serves releases signed by the test key, and a card in
//! memory.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ed25519_dalek::{Signer as _, SigningKey};
use femtochess_platform::{Files, Http, HttpRequest, HttpResponse, ReadSeek, Threads};
use femtochess_sdpack::{
    CARD_RECORD, CardRecord, File, Firmware, Item, Join, Manifest, Trusted, hex, parse_key,
};
use sha2::{Digest, Sha256};

use super::*;

const BASE: &str = "https://releases.test/main";

/// The test key's private half, committed with sdpack.
fn test_key() -> SigningKey {
    let seed = parse_key(include_bytes!("../../sdpack/keys/test.key")).expect("the test key");
    SigningKey::from_bytes(&seed)
}

fn version(text: &str) -> Version {
    Version::parse(text).expect("a version")
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// How the fake server answers a URL.
#[derive(Clone)]
enum Answer {
    /// The body, whole.
    Body(Vec<u8>),
    /// The body, cut after so many bytes (an error then).
    Cut(Vec<u8>, usize),
    /// The body, slowly: a kilobyte every few milliseconds.
    Slow(Vec<u8>),
    Status(u16),
}

/// A server of URLs, which the test fills; an URL it does not know is not found, and it cannot be
/// reached at all while `offline`.
#[derive(Clone, Default)]
struct FakeHttp {
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    offline: Arc<Mutex<bool>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl FakeHttp {
    fn serve(&self, url: &str, answer: Answer) {
        lock(&self.answers).insert(url.to_string(), answer);
    }

    fn asked(&self) -> Vec<String> {
        lock(&self.asked).clone()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A body that fails after `left` bytes, or comes slowly.
struct Body {
    bytes: Vec<u8>,
    at: usize,
    cut: Option<usize>,
    slow: bool,
}

impl Read for Body {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cut.is_some_and(|cut| self.at >= cut) {
            return Err(std::io::ErrorKind::ConnectionReset.into());
        }
        let mut end = self.bytes.len().min(self.at + buf.len());
        if let Some(cut) = self.cut {
            end = end.min(cut);
        }
        if self.slow {
            end = end.min(self.at + 1024);
            std::thread::sleep(Duration::from_millis(2));
        }
        let n = end - self.at;
        buf[..n].copy_from_slice(&self.bytes[self.at..end]);
        self.at = end;
        Ok(n)
    }
}

impl Http for FakeHttp {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        lock(&self.asked).push(request.url.to_string());
        if *lock(&self.offline) {
            return Err(std::io::ErrorKind::NotConnected.into());
        }
        let answer = lock(&self.answers).get(request.url).cloned();
        let (status, bytes, cut, slow) = match answer {
            Some(Answer::Body(bytes)) => (200, bytes, None, false),
            Some(Answer::Cut(bytes, at)) => (200, bytes, Some(at), false),
            Some(Answer::Slow(bytes)) => (200, bytes, None, true),
            Some(Answer::Status(status)) => (status, Vec::new(), None, false),
            None => (404, Vec::new(), None, false),
        };
        Ok(HttpResponse {
            status,
            headers: Vec::new(),
            body: Box::new(Body {
                bytes,
                at: 0,
                cut,
                slow,
            }),
        })
    }
}

/// The updates' thread, as std starts it.
struct StdThreads;

impl Threads for StdThreads {
    fn spawn(
        &self,
        name: &str,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new().name(name.into()).spawn(run)
    }
}

/// A card in memory, with so much free space.
#[derive(Clone, Default)]
struct MemoryCard {
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    free: Arc<Mutex<Option<u64>>>,
}

impl MemoryCard {
    fn with(files: &[(&str, &[u8])]) -> MemoryCard {
        let card = MemoryCard::default();
        for (path, bytes) in files {
            lock(&card.files).insert(path.to_string(), bytes.to_vec());
        }
        card
    }

    fn get(&self, path: &str) -> Option<Vec<u8>> {
        lock(&self.files).get(path).cloned()
    }

    fn all(&self) -> BTreeMap<String, Vec<u8>> {
        lock(&self.files).clone()
    }

    fn record(&self) -> Option<CardRecord> {
        CardRecord::parse(&self.get(CARD_RECORD)?).ok()
    }
}

/// What is written to a file of the memory card: there once flushed.
struct MemoryWriter {
    card: MemoryCard,
    path: String,
    bytes: Vec<u8>,
}

impl Write for MemoryWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        lock(&self.card.files).insert(self.path.clone(), self.bytes.clone());
        Ok(())
    }
}

impl Files for MemoryCard {
    fn write(&mut self, path: &str, data: &[u8]) -> std::io::Result<()> {
        lock(&self.files).insert(path.to_string(), data.to_vec());
        Ok(())
    }

    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.get(path)
            .ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }

    fn open(&self, path: &str) -> std::io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(std::io::Cursor::new(self.read(path)?)))
    }

    fn create(&mut self, path: &str) -> std::io::Result<Box<dyn Write + Send>> {
        lock(&self.files).insert(path.to_string(), Vec::new());
        Ok(Box::new(MemoryWriter {
            card: self.clone(),
            path: path.to_string(),
            bytes: Vec::new(),
        }))
    }

    fn rename(&mut self, from: &str, to: &str) -> std::io::Result<()> {
        let mut files = lock(&self.files);
        let bytes = files.remove(from).ok_or(std::io::ErrorKind::NotFound)?;
        files.insert(to.to_string(), bytes);
        Ok(())
    }

    fn remove(&mut self, path: &str) -> std::io::Result<()> {
        lock(&self.files).remove(path);
        Ok(())
    }

    fn exists(&self, path: &str) -> bool {
        lock(&self.files).contains_key(path)
    }

    fn list(&self, path: &str) -> std::io::Result<Vec<String>> {
        let folder = format!("{path}/");
        Ok(lock(&self.files)
            .keys()
            .filter_map(|file| file.strip_prefix(&folder))
            .filter(|name| !name.contains('/'))
            .map(str::to_string)
            .collect())
    }

    fn free_space(&self) -> std::io::Result<u64> {
        lock(&self.free).ok_or_else(|| std::io::ErrorKind::Unsupported.into())
    }
}

/// A file of a release: its content, served at its URL.
fn file(path: &str, content: &[u8]) -> File {
    File {
        path: path.into(),
        url: Some(format!("https://files.test/{path}")),
        join: None,
        parts: Vec::new(),
        size: content.len() as u64,
        sha256: sha256(content),
    }
}

fn item(id: &str, title: &str, files: Vec<File>) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        detail: format!("about {title}"),
        default: true,
        files,
    }
}

/// The contents of the files, by version.
const MAIA_1: &[u8] = b"Maia's weights, first";
const MAIA_2: &[u8] = b"Maia's weights, better ones";
const AL: &[u8] = b"Al's voice";
const NL: &[u8] = b"Henri's Dutch voice";
/// The opening names in two parts, each with its header, as Lichess's files are.
const PART_A: &[u8] = b"eco\tname\tpgn\nA00\tPolish Opening\t1. b4\n";
const PART_B: &[u8] = b"eco\tname\tpgn\nB00\tKing's Pawn\t1. e4\n";
const JOINED: &[u8] = b"eco\tname\tpgn\nA00\tPolish Opening\t1. b4\nB00\tKing's Pawn\t1. e4\n";
const IMAGE: &[u8] = b"the firmware 0.2.0, its image";

fn maia(content: &[u8]) -> Item {
    item(
        "maia",
        "Maia-3 5M",
        vec![file("engines/maia3/maia3-5m-int8.safetensors", content)],
    )
}

fn voices() -> Item {
    item(
        "voice-en",
        "English voices",
        vec![file("voices/en-al.opus", AL)],
    )
}

fn dutch() -> Item {
    item(
        "voice-nl",
        "Dutch voices",
        vec![file("voices/nl-henri.opus", NL)],
    )
}

/// The opening names, joined from two parts.
fn openings() -> Item {
    let mut names = file("books/openings.tsv", JOINED);
    names.url = None;
    names.join = Some(Join::Tsv);
    names.parts = vec![
        "https://files.test/a.tsv".into(),
        "https://files.test/b.tsv".into(),
    ];
    item("openings", "Opening names", vec![names])
}

fn manifest(release: &str, firmware: Option<&str>, items: Vec<Item>) -> Manifest {
    Manifest {
        schema: 2,
        release: Some(version(release)),
        keys: None,
        comment: None,
        firmware: firmware.map(|v| Firmware {
            board: BOARD.into(),
            version: version(v),
            url: format!("https://files.test/femtochess-{v}.bin"),
            size: IMAGE.len() as u64,
            sha256: sha256(IMAGE),
        }),
        items,
    }
}

/// The world of a test: the server, the card, and the service between them, its firmware 0.1.0.
struct World {
    http: FakeHttp,
    card: MemoryCard,
    service: Service,
}

impl World {
    /// A card filled from release 0.1.0 with Maia, the English voices and the opening names (not
    /// the Dutch voices), as the installer leaves it; the server's files, of every release.
    fn new(trusted: Trusted) -> World {
        let first = manifest(
            "0.1.0",
            Some("0.1.0"),
            vec![maia(MAIA_1), voices(), openings(), dutch()],
        );
        let record = CardRecord::new(first, &["maia", "voice-en", "openings"]);
        let card = MemoryCard::with(&[
            ("engines/maia3/maia3-5m-int8.safetensors", MAIA_1),
            ("voices/en-al.opus", AL),
            ("books/openings.tsv", JOINED),
            ("games/kept.pgn", b"1. e4 *"),
        ]);
        lock(&card.files).insert(CARD_RECORD.into(), record.to_json());
        World::on(card, trusted)
    }

    fn on(card: MemoryCard, trusted: Trusted) -> World {
        let http = FakeHttp::default();
        for (url, bytes) in [
            (
                "https://files.test/engines/maia3/maia3-5m-int8.safetensors",
                MAIA_2,
            ),
            ("https://files.test/voices/en-al.opus", AL),
            ("https://files.test/voices/nl-henri.opus", NL),
            ("https://files.test/a.tsv", PART_A),
            ("https://files.test/b.tsv", PART_B),
            ("https://files.test/femtochess-0.2.0.bin", IMAGE),
        ] {
            http.serve(url, Answer::Body(bytes.to_vec()));
        }
        let service = Service::start(
            &StdThreads,
            Arc::new(http.clone()),
            Box::new(card.clone()),
            Source {
                base: BASE.into(),
                trusted,
                board: BOARD.into(),
            },
            version("0.1.0"),
        );
        World {
            http,
            card,
            service,
        }
    }

    /// Publishes `manifest`, signed by `key`.
    fn publish(&self, manifest: &Manifest, key: &SigningKey) -> (Vec<u8>, Vec<u8>) {
        let json = manifest.to_json();
        let signature = key.sign(&json).to_bytes().to_vec();
        self.http
            .serve(&format!("{BASE}/latest.json"), Answer::Body(json.clone()));
        self.http.serve(
            &format!("{BASE}/latest.json.sig"),
            Answer::Body(signature.clone()),
        );
        (json, signature)
    }

    /// The next news.
    fn next(&self) -> State {
        self.service
            .wait(Duration::from_secs(10))
            .expect("news from the service")
    }

    /// The news after the progress of a download.
    fn settled(&self) -> State {
        loop {
            match self.next() {
                State::Downloading { .. } | State::Checking => {}
                other => return other,
            }
        }
    }

    fn check(&self) -> State {
        self.service.send(Request::Check);
        assert_eq!(self.next(), State::Checking);
        self.next()
    }

    fn available(&self) -> Available {
        match self.check() {
            State::Available(available) => *available,
            other => panic!("not available: {other:?}"),
        }
    }

    fn download(&self, accepted: &[&str]) -> State {
        self.service.send(Request::Download {
            accepted: accepted
                .iter()
                .map(std::string::ToString::to_string)
                .collect(),
        });
        self.settled()
    }

    /// No file being downloaded is left on the card.
    fn no_parts(&self) {
        let parts: Vec<String> = self
            .card
            .all()
            .into_keys()
            .filter(|path| path.ends_with(PART))
            .collect();
        assert!(parts.is_empty(), "{parts:?}");
    }
}

/// Release 0.2.0: the firmware 0.2.0, Maia's better weights, the same voices and names, the
/// Dutch voices still offered.
fn release_0_2_0() -> Manifest {
    manifest(
        "0.2.0",
        Some("0.2.0"),
        vec![maia(MAIA_2), voices(), openings(), dutch()],
    )
}

fn names(files: &[NewFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

#[test]
fn a_good_release_is_downloaded_firmware_and_card() {
    let world = World::new(Trusted::ReleaseAndTest);
    let (json, signature) = world.publish(&release_0_2_0(), &test_key());
    let available = world.available();
    assert_eq!(available.release, version("0.2.0"));
    assert_eq!(
        available.firmware,
        Some(NewFirmware {
            sha256: hex(&Sha256::digest(IMAGE)),
            version: version("0.2.0"),
            size: IMAGE.len() as u64
        })
    );
    assert_eq!(
        names(&available.files),
        ["engines/maia3/maia3-5m-int8.safetensors"]
    );
    assert_eq!(available.files[0].item, "Maia-3 5M");
    assert_eq!(available.bytes, (MAIA_2.len() + IMAGE.len()) as u64);
    assert_eq!(available.removed, 0);
    assert!(available.offered.is_empty(), "the Dutch voices were known");
    assert!(available.changes());

    world.service.send(Request::Download {
        accepted: Vec::new(),
    });
    let mut last = 0;
    let ready = loop {
        match world.next() {
            State::Downloading { done, total, .. } => {
                assert!(done >= last && done <= total);
                assert_eq!(total, available.bytes);
                last = done;
            }
            other => break other,
        }
    };
    assert_eq!(last, available.bytes, "the progress up to the end");
    assert_eq!(ready, State::Ready { firmware: true });
    let card = &world.card;
    assert_eq!(
        card.get("engines/maia3/maia3-5m-int8.safetensors")
            .as_deref(),
        Some(MAIA_2)
    );
    assert_eq!(card.get(FIRMWARE).as_deref(), Some(IMAGE));
    assert_eq!(card.get(MANIFEST), Some(json), "exactly as signed");
    assert_eq!(card.get(SIGNATURE), Some(signature));
    assert_eq!(card.get("games/kept.pgn").as_deref(), Some(&b"1. e4 *"[..]));
    let record = card.record().expect("the new record");
    assert_eq!(record.manifest, release_0_2_0());
    assert_eq!(record.installed, ["maia", "voice-en", "openings"]);
    world.no_parts();
    // Checked again: the card is the release's; only the firmware, not installed yet.
    let again = world.available();
    assert!(again.files.is_empty() && again.firmware.is_some());
}

#[test]
fn a_release_not_signed_by_a_trusted_key_is_refused() {
    // A byte changed after signing.
    let world = World::new(Trusted::ReleaseAndTest);
    let (mut json, signature) = world.publish(&release_0_2_0(), &test_key());
    json[10] ^= 1;
    world
        .http
        .serve(&format!("{BASE}/latest.json"), Answer::Body(json));
    assert_eq!(world.check(), State::Failed(Failure::Signature));
    // A signature cut short.
    world.publish(&release_0_2_0(), &test_key());
    world.http.serve(
        &format!("{BASE}/latest.json.sig"),
        Answer::Body(signature[..63].to_vec()),
    );
    assert_eq!(world.check(), State::Failed(Failure::Signature));
    // Another key's.
    world.publish(&release_0_2_0(), &SigningKey::from_bytes(&[7; 32]));
    assert_eq!(world.check(), State::Failed(Failure::Signature));
    // The test key, where only the release key is trusted.
    let world = World::new(Trusted::Release);
    world.publish(&release_0_2_0(), &test_key());
    assert_eq!(world.check(), State::Failed(Failure::Signature));
    // Nothing downloads without a release checked.
    world.service.send(Request::Download {
        accepted: Vec::new(),
    });
    assert_eq!(world.next(), State::Idle);
    assert!(world.card.get(FIRMWARE).is_none());
}

#[test]
fn a_file_not_the_releases_is_refused_and_nothing_changes() {
    let world = World::new(Trusted::ReleaseAndTest);
    // The voices change too, and come first; Maia's weights served are not those the release
    // names.
    let al_2 = b"Al's voice, again".as_slice();
    let mut voices = voices();
    voices.files[0] = file("voices/en-al.opus", al_2);
    world.http.serve(
        "https://files.test/voices/en-al.opus",
        Answer::Body(al_2.to_vec()),
    );
    let release = manifest(
        "0.2.0",
        Some("0.2.0"),
        vec![voices, maia(MAIA_2), openings(), dutch()],
    );
    world.publish(&release, &test_key());
    world.http.serve(
        "https://files.test/engines/maia3/maia3-5m-int8.safetensors",
        Answer::Body(b"Maia's weights, other ones!".to_vec()),
    );
    let before = world.card.all();
    let available = world.available();
    assert_eq!(names(&available.files).len(), 2);
    assert_eq!(
        world.download(&[]),
        State::Failed(Failure::File(
            "engines/maia3/maia3-5m-int8.safetensors".into()
        ))
    );
    assert_eq!(
        world.card.all(),
        before,
        "the voice downloaded first, not used"
    );
    // Longer than the release says: refused as it comes.
    world.http.serve(
        "https://files.test/engines/maia3/maia3-5m-int8.safetensors",
        Answer::Body([MAIA_2, b"and more"].concat()),
    );
    assert_eq!(
        world.download(&[]),
        State::Failed(Failure::File(
            "engines/maia3/maia3-5m-int8.safetensors".into()
        ))
    );
    assert_eq!(world.card.all(), before);
    // Right again: tried again after the failure, without a check.
    world.http.serve(
        "https://files.test/engines/maia3/maia3-5m-int8.safetensors",
        Answer::Body(MAIA_2.to_vec()),
    );
    assert_eq!(world.download(&[]), State::Ready { firmware: true });
    assert_eq!(world.card.get("voices/en-al.opus").as_deref(), Some(al_2));
}

#[test]
fn a_connection_cut_halfway_changes_nothing() {
    let world = World::new(Trusted::ReleaseAndTest);
    world.publish(&release_0_2_0(), &test_key());
    world.http.serve(
        "https://files.test/femtochess-0.2.0.bin",
        Answer::Cut(IMAGE.to_vec(), IMAGE.len() / 2),
    );
    let before = world.card.all();
    world.available();
    assert_eq!(world.download(&[]), State::Failed(Failure::Cut));
    assert_eq!(world.card.all(), before, "Maia's new weights not used");
    world.no_parts();
    // A body that ends early, without an error.
    world.http.serve(
        "https://files.test/femtochess-0.2.0.bin",
        Answer::Body(IMAGE[..10].to_vec()),
    );
    assert_eq!(world.download(&[]), State::Failed(Failure::Cut));
    assert_eq!(world.card.all(), before);
    // The server lost, then an error status.
    *lock(&world.http.offline) = true;
    assert_eq!(world.check(), State::Failed(Failure::Offline));
    *lock(&world.http.offline) = false;
    world.http.serve(
        "https://files.test/femtochess-0.2.0.bin",
        Answer::Status(503),
    );
    world.available();
    assert_eq!(world.download(&[]), State::Failed(Failure::Server(503)));
    world
        .http
        .serve(&format!("{BASE}/latest.json"), Answer::Status(404));
    assert_eq!(world.check(), State::Failed(Failure::Server(404)));
    assert_eq!(world.card.all(), before);
}

#[test]
fn a_release_of_the_card_alone() {
    let world = World::new(Trusted::ReleaseAndTest);
    // The same firmware, and none at all: the card's files only.
    for firmware in [Some("0.1.0"), None] {
        let world = World::on(world.card.clone(), Trusted::ReleaseAndTest);
        let release = manifest(
            "0.1.1",
            firmware,
            vec![maia(MAIA_2), voices(), openings(), dutch()],
        );
        world.publish(&release, &test_key());
        let available = world.available();
        assert_eq!(available.firmware, None);
        assert_eq!(available.bytes, MAIA_2.len() as u64);
        assert_eq!(world.download(&[]), State::Ready { firmware: false });
        assert!(world.card.get(FIRMWARE).is_none() && world.card.get(MANIFEST).is_none());
        assert_eq!(
            world.card.record().map(|r| r.manifest.release),
            Some(Some(version("0.1.1")))
        );
        assert_eq!(
            world.check(),
            State::UpToDate {
                version: version("0.1.1")
            }
        );
        // The card back to 0.1.0's for the next.
        lock(&world.card.files).insert(
            "engines/maia3/maia3-5m-int8.safetensors".into(),
            MAIA_1.to_vec(),
        );
        let first = manifest(
            "0.1.0",
            Some("0.1.0"),
            vec![maia(MAIA_1), voices(), openings(), dutch()],
        );
        let record = CardRecord::new(first, &["maia", "voice-en", "openings"]);
        lock(&world.card.files).insert(CARD_RECORD.into(), record.to_json());
    }
}

#[test]
fn a_release_of_the_firmware_alone() {
    let world = World::new(Trusted::ReleaseAndTest);
    let release = manifest(
        "0.2.0",
        Some("0.2.0"),
        vec![maia(MAIA_1), voices(), openings(), dutch()],
    );
    world.publish(&release, &test_key());
    let available = world.available();
    assert!(available.files.is_empty());
    assert_eq!(available.bytes, IMAGE.len() as u64);
    let before = world.card.all();
    assert_eq!(world.download(&[]), State::Ready { firmware: true });
    let after = world.card.all();
    for (path, bytes) in &before {
        if path != CARD_RECORD {
            assert_eq!(after.get(path), Some(bytes), "{path}");
        }
    }
    assert_eq!(world.card.get(FIRMWARE).as_deref(), Some(IMAGE));
    // A firmware no newer, or another board's: nothing.
    let mut other = release_0_2_0();
    other.items = vec![maia(MAIA_1), voices(), openings(), dutch()];
    if let Some(firmware) = other.firmware.as_mut() {
        firmware.board = "another".into();
    }
    world.publish(&other, &test_key());
    assert_eq!(
        world.check(),
        State::UpToDate {
            version: version("0.2.0")
        }
    );
}

#[test]
fn offered_items_only_when_accepted() {
    // The Dutch voices new in 0.2.0, with a third item the card never knew.
    let first = manifest("0.1.0", None, vec![maia(MAIA_1), voices(), openings()]);
    let card = MemoryCard::with(&[
        ("engines/maia3/maia3-5m-int8.safetensors", MAIA_1),
        ("voices/en-al.opus", AL),
        ("books/openings.tsv", JOINED),
    ]);
    let record = CardRecord::new(first, &["maia", "voice-en", "openings"]);
    lock(&card.files).insert(CARD_RECORD.into(), record.to_json());
    let world = World::on(card, Trusted::ReleaseAndTest);
    let release = manifest(
        "0.2.0",
        None,
        vec![maia(MAIA_1), voices(), openings(), dutch()],
    );
    world.publish(&release, &test_key());
    let available = world.available();
    assert!(!available.changes(), "only an offer");
    assert_eq!(
        available.offered,
        [Offer {
            id: "voice-nl".into(),
            title: "Dutch voices".into(),
            detail: "about Dutch voices".into(),
            size: NL.len() as u64,
        }]
    );
    assert_eq!(available.bytes_with(&["voice-nl"]), NL.len() as u64);
    assert_eq!(available.bytes_with::<&str>(&[]), 0);
    // Accepted: downloaded, and on the record.
    assert_eq!(
        world.download(&["voice-nl", "nowhere"]),
        State::Ready { firmware: false }
    );
    assert_eq!(world.card.get("voices/nl-henri.opus").as_deref(), Some(NL));
    assert_eq!(
        world.card.record().map(|r| r.installed),
        Some(vec![
            "maia".into(),
            "voice-en".into(),
            "openings".into(),
            "voice-nl".into()
        ])
    );
    assert_eq!(
        world.check(),
        State::UpToDate {
            version: version("0.2.0")
        }
    );
}

#[test]
fn an_offer_left_is_not_downloaded() {
    let world = World::new(Trusted::ReleaseAndTest);
    // Gaia's network, new in this release, beside Maia's better weights.
    let gaia = item(
        "gaia",
        "Gaia's network",
        vec![file("engines/gaia/gaianet.bin", b"Gaia")],
    );
    world.http.serve(
        "https://files.test/engines/gaia/gaianet.bin",
        Answer::Body(b"Gaia".to_vec()),
    );
    let release = manifest(
        "0.2.0",
        None,
        vec![maia(MAIA_2), voices(), openings(), dutch(), gaia],
    );
    world.publish(&release, &test_key());
    let available = world.available();
    assert_eq!(available.offered.len(), 1);
    assert_eq!(world.download(&[]), State::Ready { firmware: false });
    assert!(!world.card.exists("engines/gaia/gaianet.bin"));
    let record = world.card.record().expect("a record");
    assert!(!record.is_installed("gaia"));
    // Known now: not offered again (the player can still choose it).
    assert_eq!(
        world.check(),
        State::UpToDate {
            version: version("0.2.0")
        }
    );
}

#[test]
fn a_card_without_a_record_is_read_from_its_files() {
    // Maia's old weights, the English voices as they are, the opening names of another size; no
    // record, no Dutch voices.
    let card = MemoryCard::with(&[
        ("engines/maia3/maia3-5m-int8.safetensors", MAIA_1),
        ("voices/en-al.opus", AL),
        ("books/openings.tsv", b"eco\tname\tpgn\n"),
    ]);
    let world = World::on(card, Trusted::ReleaseAndTest);
    world.publish(&release_0_2_0(), &test_key());
    let available = world.available();
    assert_eq!(
        names(&available.files),
        [
            "engines/maia3/maia3-5m-int8.safetensors",
            "books/openings.tsv"
        ]
    );
    assert_eq!(
        available
            .offered
            .iter()
            .map(|o| o.id.as_str())
            .collect::<Vec<_>>(),
        ["voice-nl"],
        "what the card does not have"
    );
    assert_eq!(world.download(&[]), State::Ready { firmware: true });
    assert_eq!(
        world.card.get("books/openings.tsv").as_deref(),
        Some(JOINED),
        "joined as the installer joins them"
    );
    let record = world.card.record().expect("a record at last");
    assert_eq!(record.installed, ["maia", "voice-en", "openings"]);
    // A blank card: everything offered.
    let world = World::on(MemoryCard::default(), Trusted::ReleaseAndTest);
    world.publish(&release_0_2_0(), &test_key());
    let available = world.available();
    assert!(available.files.is_empty() && available.firmware.is_some());
    assert_eq!(available.offered.len(), 4);
}

#[test]
fn a_file_gone_from_the_card_is_downloaded_again() {
    let world = World::new(Trusted::ReleaseAndTest);
    lock(&world.card.files).remove("voices/en-al.opus");
    let release = manifest(
        "0.1.0",
        Some("0.1.0"),
        vec![maia(MAIA_1), voices(), openings(), dutch()],
    );
    world.publish(&release, &test_key());
    let available = world.available();
    assert_eq!(names(&available.files), ["voices/en-al.opus"]);
    assert_eq!(world.download(&[]), State::Ready { firmware: false });
    assert_eq!(world.card.get("voices/en-al.opus").as_deref(), Some(AL));
}

#[test]
fn a_file_withdrawn_goes_last() {
    let world = World::new(Trusted::ReleaseAndTest);
    let release = manifest("0.2.0", None, vec![maia(MAIA_2), openings(), dutch()]);
    world.publish(&release, &test_key());
    let available = world.available();
    assert_eq!(available.removed, 1);
    assert_eq!(world.download(&[]), State::Ready { firmware: false });
    assert!(!world.card.exists("voices/en-al.opus"));
    assert!(world.card.exists("games/kept.pgn"), "never the user's");
}

#[test]
fn not_enough_room_on_the_card() {
    let world = World::new(Trusted::ReleaseAndTest);
    world.publish(&release_0_2_0(), &test_key());
    let available = world.available();
    *lock(&world.card.free) = Some(1000);
    let before = world.card.all();
    assert_eq!(
        world.download(&[]),
        State::Failed(Failure::Space {
            needed: available.bytes + service::MARGIN,
            free: 1000
        })
    );
    assert_eq!(world.card.all(), before);
    // Room enough.
    *lock(&world.card.free) = Some(64 << 20);
    assert_eq!(world.download(&[]), State::Ready { firmware: true });
}

#[test]
fn a_download_cancelled_changes_nothing() {
    let world = World::new(Trusted::ReleaseAndTest);
    let big: Vec<u8> = (0..400_000u32).map(|i| (i % 251) as u8).collect();
    let release = manifest(
        "0.2.0",
        Some("0.2.0"),
        vec![maia(&big), voices(), openings(), dutch()],
    );
    world.http.serve(
        "https://files.test/engines/maia3/maia3-5m-int8.safetensors",
        Answer::Slow(big.clone()),
    );
    world.publish(&release, &test_key());
    let available = world.available();
    let before = world.card.all();
    world.service.send(Request::Download {
        accepted: Vec::new(),
    });
    // Under way: cancelled.
    loop {
        match world.next() {
            State::Downloading { done, .. } if done > 0 => break,
            State::Downloading { .. } => {}
            other => panic!("not downloading: {other:?}"),
        }
    }
    world.service.send(Request::Cancel);
    assert_eq!(world.settled(), State::Available(Box::new(available)));
    assert_eq!(world.card.all(), before);
    world.no_parts();
    assert!(
        !world.http.asked().iter().any(|u| u.contains(".bin")),
        "the firmware never asked for"
    );
}

#[test]
fn a_release_for_a_later_femtochess() {
    let world = World::new(Trusted::ReleaseAndTest);
    let json = String::from_utf8(release_0_2_0().to_json())
        .expect("text")
        .replacen("\"schema\": 2", "\"schema\": 3", 1)
        .into_bytes();
    let signature = test_key().sign(&json).to_bytes().to_vec();
    world
        .http
        .serve(&format!("{BASE}/latest.json"), Answer::Body(json));
    world
        .http
        .serve(&format!("{BASE}/latest.json.sig"), Answer::Body(signature));
    assert_eq!(world.check(), State::Failed(Failure::Later));
}

/// A board's hashes, `sha2`'s underneath, counted: SHA-256s and SHA-512s made.
mod board_hashes {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use femtochess_sdpack::hash::Hasher;

    pub(super) static SHA256: AtomicUsize = AtomicUsize::new(0);
    pub(super) static SHA512: AtomicUsize = AtomicUsize::new(0);

    enum Counted {
        Sha256(sha2::Sha256),
        Sha512(sha2::Sha512),
    }

    impl Hasher for Counted {
        fn update(&mut self, data: &[u8]) {
            match self {
                Counted::Sha256(hash) => sha2::Digest::update(hash, data),
                Counted::Sha512(hash) => sha2::Digest::update(hash, data),
            }
        }

        fn finish(self: Box<Self>, out: &mut [u8]) -> bool {
            match *self {
                Counted::Sha256(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
                Counted::Sha512(hash) => out.copy_from_slice(&sha2::Digest::finalize(hash)),
            }
            true
        }
    }

    pub(super) fn sha256() -> Box<dyn Hasher> {
        SHA256.fetch_add(1, Ordering::Relaxed);
        Box::new(Counted::Sha256(sha2::Digest::new()))
    }

    pub(super) fn sha512() -> Box<dyn Hasher> {
        SHA512.fetch_add(1, Ordering::Relaxed);
        Box::new(Counted::Sha512(sha2::Digest::new()))
    }

    pub(super) fn made() -> (usize, usize) {
        (
            SHA256.load(Ordering::Relaxed),
            SHA512.load(Ordering::Relaxed),
        )
    }
}

#[test]
fn a_boards_hashes_check_the_release_the_downloads_and_the_card() {
    use femtochess_sdpack::hash::{self, Hashes};
    // Right ones: the tests running meanwhile get right answers from them too.
    hash::install(Hashes {
        sha256: Some(board_hashes::sha256),
        sha512: Some(board_hashes::sha512),
    });
    // A card without a record: its files hashed (Maia's and the voices', of the release's sizes).
    let card = MemoryCard::with(&[
        (
            "engines/maia3/maia3-5m-int8.safetensors",
            &[0; MAIA_2.len()],
        ),
        ("voices/en-al.opus", AL),
    ]);
    let world = World::on(card, Trusted::ReleaseAndTest);
    world.publish(&release_0_2_0(), &test_key());
    let (sha256, sha512) = board_hashes::made();
    let available = world.available();
    let (checked256, checked512) = board_hashes::made();
    assert!(checked512 > sha512, "the release's signature");
    assert!(checked256 >= sha256 + 2, "the card's two files");
    assert_eq!(available.files.len(), 1, "Maia's new weights");
    assert_eq!(world.download(&[]), State::Ready { firmware: true });
    let (downloaded256, _) = board_hashes::made();
    assert!(
        downloaded256 >= checked256 + 2,
        "Maia's weights and the image"
    );
    assert_eq!(
        world
            .card
            .get("engines/maia3/maia3-5m-int8.safetensors")
            .as_deref(),
        Some(MAIA_2)
    );
    hash::install(Hashes::SOFTWARE);
}
