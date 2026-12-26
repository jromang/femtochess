//! The updates' two ends: the releases' server, and the firmware that installs them.

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use ed25519_dalek::Signer as _;
use femtochess_app::Updates;
use femtochess_platform::{Http, HttpRequest, HttpResponse, NewImage, Update};
use femtochess_sdpack::{File, Firmware, Item, Manifest, Trusted, Version, hex, parse_key};
use sha2::Digest as _;

use super::{Card, Device, HANG, Radio, Setup, Silent, locked, network_of};

const RELEASES: &str = "https://releases.test/main";
/// Release 0.2.0's firmware image, and its one file for the card.
pub(crate) const IMAGE: &[u8] = b"FemtoChess 0.2.0";
pub(crate) const NOTES: &[u8] = b"Notes of release 0.2.0";

/// The firmware's side of the updates: its version, and what it was asked (installs, confirms);
/// why its last install failed, said once.
#[derive(Clone, Debug)]
pub(crate) struct FakeUpdate {
    version: &'static str,
    asked: Arc<Mutex<Vec<String>>>,
    failed: Option<String>,
    /// The flash cannot be written.
    broken: bool,
}

impl FakeUpdate {
    pub(crate) fn of(version: &'static str) -> FakeUpdate {
        FakeUpdate {
            version,
            asked: Arc::default(),
            failed: None,
            broken: false,
        }
    }

    /// The same, which cannot install anything.
    pub(crate) fn that_installs_nothing(version: &'static str) -> FakeUpdate {
        FakeUpdate {
            broken: true,
            ..FakeUpdate::of(version)
        }
    }

    /// The same, whose last install failed.
    pub(crate) fn after_a_failure(version: &'static str) -> FakeUpdate {
        FakeUpdate {
            failed: Some("the image's SHA-256 is not the manifest's".into()),
            ..FakeUpdate::of(version)
        }
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        locked(&self.asked).clone()
    }
}

impl Update for FakeUpdate {
    fn version(&self) -> String {
        self.version.into()
    }

    fn install(&mut self, image: &NewImage<'_>) -> std::io::Result<()> {
        let NewImage {
            path,
            version,
            sha256,
        } = image;
        locked(&self.asked).push(format!("install {path} {version} {sha256}"));
        if self.broken {
            return Err(std::io::Error::other("the flash is worn out"));
        }
        Ok(())
    }

    fn confirm(&mut self) -> std::io::Result<()> {
        locked(&self.asked).push("confirm".into());
        Ok(())
    }

    fn failed_install(&mut self) -> Option<String> {
        self.failed.take()
    }
}

/// The releases' server: what it serves at each URL, and how often it was asked.
#[derive(Clone, Debug, Default)]
pub(crate) struct Releases(Arc<Mutex<Server>>);

#[derive(Debug, Default)]
struct Server {
    bodies: HashMap<String, Vec<u8>>,
    /// The answers that stall, once.
    streams: HashMap<String, Stream>,
    asked: usize,
}

impl Releases {
    pub(crate) const IMAGE_URL: &str = "https://files.test/femtochess.bin";
    pub(crate) const NOTES_URL: &str = "https://files.test/notes.txt";

    /// Where the signature of the release's manifest is.
    pub(crate) fn signature_url() -> String {
        format!("{RELEASES}/latest.json.sig")
    }

    /// Release 0.2.0 published.
    pub(crate) fn publish() -> Releases {
        Releases::publish_files(IMAGE, NOTES)
    }

    /// Release 0.2.0 published, signed with the test key: a firmware, and a file for the card.
    pub(crate) fn publish_files(image: &[u8], notes: &[u8]) -> Releases {
        let sha = |bytes: &[u8]| hex(&sha2::Sha256::digest(bytes));
        let version = || Version::parse("0.2.0").expect("a version");
        let manifest = Manifest {
            schema: 2,
            release: Some(version()),
            keys: None,
            comment: None,
            firmware: Some(Firmware {
                board: femtochess_update::BOARD.into(),
                version: version(),
                url: Releases::IMAGE_URL.into(),
                size: image.len() as u64,
                sha256: sha(image),
            }),
            items: vec![Item {
                id: "notes".into(),
                title: "Release notes".into(),
                detail: String::new(),
                default: true,
                files: vec![File {
                    path: "books/notes.txt".into(),
                    url: Some(Releases::NOTES_URL.into()),
                    join: None,
                    parts: Vec::new(),
                    size: notes.len() as u64,
                    sha256: sha(notes),
                }],
            }],
        };
        let json = manifest.to_json();
        let seed =
            parse_key(include_bytes!("../../../../sdpack/keys/test.key")).expect("the test key");
        let signature = ed25519_dalek::SigningKey::from_bytes(&seed).sign(&json);
        let releases = Releases::default();
        releases.serve(&format!("{RELEASES}/latest.json"), &json);
        releases.serve(&Releases::signature_url(), &signature.to_bytes());
        releases.serve(Releases::IMAGE_URL, image);
        releases.serve(Releases::NOTES_URL, notes);
        releases
    }

    /// Serves `body` at `url` from now on: what it served there before.
    pub(crate) fn serve(&self, url: &str, body: &[u8]) -> Option<Vec<u8>> {
        locked(&self.0).bodies.insert(url.into(), body.to_vec())
    }

    /// The next answer at `url` starts, and stays there until the test cuts it.
    pub(crate) fn stall(&self, url: &str) -> Stalled {
        let (line, cut) = mpsc::channel();
        let (reader, read) = mpsc::channel();
        let stream = Stream { reader, cut };
        locked(&self.0).streams.insert(url.into(), stream);
        Stalled { line, read }
    }

    /// How many requests it had.
    pub(crate) fn asked(&self) -> usize {
        locked(&self.0).asked
    }
}

/// A device of firmware 0.1.0 that takes its releases from `releases` (trusting the test key),
/// its radio out of reach of any network.
pub(crate) fn updating<'a>(card: &'a Card, releases: &Releases, update: &FakeUpdate) -> Setup<'a> {
    let mut setup = Setup::on(card);
    setup.capabilities.wifi = true;
    setup.network = Some(network_of(Silent, releases.clone()));
    setup.update = Some(Box::new(update.clone()));
    setup.config.updates = Updates {
        source: femtochess_update::Source {
            base: RELEASES.into(),
            trusted: Trusted::ReleaseAndTest,
            board: femtochess_update::BOARD.into(),
        },
        automatic: true,
    };
    setup
}

/// The same, switched on and on its network.
pub(crate) fn connected(mut setup: Setup<'_>, releases: &Releases) -> Device {
    let (radio, join, secrets) = Radio::new();
    setup.secrets = secrets;
    setup.network = Some(network_of(radio, releases.clone()));
    let mut device = setup.start();
    device.tick();
    assert_eq!(releases.asked(), 0, "not without Wi-Fi");
    join.send(()).expect("the radio waits");
    device.until_connected();
    device
}

impl Http for Releases {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        let mut server = locked(&self.0);
        server.asked += 1;
        let body: Option<Box<dyn Read + Send>> = match server.streams.remove(request.url) {
            Some(stream) => Some(Box::new(stream)),
            None => match server.bodies.get(request.url) {
                Some(body) => Some(Box::new(Cursor::new(body.clone()))),
                None => None,
            },
        };
        Ok(HttpResponse {
            status: if body.is_some() { 200 } else { 404 },
            headers: Vec::new(),
            body: body.unwrap_or_else(|| Box::new(std::io::empty())),
        })
    }
}

/// A body that never comes: whoever reads it waits until it is cut.
#[derive(Debug)]
struct Stream {
    reader: Sender<()>,
    cut: Receiver<()>,
}

impl Read for Stream {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        // Nobody waits for it: it is cut already.
        if self.reader.send(()).is_ok() {
            self.cut.recv().expect_err("nothing is ever sent");
        }
        Err(std::io::ErrorKind::ConnectionReset.into())
    }
}

/// The test's end of a body that never comes.
#[derive(Debug)]
pub(crate) struct Stalled {
    line: Sender<()>,
    read: Receiver<()>,
}

impl Stalled {
    /// Waits until the device reads it.
    pub(crate) fn until_read(&self) {
        self.read.recv_timeout(HANG).expect("the body is read");
    }

    /// The connection is lost.
    pub(crate) fn cut(self) {
        drop(self.line);
    }
}
