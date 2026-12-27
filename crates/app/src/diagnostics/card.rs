//! Keep a short warning history across restarts without making a move or a voice wait on FAT.
use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use femtochess_platform::{Files, ThreadClass};
use femtochess_storage::{FolderFiles, Storage};
use log::warn;

use super::{LogEntry, Recorder, TRACE, WARNINGS, warning};
use crate::{App, activity::Activity};

const FILE: &str = "logs/diagnostics.json";
const MAX_BYTES: usize = 32 * 1024;
const INTERVAL: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(crate) struct Archive {
    state: State,
    next: Duration,
}

#[derive(Default)]
enum State {
    #[default]
    Start,
    Saved(u32),
    Working(Receiver<io::Result<u32>>),
    Failed,
}

fn read(files: &mut FolderFiles) -> io::Result<Vec<LogEntry>> {
    if !files.settle(FILE)? {
        return Ok(Vec::new());
    }
    let bytes = femtochess_bounded::read_whole(files.open(FILE)?, FILE, MAX_BYTES)
        .map_err(io::Error::other)?;
    let entries: Vec<LogEntry> = serde_json::from_slice(&bytes)?;
    if entries.len() > WARNINGS || !entries.iter().all(warning) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(entries)
}

impl Recorder {
    fn restore(&self, files: &mut FolderFiles) -> io::Result<()> {
        let saved = read(files)?;
        let mut h = self.history.lock().map_err(|_| io::ErrorKind::Other)?;
        let space = WARNINGS.saturating_sub(h.warnings.len());
        for entry in saved.into_iter().rev().take(space) {
            h.warnings.push_front(entry);
        }
        Ok(())
    }

    fn save(&self, files: &mut FolderFiles) -> io::Result<u32> {
        let mut entries = Vec::with_capacity(WARNINGS);
        let generation = {
            let history = self.history.lock().map_err(|_| io::ErrorKind::Other)?;
            entries.extend(history.warnings.iter().copied());
            history.generation
        };
        let bytes = serde_json::to_vec(&entries)?;
        if bytes.len() > MAX_BYTES {
            return Err(io::ErrorKind::InvalidData.into());
        }
        files.write_atomic(FILE, &bytes)?;
        Ok(generation)
    }
}

impl Archive {
    fn poll(&mut self, now: Duration) {
        let State::Working(pending) = &self.state else {
            return;
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(io::ErrorKind::BrokenPipe.into()),
        };
        self.next = now.saturating_add(INTERVAL);
        self.state = match result {
            Ok(generation) => State::Saved(generation),
            Err(error) => {
                // A failed SD write must not trigger another warning write at every idle tick.
                warn!("diagnostics stay in memory: {error}");
                State::Failed
            }
        };
    }
}

impl App {
    pub(crate) fn archive_diagnostics(&mut self) {
        let Some(trace) = TRACE.get() else {
            return;
        };
        let now = self.now();
        self.archive.poll(now);
        if now < self.archive.next || !self.records.writes() {
            return;
        }
        let load = match &self.archive.state {
            State::Working(_) | State::Failed => return,
            State::Start => true,
            State::Saved(generation) => {
                let Ok(history) = trace.history.try_lock() else {
                    return;
                };
                if history.generation == *generation {
                    return;
                }
                false
            }
        };
        if !matches!(Activity::of(&self.session, &self.ui), Activity::Idle)
            || !self.tutor_idle()
            || self.sound.busy()
            || self.player_change.is_some()
        {
            return;
        }
        let mut files = self.records.files().clone();
        let (send, receive) = mpsc::sync_channel(1);
        let task = move || {
            let result = if load {
                trace.restore(&mut files).map(|()| 0)
            } else {
                trace.save(&mut files)
            };
            if send.send(result).is_err() {
                warn!("application closed during diagnostic archival");
            }
        };
        match self.threads.spawn(ThreadClass::Load, Box::new(task)) {
            Ok(_) => self.archive.state = State::Working(receive),
            Err(error) => {
                warn!("diagnostic worker unavailable: {error}");
                self.archive.next = now.saturating_add(INTERVAL);
            }
        }
    }
}
