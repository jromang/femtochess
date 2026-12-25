//! A file downloaded into its `.part` file as it comes: from one URL, or joined from parts; its
//! size and SHA-256 checked (the board's SHA-256 when it installed one: `femtochess_sdpack::hash`);
//! the progress told, a cancel heard between two reads.

use std::io::{Read, Write};
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use femtochess_platform::{Http, HttpRequest, HttpResponse, Method};
use femtochess_sdpack::hash::Sha256;
use femtochess_sdpack::{File, Join, Source as From, hex};
use log::{info, warn};

use crate::service::{Failure, Request, State, Worker};

/// What is read from the network at once.
const CHUNK: usize = 16 * 1024;
/// The longest header line of a part: more is not a list, and may never end.
const LONGEST_HEADER: usize = 64 * 1024;
/// The progress is told at most this often (and at each whole percent).
const TELL_EVERY: Duration = Duration::from_millis(250);

/// Why a download stopped.
#[derive(Debug)]
pub(crate) enum Stop {
    Cancelled,
    Failed(Failure),
}

/// A download's progress, as the screen is told it.
#[derive(Debug)]
pub(crate) struct Progress {
    done: u64,
    total: u64,
    file: String,
    percent: u64,
    told: Option<Instant>,
}

impl Progress {
    pub(crate) fn new(total: u64, file: String) -> Progress {
        Progress {
            done: 0,
            total,
            file,
            percent: 0,
            told: None,
        }
    }

    fn state(&self) -> State {
        State::Downloading {
            done: self.done,
            total: self.total,
            file: self.file.clone(),
        }
    }
}

/// A GET whose answer is the file: an error status is the server's failure.
pub(crate) fn get(http: &dyn Http, url: &str) -> Result<HttpResponse, Failure> {
    let request = HttpRequest {
        method: Method::Get,
        url,
        headers: &[],
        body: &[],
        silence: None,
    };
    let response = http.send(&request).map_err(|e| {
        warn!("updates: {url}: {e}");
        Failure::Offline
    })?;
    if response.status != 200 {
        warn!("updates: {url}: status {}", response.status);
        return Err(Failure::Server(response.status));
    }
    Ok(response)
}

/// Where the bytes of a file go: its `.part` file, its hash, its count.
struct Sink {
    out: Box<dyn Write + Send>,
    hash: Sha256,
    /// The time spent hashing.
    hashing: Duration,
    written: u64,
    /// The file's size: more is refused.
    size: u64,
}

impl Worker {
    /// Downloads `file` into `part`, checking its size and its SHA-256.
    pub(crate) fn fetch(
        &mut self,
        file: &File,
        part: &str,
        progress: &mut Progress,
    ) -> Result<(), Stop> {
        progress.file.clone_from(&file.path);
        self.tell(progress, true);
        let out = self.files.create(part).map_err(|e| {
            warn!("updates: {part}: {e}");
            Stop::Failed(Failure::Card)
        })?;
        let mut sink = Sink {
            out,
            hash: Sha256::new(),
            hashing: Duration::ZERO,
            written: 0,
            size: file.size,
        };
        let wrong = || Stop::Failed(Failure::File(file.path.clone()));
        match file.source() {
            From::Url(url) => self.stream(url, false, &mut sink, progress)?,
            From::Parts {
                join: Join::Tsv,
                parts,
            } => {
                // The first part's header line once, then each part without its own (the
                // installer's `joinTsv`).
                for (at, url) in parts.iter().enumerate() {
                    self.stream(url, at > 0, &mut sink, progress)?;
                }
            }
        }
        sink.out.flush().map_err(|e| {
            warn!("updates: {part}: {e}");
            Stop::Failed(Failure::Card)
        })?;
        drop(sink.out);
        // Its end told, whatever the time.
        self.tell(progress, true);
        if sink.written < file.size {
            warn!("updates: {}: cut after {} bytes", file.path, sink.written);
            return Err(Stop::Failed(Failure::Cut));
        }
        let hashed = Instant::now();
        let Some(sum) = sink.hash.finalize().map(|sum| hex(&sum)) else {
            warn!("updates: {}: its SHA-256 failed", file.path);
            return Err(wrong());
        };
        let hashing = sink.hashing + hashed.elapsed();
        if sum != file.sha256 {
            warn!("updates: {}: SHA-256 {sum}, not the release's", file.path);
            return Err(wrong());
        }
        info!(
            "updates: {}: {} bytes, their SHA-256 the release's (hashed in {hashing:?})",
            file.path, sink.written
        );
        Ok(())
    }

    /// Streams `url`'s body into `sink`, without its first line when `skip_header`.
    fn stream(
        &mut self,
        url: &str,
        skip_header: bool,
        sink: &mut Sink,
        progress: &mut Progress,
    ) -> Result<(), Stop> {
        let mut body = get(self.http(), url).map_err(Stop::Failed)?.body;
        let mut skipping = skip_header;
        let mut skipped = 0;
        let mut buffer = vec![0u8; CHUNK];
        loop {
            self.heard()?;
            let read = match body.read(&mut buffer) {
                Ok(0) => return Ok(()),
                Ok(read) => read,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    warn!("updates: {url}: {e}");
                    return Err(Stop::Failed(Failure::Cut));
                }
            };
            let mut bytes = &buffer[..read];
            if skipping {
                match bytes.iter().position(|&b| b == b'\n') {
                    Some(end) => {
                        bytes = &bytes[end + 1..];
                        skipping = false;
                    }
                    None if skipped > LONGEST_HEADER => {
                        warn!("updates: {url}: no line in its first {skipped} bytes");
                        return Err(Stop::Failed(Failure::File(progress.file.clone())));
                    }
                    None => {
                        skipped += read;
                        continue;
                    }
                }
            }
            if sink.written + bytes.len() as u64 > sink.size {
                warn!("updates: {url}: longer than {} bytes", sink.size);
                return Err(Stop::Failed(Failure::File(progress.file.clone())));
            }
            sink.out.write_all(bytes).map_err(|e| {
                warn!("updates: {}: {e}", progress.file);
                Stop::Failed(Failure::Card)
            })?;
            let hashed = Instant::now();
            sink.hash.update(bytes);
            sink.hashing += hashed.elapsed();
            sink.written += bytes.len() as u64;
            progress.done += bytes.len() as u64;
            self.tell(progress, false);
        }
    }

    /// A cancel asked for, between two reads; any other request waits for the end (none is
    /// asked during a download).
    fn heard(&self) -> Result<(), Stop> {
        loop {
            match self.input.try_recv() {
                Ok(Request::Cancel) | Err(TryRecvError::Disconnected) => {
                    return Err(Stop::Cancelled);
                }
                Ok(other) => warn!("updates: {other:?} during a download: not done"),
                Err(TryRecvError::Empty) => return Ok(()),
            }
        }
    }

    /// Tells the progress: at a file's start and end, else at each whole percent, at most every
    /// [`TELL_EVERY`].
    fn tell(&self, progress: &mut Progress, now: bool) {
        let percent = progress.done.saturating_mul(100) / progress.total.max(1);
        let due = progress.told.is_none_or(|at| at.elapsed() >= TELL_EVERY);
        if now || (percent != progress.percent && due) {
            progress.percent = percent;
            progress.told = Some(Instant::now());
            self.send(progress.state());
        }
    }
}
