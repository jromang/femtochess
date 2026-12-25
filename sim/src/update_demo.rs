//! `--update-demo DIR`: an update from release 0.1.0 to 0.2.0, end to end (#58).
//!
//! A server on this PC, in this process, serves release 0.2.0 signed by the test key: the
//! firmware 0.2.0, the opening names changed (joined from two parts, as the installer joins
//! them), a book withdrawn, and Gaia's next network offered. The card is a scratch card of the
//! run's own (`DIR/card`), filled as the installer fills it from release 0.1.0, and the
//! simulator's pretend firmware is 0.1.0 too, whatever the simulator's own version; nothing else
//! is read or written, whatever is on the simulator's card, and nothing leaves this PC.
//!
//! The run: Settings › Updates not checked yet; Wi-Fi joined, the day's check by itself, Home's
//! news; the settings' row and the page of what the release brings; Gaia's network ticked; the
//! download (held at the firmware's start, for its frame); ready; Restart to install, which the
//! simulator's pretend firmware logs and remembers in `DIR/firmware-version`. Saves each screen as
//! a PPM image, writes the card's files as they are then (`DIR/card-after.txt`) with what was
//! expected of them, and quits.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use ed25519_dalek::{Signer as _, SigningKey};
use femtochess_app::App;
use femtochess_sdpack::{CARD_RECORD, CardRecord, File, Firmware, Item, Join, Manifest, Version};
use femtochess_ui::{DeviceWindow, NewGameTouches, ScreenId, SettingsTouches, UpdatesTouches};
use femtochess_ui_model::{UpdateState, WifiRequest};
use sha2::{Digest, Sha256};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, LogicalPosition, Model};

use crate::demo::snapshot;

/// How long a step waits before the run gives up.
const STALL: Duration = Duration::from_secs(60);

/// The screens waited for.
const SETTINGS: ScreenId = ScreenId::Settings;
const HOME: ScreenId = ScreenId::Home;
const UPDATES: ScreenId = ScreenId::Updates;

/// The page's row of Gaia's network: after the firmware, the opening names and the book
/// withdrawn.
const GAIA_ROW: i32 = 3;

/// The sizes of release 0.2.0's files, as the real ones: the firmware's image, Gaia's network.
const IMAGE_SIZE: usize = 13_885_488;
const GAIA_SIZE: usize = 3_249_264;

/// What the server and the script share: the firmware's answer held until the script lets it go.
#[derive(Debug, Default)]
pub(crate) struct Gate {
    state: Mutex<(bool, bool)>,
    changed: Condvar,
}

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, (bool, bool)> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The firmware asked for, its answer held.
    fn reached(&self) -> bool {
        self.lock().0
    }

    fn open(&self) {
        self.lock().1 = true;
        self.changed.notify_all();
    }

    /// Holds the firmware's answer until the script opens the gate (a minute at most).
    fn hold(&self) {
        let mut state = self.lock();
        state.0 = true;
        let _ = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(60), |s| !s.1);
    }
}

/// The run's world: its card, the server's address, the gate, what the card should hold after.
#[derive(Debug)]
pub(crate) struct Setup {
    pub card: PathBuf,
    pub base: String,
    pub gate: Arc<Gate>,
    expected: Vec<(String, Option<String>)>,
}

fn sha256(bytes: &[u8]) -> String {
    femtochess_sdpack::hex(&Sha256::digest(bytes))
}

fn version(text: &str) -> Version {
    Version::parse(text).unwrap_or_else(|_| Version {
        major: 0,
        minor: 0,
        patch: 0,
        pre: String::new(),
        build: String::new(),
    })
}

/// Bytes that look like a file's: the same each run.
fn filler(size: usize, seed: u32) -> Vec<u8> {
    let mut x = seed | 1;
    (0..size)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

/// A part of the opening names, with its header: `count` lines of `release`.
fn names_part(release: &str, from: usize, count: usize) -> Vec<u8> {
    let mut text = String::from("eco\tname\tpgn\n");
    let moves = ["1. b4", "1. e4", "1. d4", "1. c4", "1. Nf3", "1. g3"];
    for i in from..from + count {
        let eco = format!("{}{:02}", ["A", "B", "C", "D", "E"][i % 5], i % 100);
        let _ = writeln!(
            text,
            "{eco}\tOpening {i}, release {release}\t{}",
            moves[i % moves.len()]
        );
    }
    text.into_bytes()
}

/// Parts joined as the installer joins them: the first part's header, then each without its own.
fn joined(parts: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        let body = if at == 0 {
            part
        } else {
            let start = part
                .iter()
                .position(|&b| b == b'\n')
                .map_or(part.len(), |i| i + 1);
            &part[start..]
        };
        out.extend_from_slice(body);
    }
    out
}

/// A file served at `url`.
fn file(path: &str, url: String, bytes: &[u8]) -> File {
    File {
        path: path.into(),
        url: Some(url),
        join: None,
        parts: Vec::new(),
        size: bytes.len() as u64,
        sha256: sha256(bytes),
    }
}

fn item(id: &str, title: &str, detail: &str, files: Vec<File>) -> Item {
    Item {
        id: id.into(),
        title: title.into(),
        detail: detail.into(),
        default: true,
        files,
    }
}

/// The opening names, joined from two parts served at `base`.
fn names(base: &str, release: &str, parts: &[&[u8]]) -> Item {
    let whole = joined(parts);
    let mut names = file("books/openings.tsv", String::new(), &whole);
    names.url = None;
    names.join = Some(Join::Tsv);
    names.parts = (0..parts.len())
        .map(|i| format!("{base}/files/{release}/openings-{i}.tsv"))
        .collect();
    item(
        "openings",
        "Opening names",
        "ECO codes and names, from Lichess",
        vec![names],
    )
}

/// The scratch card, filled from release 0.1.0; the server, serving release 0.2.0.
#[expect(clippy::too_many_lines, reason = "to be split by #292")]
pub(crate) fn prepare(dir: &Path) -> std::io::Result<Setup> {
    let card = dir.join("card");
    let _ = std::fs::remove_dir_all(&card);
    // The pretend firmware runs 0.1.0, the card's release, whatever the simulator's version.
    crate::update::remember(&dir.join("firmware-version"), "0.1.0")?;
    std::fs::create_dir_all(&card)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let invalid = |e: femtochess_sdpack::Error| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
    };

    // Release 0.1.0, on the card: the opening names, two books.
    let (old_a, old_b) = (
        names_part("0.1.0", 0, 1800),
        names_part("0.1.0", 1800, 1800),
    );
    let book_a = filler(40_000, 3);
    let book_b = filler(30_000, 4);
    let books = |with_b: bool| {
        let mut files = vec![file(
            "books/engine/demo-a.bin",
            format!("{base}/files/demo-a.bin"),
            &book_a,
        )];
        if with_b {
            files.push(file(
                "books/engine/demo-b.bin",
                format!("{base}/files/demo-b.bin"),
                &book_b,
            ));
        }
        item("books", "Opening books", "for the engines", files)
    };
    let first = Manifest {
        schema: 2,
        release: Some(version("0.1.0")),
        comment: None,
        firmware: None,
        items: vec![names(&base, "0.1.0", &[&old_a, &old_b]), books(true)],
    };
    let record = CardRecord::new(first, &["openings", "books"]);
    let write = |path: &str, bytes: &[u8]| -> std::io::Result<()> {
        let full = card.join(path);
        if let Some(folder) = full.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(full, bytes)
    };
    write("books/openings.tsv", &joined(&[&old_a, &old_b]))?;
    write("books/engine/demo-a.bin", &book_a)?;
    write("books/engine/demo-b.bin", &book_b)?;
    write(CARD_RECORD, &record.to_json())?;

    // Release 0.2.0: the firmware, the names changed, a book withdrawn, Gaia's network offered.
    let (new_a, new_b) = (
        names_part("0.2.0", 0, 1900),
        names_part("0.2.0", 1900, 1900),
    );
    let image = filler(IMAGE_SIZE, 1);
    let gaia = filler(GAIA_SIZE, 2);
    let release = Manifest {
        schema: 2,
        release: Some(version("0.2.0")),
        comment: None,
        firmware: Some(Firmware {
            board: femtochess_update::BOARD.into(),
            version: version("0.2.0"),
            url: format!("{base}/files/femtochess-0.2.0.bin"),
            size: image.len() as u64,
            sha256: sha256(&image),
        }),
        items: vec![
            names(&base, "0.2.0", &[&new_a, &new_b]),
            books(false),
            item(
                "gaia",
                "Gaia's network",
                "the strong engine's, n1600",
                vec![file(
                    "engines/gaia/gaianet-p4b-n1600.bin",
                    format!("{base}/files/gaianet-p4b-n1600.bin"),
                    &gaia,
                )],
            ),
        ],
    };
    // Through the JSON, as a release is published.
    let json = release.to_json();
    Manifest::parse(&json).map_err(invalid)?;
    let seed = femtochess_sdpack::parse_key(include_bytes!("../../crates/sdpack/keys/test.key"))
        .ok_or_else(|| std::io::Error::other("the test key"))?;
    let signature = SigningKey::from_bytes(&seed)
        .sign(&json)
        .to_bytes()
        .to_vec();

    let expected = vec![
        (
            "books/openings.tsv".into(),
            Some(sha256(&joined(&[&new_a, &new_b]))),
        ),
        ("books/engine/demo-a.bin".into(), Some(sha256(&book_a))),
        ("books/engine/demo-b.bin".into(), None),
        (
            "engines/gaia/gaianet-p4b-n1600.bin".into(),
            Some(sha256(&gaia)),
        ),
        (femtochess_update::FIRMWARE.into(), Some(sha256(&image))),
        (femtochess_update::MANIFEST.into(), Some(sha256(&json))),
        (
            femtochess_update::SIGNATURE.into(),
            Some(sha256(&signature)),
        ),
    ];
    let mut served: Vec<(String, Vec<u8>)> = vec![
        ("/latest.json".into(), json),
        ("/latest.json.sig".into(), signature),
        ("/files/femtochess-0.2.0.bin".into(), image),
        ("/files/gaianet-p4b-n1600.bin".into(), gaia),
        ("/files/demo-a.bin".into(), book_a),
        ("/files/demo-b.bin".into(), book_b),
    ];
    for (release, parts) in [("0.1.0", [old_a, old_b]), ("0.2.0", [new_a, new_b])] {
        for (i, part) in parts.into_iter().enumerate() {
            served.push((format!("/files/{release}/openings-{i}.tsv"), part));
        }
    }
    let gate = Arc::new(Gate::default());
    let held = gate.clone();
    std::thread::Builder::new()
        .name("releases".into())
        .spawn(move || serve(&listener, &served, &held))?;
    eprintln!(
        "update demo: release 0.2.0 at {base}, the card at {}",
        card.display()
    );
    Ok(Setup {
        card,
        base,
        gate,
        expected,
    })
}

/// Answers each GET with its file, the firmware's held at the gate.
fn serve(listener: &TcpListener, served: &[(String, Vec<u8>)], gate: &Gate) {
    for stream in listener.incoming().flatten() {
        if let Err(e) = answer(stream, served, gate) {
            eprintln!("update demo: the server: {e}");
        }
    }
}

fn answer(stream: TcpStream, served: &[(String, Vec<u8>)], gate: &Gate) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line
        .split_whitespace()
        .nth(1)
        .unwrap_or_default()
        .to_string();
    // The headers, to their end.
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
    }
    let mut stream = stream;
    let Some((_, body)) = served.iter().find(|(p, _)| *p == path) else {
        return stream.write_all(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    };
    if Path::new(&path).extension().is_some_and(|e| e == "bin") && path.contains("femtochess-") {
        gate.hold();
    }
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\n\
         Connection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}

#[derive(Debug)]
pub(crate) struct UpdateDemo {
    dir: PathBuf,
    setup: Setup,
    step: u32,
    since: Duration,
}

impl UpdateDemo {
    pub(crate) fn new(dir: PathBuf, setup: Setup) -> UpdateDemo {
        UpdateDemo {
            dir,
            setup,
            step: 0,
            since: Duration::ZERO,
        }
    }

    /// Where its releases are served.
    pub(crate) fn base(&self) -> &str {
        &self.setup.base
    }

    /// Advances the script; returns `false` once it is over.
    #[expect(clippy::too_many_lines, reason = "to be split by #292")]
    pub(crate) fn advance(&mut self, app: &App, device: &DeviceWindow) -> bool {
        let now = app.now();
        let waited = now.saturating_sub(self.since);
        let screen = device.get_screen();
        if waited > STALL {
            eprintln!(
                "update demo: step {} waited {} s on screen {screen:?}: stopped",
                self.step,
                waited.as_secs()
            );
            return false;
        }
        let settled = waited > Duration::from_millis(400);
        let state = app.ui().update_state();
        let next = match self.step {
            // Home: the settings, to their end.
            0 if screen == HOME && waited > Duration::from_millis(1500) => {
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            1 if screen == SETTINGS && settled => {
                scroll_to_the_end(device);
                true
            }
            2 if settled => {
                self.save(device, "00-settings-not-checked");
                invoke(device, |d| {
                    let last = d.get_settings().rows.row_count().saturating_sub(1);
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(i32::try_from(last).unwrap_or_default());
                });
                true
            }
            3 if screen == UPDATES && settled => {
                self.save(device, "01-page-not-checked");
                invoke(device, |d| {
                    d.global::<SettingsTouches>().invoke_back();
                    d.global::<SettingsTouches>().invoke_back();
                });
                true
            }
            // Home again; Wi-Fi joined (as the installer gives a network): the day's check.
            4 if screen == HOME && settled => {
                if let Some(wifi) = app.wifi() {
                    wifi.send(WifiRequest::Join {
                        ssid: "Home".into(),
                        password: "a long password".into(),
                    });
                }
                true
            }
            5 if matches!(state, UpdateState::Available(_)) && screen == HOME && settled => {
                self.save(device, "02-home-news");
                invoke(device, |d| {
                    d.global::<NewGameTouches>().invoke_open_settings();
                });
                true
            }
            6 if screen == SETTINGS && settled => {
                scroll_to_the_end(device);
                true
            }
            7 if settled => {
                self.save(device, "03-settings-available");
                invoke(device, |d| {
                    let last = d.get_settings().rows.row_count().saturating_sub(1);
                    d.global::<SettingsTouches>()
                        .invoke_pick_row(i32::try_from(last).unwrap_or_default());
                });
                true
            }
            8 if screen == UPDATES && settled => {
                self.save(device, "04-page-available");
                invoke(device, |d| {
                    d.global::<UpdatesTouches>().invoke_pick_row(GAIA_ROW);
                });
                scroll(device, 360.0, -600.0);
                true
            }
            // Gaia's network ticked, at the end of the list.
            9 if settled => {
                self.save(device, "05-page-gaia-ticked");
                invoke(device, |d| {
                    d.global::<UpdatesTouches>().invoke_pick_action(0);
                });
                true
            }
            // Held at the firmware's start: its frame, then the rest.
            10 if self.setup.gate.reached()
                && matches!(state, UpdateState::Downloading { file, .. }
                    if file == femtochess_update::FIRMWARE)
                && settled =>
            {
                self.save(device, "06-downloading");
                self.setup.gate.open();
                true
            }
            11 if *state == (UpdateState::Ready { firmware: true }) && settled => {
                self.save(device, "07-ready");
                invoke(device, |d| {
                    d.global::<UpdatesTouches>().invoke_pick_action(0);
                });
                true
            }
            12 if *state == UpdateState::Installing && settled => {
                self.save(device, "08-installing");
                self.report(app);
                return false;
            }
            _ => false,
        };
        if next {
            self.step += 1;
            self.since = now;
        }
        true
    }

    fn save(&self, device: &DeviceWindow, name: &str) {
        snapshot(device, &self.dir, name);
    }

    /// The card's files as they are now, and what was expected of them, in `card-after.txt`.
    fn report(&self, app: &App) {
        let mut text = String::new();
        let mut files = Vec::new();
        list(&self.setup.card, &self.setup.card, &mut files);
        files.sort();
        for (path, size, sum) in &files {
            let _ = writeln!(text, "{path}\t{size}\t{sum}");
        }
        let mut wrong = Vec::new();
        for (path, sum) in &self.setup.expected {
            let found = files.iter().find(|(p, _, _)| p == path).map(|(_, _, s)| s);
            if found != sum.as_ref() {
                wrong.push(format!("{path}: {found:?}, expected {sum:?}"));
            }
        }
        let record = std::fs::read(self.setup.card.join(CARD_RECORD))
            .ok()
            .and_then(|bytes| CardRecord::parse(&bytes).ok());
        let installed = record.as_ref().map(|r| r.installed.join(", "));
        let release = record.and_then(|r| r.manifest.release.map(|v| v.to_string()));
        if installed.as_deref() != Some("openings, books, gaia")
            || release.as_deref() != Some("0.2.0")
        {
            wrong.push(format!("the record: {release:?}, {installed:?}"));
        }
        let parts: Vec<&str> = files
            .iter()
            .map(|(p, _, _)| p.as_str())
            .filter(|p| p.ends_with(femtochess_update::PART))
            .collect();
        if !parts.is_empty() {
            wrong.push(format!("files left being downloaded: {parts:?}"));
        }
        let remembered =
            std::fs::read_to_string(self.dir.join("firmware-version")).unwrap_or_default();
        let _ = write!(
            text,
            "\nthe record: release {release:?}, installed {installed:?}\nthe firmware \
             remembered: {}\nthe running firmware: {}\n",
            remembered.trim(),
            app.version()
        );
        if wrong.is_empty() {
            text.push_str("as expected\n");
            eprintln!("update demo: the card is as expected");
        } else {
            for problem in &wrong {
                let _ = writeln!(text, "WRONG {problem}");
                eprintln!("update demo: WRONG {problem}");
            }
        }
        if let Err(e) = std::fs::write(self.dir.join("card-after.txt"), text) {
            eprintln!("update demo: card-after.txt: {e}");
        }
    }
}

/// Every file under `folder`: its path from `root`, its size, its SHA-256.
fn list(root: &Path, folder: &Path, out: &mut Vec<(String, u64, String)>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            list(root, &path, out);
        } else if let (Ok(bytes), Ok(relative)) = (std::fs::read(&path), path.strip_prefix(root)) {
            out.push((
                relative.to_string_lossy().replace('\\', "/"),
                bytes.len() as u64,
                sha256(&bytes),
            ));
        }
    }
}

/// The settings list scrolled to its end, where the updates' row is.
fn scroll_to_the_end(device: &DeviceWindow) {
    scroll(device, 280.0, -1600.0);
}

/// A finger's scroll of `delta` at the screen's height `y`.
fn scroll(device: &DeviceWindow, y: f32, delta: f32) {
    invoke(device, move |d| {
        d.window().dispatch_event(WindowEvent::PointerScrolled {
            position: LogicalPosition::new(240.0, y),
            delta_x: 0.0,
            delta_y: delta,
        });
    });
}

/// Callbacks run after this tick, once the app is no longer borrowed.
fn invoke(device: &DeviceWindow, f: impl FnOnce(DeviceWindow) + Send + 'static) {
    let _ = device.as_weak().upgrade_in_event_loop(f);
}
