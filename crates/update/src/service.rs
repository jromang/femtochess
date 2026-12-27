//! The updates' thread: the screen sends [`Request`]s and polls [`State`]s, and never waits on
//! the network or the card.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Instant;

mod inventory;
pub use inventory::{Installed, Verification};
use inventory::{Inventory, Repairs};

use femtochess_platform::{Files, Http, ThreadClass, Threads};
use femtochess_sdpack::{CARD_RECORD, CardRecord, Changes, File, Manifest, Running, changes};
use log::{info, warn};

use crate::fetch::{Progress, Stop};
use crate::{FIRMWARE, MANIFEST, PART, SIGNATURE, Source, Version, seed};

/// The room kept free on the card beyond the downloads: the record, the manifest, FAT's own.
pub(crate) const MARGIN: u64 = 1 << 20;

/// What the screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Look for a release: its manifest, checked against the card's record.
    Check,
    /// Check only a signed release's files belonging to this installed item.
    Verify { id: String },
    /// Download what the last check found, with these items it offered (their ids).
    Download { accepted: Vec<String> },
    /// Stop the download: the card stays as it was.
    Cancel,
}

/// Where the updates stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not checked since the start.
    #[default]
    Idle,
    Checking,
    /// The card and the firmware are the release's.
    UpToDate {
        version: Version,
    },
    /// A release with something new: what it changes, and what it offers.
    Available(Box<Available>),
    /// Downloading: the bytes done of all of them, and the file under way (its path on the card).
    Downloading {
        done: u64,
        total: u64,
        file: String,
    },
    /// Downloaded and in place on the card: the firmware too, to install as the board restarts;
    /// else the card's files, used from the next start.
    Ready {
        firmware: bool,
    },
    /// The player said yes: the board restarts to install the firmware (the application's, which
    /// asks the board's `platform::Update`).
    Installing,
    Failed(Failure),
}

/// What a release changes, and what it offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Available {
    /// The release's version.
    pub release: Version,
    /// Its firmware, when it is newer than the one that runs and for this board.
    pub firmware: Option<NewFirmware>,
    /// The card's files to download: new or changed, of the items the card holds.
    pub files: Vec<NewFile>,
    /// The bytes of the files and of the firmware (the offered items' apart).
    pub bytes: u64,
    /// How many of the card's files go, the release no longer having them.
    pub removed: usize,
    /// The items new in the release: never downloaded unless the player takes them.
    pub offered: Vec<Offer>,
}

impl Available {
    /// Whether the release changes anything (else it only offers items).
    pub fn changes(&self) -> bool {
        self.firmware.is_some() || !self.files.is_empty() || self.removed > 0
    }

    /// The bytes to download with the offered items `accepted` (their ids).
    pub fn bytes_with<S: AsRef<str>>(&self, accepted: &[S]) -> u64 {
        self.offered
            .iter()
            .filter(|o| accepted.iter().any(|id| id.as_ref() == o.id))
            .map(|o| o.size)
            .fold(self.bytes, u64::saturating_add)
    }
}

/// A newer firmware.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFirmware {
    /// Its image's, in lowercase hexadecimal.
    pub sha256: String,
    pub version: Version,
    pub size: u64,
}

/// A file of the card to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFile {
    /// Its item's title ("Opening names"), as the release names it.
    pub item: String,
    /// Its path on the card.
    pub path: String,
    pub size: u64,
}

/// An item new in a release.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub detail: String,
    /// Its files' bytes.
    pub size: u64,
}

/// Why a check or a download failed. Each says it in the player's language: [`Failure::id`] is
/// its message's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The releases' server could not be reached (no network, its name not found, no answer).
    Offline,
    /// The server answered with this status.
    Server(u16),
    /// The release is not signed by a key this firmware trusts: refused.
    Signature,
    /// The release's manifest could not be read.
    Manifest,
    /// The release is for a later FemtoChess (its manifest's schema): the web installer installs
    /// it.
    Later,
    /// The card has too little room: the bytes needed, the bytes free.
    Space { needed: u64, free: u64 },
    /// A file was not the one the release names (its size or its SHA-256): its path on the card.
    File(String),
    /// The connection was cut during a download.
    Cut,
    /// The card could not be written.
    Card,
    /// The firmware's install could not be made ready.
    Install,
}

impl Failure {
    /// Its message's id, in the languages' files.
    pub fn id(&self) -> &'static str {
        match self {
            Failure::Offline => "update-failed-offline",
            Failure::Server(_) => "update-failed-server",
            Failure::Signature => "update-failed-signature",
            Failure::Manifest => "update-failed-manifest",
            Failure::Later => "update-failed-later",
            Failure::Space { .. } => "update-failed-space",
            Failure::File(_) => "update-failed-file",
            Failure::Cut => "update-failed-cut",
            Failure::Card => "update-failed-card",
            Failure::Install => "update-failed-install",
        }
    }
}

/// The screen's side.
#[derive(Debug)]
pub struct Service {
    inventory: Inventory,
    inbox: Sender<Request>,
    states: Receiver<State>,
}

impl Service {
    /// Starts the thread ([`ThreadClass::Update`], from `threads`: a board gives it its stack): `http`
    /// reaches the releases of `source`, `files` is the card, and `running` the firmware's
    /// version.
    pub fn start(
        threads: &dyn Threads,
        http: Arc<dyn Http>,
        files: Box<dyn Files>,
        source: Source,
        running: Version,
    ) -> Service {
        let (inbox, input) = mpsc::channel();
        let (out, states) = mpsc::channel();
        let inventory = Inventory::default();
        let worker = Worker {
            inventory: inventory.clone(),
            http,
            files,
            source,
            running,
            input,
            out,
            found: None,
            seeded: None,
        };
        if let Err(e) = threads.spawn(ThreadClass::Update, Box::new(move || worker.run())) {
            warn!("updates: no thread: {e}");
        }
        Service {
            inventory,
            inbox,
            states,
        }
    }

    /// False if the worker could not start or has stopped.
    pub fn send(&self, request: Request) -> bool {
        self.inbox.send(request).is_ok()
    }

    /// The latest news, if any; never blocks.
    pub fn poll(&self) -> Option<State> {
        self.states.try_recv().ok()
    }

    /// The next news, waiting for it at most `timeout` (for the tests and the scripted runs).
    pub fn wait(&self, timeout: std::time::Duration) -> Option<State> {
        self.states.recv_timeout(timeout).ok()
    }
}

/// A release found: its manifest's exact bytes, its signature, and the card's record to compare
/// it with.
struct Found {
    repairs: Repairs,
    release: Version,
    json: Vec<u8>,
    signature: Vec<u8>,
    manifest: Manifest,
    /// The card's record; for a card without one, what its files say ([`seed::record`]).
    card: Option<CardRecord>,
}

/// What a download does: the release's changes, and the files to download (those of the changes,
/// and the files of the card's items that are not on it).
struct Plan<'m> {
    changes: Changes<'m>,
    download: Vec<&'m File>,
    /// The files' bytes and the firmware's.
    bytes: u64,
}

pub(crate) struct Worker {
    inventory: Inventory,
    http: Arc<dyn Http>,
    pub(crate) files: Box<dyn Files>,
    source: Source,
    running: Version,
    pub(crate) input: Receiver<Request>,
    pub(crate) out: Sender<State>,
    found: Option<Found>,
    /// The record made from the files of a card without one, for the manifest of these bytes.
    seeded: Option<(Vec<u8>, Option<CardRecord>)>,
}

impl Worker {
    fn run(mut self) {
        while let Ok(request) = self.input.recv() {
            match request {
                Request::Check => self.check(),
                Request::Verify { id } => self.verify(&id),
                Request::Download { accepted } => self.download(&accepted),
                Request::Cancel => {}
            }
        }
    }

    pub(crate) fn send(&self, state: State) {
        // The application closes: nobody reads it.
        let _ = self.out.send(state);
    }

    pub(crate) fn http(&self) -> &dyn Http {
        self.http.as_ref()
    }

    fn running(&self) -> Running<'_> {
        Running {
            board: &self.source.board,
            version: &self.running,
        }
    }

    fn check(&mut self) {
        self.inventory.clear();
        self.found = None;
        self.send(State::Checking);
        let state = match self.release() {
            Ok(found) => {
                self.inventory.publish(&found);
                let state = match self.plan(&found, &[]) {
                    Ok(plan) => available(&found, &plan),
                    Err(failure) => State::Failed(failure),
                };
                self.found = Some(found);
                state
            }
            Err(failure) => State::Failed(failure),
        };
        match &state {
            State::UpToDate { version } => info!("updates: up to date with {version}"),
            State::Available(available) => info!(
                "updates: {} available: firmware {:?}, {} files, {} bytes, {} offered",
                available.release,
                available.firmware.as_ref().map(|f| f.version.to_string()),
                available.files.len(),
                available.bytes,
                available.offered.len()
            ),
            other => info!("updates: {other:?}"),
        }
        self.send(state);
    }

    /// The release's manifest and signature, checked, and the card's record.
    fn release(&mut self) -> Result<Found, Failure> {
        let json = self.small(
            &self.source.url("latest.json"),
            femtochess_sdpack::LONGEST as u64,
        )?;
        let signature = self.small(&self.source.url("latest.json.sig"), 1024)?;
        let checked = Instant::now();
        let (manifest, signer) = Manifest::verified(&json, &signature, self.source.trusted)
            .map_err(|e| {
                warn!("updates: the release refused: {e}");
                match e {
                    femtochess_sdpack::Error::Signature => Failure::Signature,
                    femtochess_sdpack::Error::Schema(_) | femtochess_sdpack::Error::Keys(_) => {
                        Failure::Later
                    }
                    _ => Failure::Manifest,
                }
            })?;
        let Some(release) = manifest.release.clone() else {
            warn!("updates: a manifest without a release");
            return Err(Failure::Manifest);
        };
        info!(
            "updates: a release signed by the {signer:?} key (checked in {:?})",
            checked.elapsed()
        );
        let card = match self.files.read(CARD_RECORD) {
            Ok(bytes) => match CardRecord::parse(&bytes) {
                Ok(record) => Some(record),
                Err(e) => {
                    warn!("updates: the card's record unread ({e}): its files looked at");
                    self.seed(&json, &manifest)
                }
            },
            Err(_) => self.seed(&json, &manifest),
        };
        Ok(Found {
            repairs: Repairs::default(),
            release,
            json,
            signature,
            manifest,
            card,
        })
    }

    /// The record of a card without one, made once for a manifest.
    fn seed(&mut self, json: &[u8], manifest: &Manifest) -> Option<CardRecord> {
        if let Some((seen, record)) = &self.seeded
            && seen == json
        {
            return record.clone();
        }
        let started = Instant::now();
        let record = seed::record(manifest, self.files.as_ref());
        info!(
            "updates: no record on the card; its files hold {:?} (read and hashed in {:?})",
            record.as_ref().map(|r| &r.installed),
            started.elapsed()
        );
        self.seeded = Some((json.to_vec(), record.clone()));
        record
    }

    /// A small file of the releases' folder, whole.
    fn small(&self, url: &str, limit: u64) -> Result<Vec<u8>, Failure> {
        let response = crate::fetch::get(self.http(), url)?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(response.body, limit + 1),
            &mut bytes,
        )
        .map_err(|e| {
            warn!("updates: {url}: {e}");
            Failure::Offline
        })?;
        if bytes.len() as u64 > limit {
            warn!("updates: {url} is too long");
            return Err(Failure::Manifest);
        }
        Ok(bytes)
    }

    /// What downloading `found` with the offered items `accepted` does.
    fn plan<'m>(&self, found: &'m Found, accepted: &[&str]) -> Result<Plan<'m>, Failure> {
        let accepted: Vec<&str> = accepted
            .iter()
            .copied()
            .filter(|id| found.manifest.item(id).is_some())
            .collect();
        let changes = changes(
            found.card.as_ref(),
            &found.manifest,
            &accepted,
            self.running(),
        )
        .map_err(|e| {
            warn!("updates: {e}");
            Failure::Manifest
        })?;
        // The changes' files, and those of the card's items that are not on it (gone since).
        let download: Vec<&File> = found
            .manifest
            .items
            .iter()
            .filter(|item| changes.installed.contains(&item.id))
            .flat_map(|item| &item.files)
            .filter(|file| {
                changes.download.iter().any(|d| std::ptr::eq(*d, *file))
                    || found.repairs.needs(&file.path)
                    || !self.files.exists(&file.path)
            })
            .collect();
        let bytes = download
            .iter()
            .map(|file| file.size)
            .chain(changes.firmware.map(|firmware| firmware.size))
            .fold(0u64, u64::saturating_add);
        Ok(Plan {
            changes,
            download,
            bytes,
        })
    }

    fn download(&mut self, accepted: &[String]) {
        let Some(found) = self.found.take() else {
            warn!("updates: a download asked before a check");
            self.send(State::Idle);
            return;
        };
        let accepted: Vec<&str> = accepted.iter().map(String::as_str).collect();
        let outcome = self
            .plan(&found, &accepted)
            .map_err(Stop::Failed)
            .and_then(|plan| {
                let mut written = Vec::new();
                let outcome = self.fetch_all(&found, &plan, &mut written);
                match outcome {
                    Ok(()) => self.put_in_place(&plan, &written),
                    Err(stop) => {
                        self.clean(&written);
                        Err(stop)
                    }
                }
            });
        match outcome {
            Ok(firmware) => {
                info!("updates: downloaded and in place (firmware: {firmware})");
                // The card changed: it is checked again from its new record.
                self.seeded = None;
                self.inventory.clear();
                self.send(State::Ready { firmware });
            }
            Err(Stop::Cancelled) => {
                info!("updates: the download cancelled");
                let state = match self.plan(&found, &[]) {
                    Ok(plan) => available(&found, &plan),
                    Err(failure) => State::Failed(failure),
                };
                self.found = Some(found);
                self.send(state);
            }
            Err(Stop::Failed(failure)) => {
                warn!("updates: the download failed: {failure:?}");
                self.found = Some(found);
                self.send(State::Failed(failure));
            }
        }
    }

    /// Downloads every file of `plan` and the firmware into their `.part` files, each checked;
    /// `written` gets each `.part` file's path as it is created.
    fn fetch_all(
        &mut self,
        found: &Found,
        plan: &Plan<'_>,
        written: &mut Vec<String>,
    ) -> Result<(), Stop> {
        let firmware = plan.changes.firmware;
        // Room for everything: a changed file goes only once the new one is there.
        let needed = plan.bytes.saturating_add(MARGIN);
        match self.files.free_space() {
            Ok(free) if free < needed => {
                return Err(Stop::Failed(Failure::Space { needed, free }));
            }
            Ok(_) => {}
            Err(e) => warn!("updates: the card's free space unknown ({e}): downloading"),
        }
        let first = plan
            .download
            .first()
            .map(|file| file.path.clone())
            .or_else(|| firmware.map(|_| FIRMWARE.to_string()))
            .unwrap_or_default();
        let mut progress = Progress::new(plan.bytes, first);
        for file in &plan.download {
            let part = format!("{}{PART}", file.path);
            written.push(part.clone());
            self.fetch(file, &part, &mut progress)?;
        }
        if let Some(firmware) = firmware {
            let part = format!("{FIRMWARE}{PART}");
            written.push(part.clone());
            let image = File {
                path: FIRMWARE.to_string(),
                url: Some(firmware.url.clone()),
                join: None,
                parts: Vec::new(),
                size: firmware.size,
                sha256: firmware.sha256.clone(),
            };
            self.fetch(&image, &part, &mut progress)?;
            for (path, bytes) in [(MANIFEST, &found.json), (SIGNATURE, &found.signature)] {
                let part = format!("{path}{PART}");
                written.push(part.clone());
                self.files.write(&part, bytes).map_err(|e| {
                    warn!("updates: {part}: {e}");
                    Stop::Failed(Failure::Card)
                })?;
            }
        }
        Ok(())
    }

    /// Every file downloaded renamed over the old one, the files gone removed, the record
    /// written last: whether the firmware is there to install.
    fn put_in_place(&mut self, plan: &Plan<'_>, written: &[String]) -> Result<bool, Stop> {
        for (at, part) in written.iter().enumerate() {
            let path = part.strip_suffix(PART).unwrap_or(part);
            if let Err(e) = self.files.rename(part, path) {
                warn!("updates: {part} not renamed: {e}");
                self.clean(&written[at..]);
                return Err(Stop::Failed(Failure::Card));
            }
        }
        for path in &plan.changes.remove {
            match self.files.remove(path) {
                Ok(()) => info!("updates: {path} removed"),
                Err(e) => warn!("updates: {path} not removed: {e}"),
            }
        }
        // The record last: the card says what it holds once it holds it.
        let record = plan.changes.record().to_json();
        let part = format!("{CARD_RECORD}{PART}");
        let written = self
            .files
            .write(&part, &record)
            .and_then(|()| self.files.rename(&part, CARD_RECORD));
        if let Err(e) = written {
            // Its files are there all the same: the next check finds them changed again.
            warn!("updates: the card's record not written: {e}");
            self.clean(&[part]);
        }
        Ok(plan.changes.firmware.is_some())
    }

    /// Removes the `.part` files of a download that stopped.
    fn clean(&mut self, written: &[String]) {
        for part in written {
            if let Err(e) = self.files.remove(part) {
                warn!("updates: {part} not removed: {e}");
            }
        }
    }
}

/// What a check found: what the release changes and offers, or that the card and the firmware
/// are the release's.
fn available(found: &Found, plan: &Plan<'_>) -> State {
    let manifest = &found.manifest;
    let release = found.release.clone();
    let title = |path: &str| {
        manifest
            .items
            .iter()
            .find(|item| item.files.iter().any(|f| f.path == path))
            .map(|item| item.title.clone())
            .unwrap_or_default()
    };
    let offered: Vec<Offer> = plan
        .changes
        .offered
        .iter()
        .map(|item| Offer {
            id: item.id.clone(),
            title: item.title.clone(),
            detail: item.detail.clone(),
            size: item
                .files
                .iter()
                .map(|f| f.size)
                .fold(0, u64::saturating_add),
        })
        .collect();
    let nothing = plan.download.is_empty()
        && plan.changes.remove.is_empty()
        && plan.changes.firmware.is_none();
    if nothing && offered.is_empty() {
        return State::UpToDate { version: release };
    }
    State::Available(Box::new(Available {
        release,
        firmware: plan.changes.firmware.map(|f| NewFirmware {
            sha256: f.sha256.clone(),
            version: f.version.clone(),
            size: f.size,
        }),
        files: plan
            .download
            .iter()
            .map(|file| NewFile {
                item: title(&file.path),
                path: file.path.clone(),
                size: file.size,
            })
            .collect(),
        bytes: plan.bytes,
        removed: plan.changes.remove.len(),
        offered,
    }))
}
