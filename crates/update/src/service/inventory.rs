//! Only the signed manifest supplies paths to read. A card's unsigned record supplies item IDs.
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::sync::{Arc, Mutex};

use femtochess_platform::Files;
use femtochess_sdpack::Item;
use log::warn;

use super::{Found, Service, State, Worker, available, seed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Verification {
    #[default]
    Unchecked,
    Matches,
    Repair,
    Unreadable,
}

#[derive(Clone, Debug)]
pub struct Installed {
    pub id: String,
    pub title: String,
    pub size: u64,
    pub status: Verification,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Inventory(Arc<Mutex<Arc<[Installed]>>>);

impl Service {
    /// A snapshot for the browser. The worker does not hold this lock while reading the card.
    pub fn installed(&self) -> std::io::Result<Arc<[Installed]>> {
        match self.inventory.0.try_lock() {
            Ok(items) => Ok(Arc::clone(&items)),
            Err(std::sync::TryLockError::WouldBlock) => Err(ErrorKind::WouldBlock.into()),
            Err(std::sync::TryLockError::Poisoned(error)) => {
                Err(std::io::Error::other(error.to_string()))
            }
        }
    }
}

impl Inventory {
    fn replace(&self, entries: Arc<[Installed]>) {
        match self.0.lock() {
            Ok(mut items) => *items = entries,
            Err(error) => warn!("updates inventory unavailable: {error}"),
        }
    }

    pub(super) fn clear(&self) {
        self.replace(Arc::default());
    }

    pub(super) fn publish(&self, found: &Found) {
        let installed = found
            .manifest
            .items
            .iter()
            .filter(|item| found.installed(&item.id))
            .map(|item| Installed {
                id: item.id.clone(),
                title: item.title.clone(),
                size: item
                    .files
                    .iter()
                    .fold(0u64, |sum, file| sum.saturating_add(file.size)),
                status: found
                    .repairs
                    .status
                    .get(&item.id)
                    .copied()
                    .unwrap_or_default(),
            })
            .collect::<Vec<_>>();
        self.replace(installed.into());
    }
}

impl Found {
    fn installed(&self, id: &str) -> bool {
        self.card.as_ref().is_some_and(|card| card.is_installed(id))
    }
}

#[derive(Default)]
pub(super) struct Repairs {
    paths: BTreeSet<String>,
    status: BTreeMap<String, Verification>,
}

impl Repairs {
    pub(super) fn needs(&self, path: &str) -> bool {
        self.paths.contains(path)
    }

    fn verify(&mut self, files: &dyn Files, item: &Item) {
        let mut status = Verification::Matches;
        for file in &item.files {
            let hash = match seed::read_sha256(files, &file.path, file.size) {
                Ok(hash) => hash,
                Err(error) if error.kind() == ErrorKind::NotFound => None,
                Err(error) => {
                    warn!("updates: cannot read {}: {error}", file.path);
                    status = Verification::Unreadable;
                    continue;
                }
            };
            if hash.as_ref() == Some(&file.sha256) {
                self.paths.remove(&file.path);
            } else {
                self.paths.insert(file.path.clone());
                if status != Verification::Unreadable {
                    status = Verification::Repair;
                }
            }
        }
        self.status.insert(item.id.clone(), status);
    }
}

impl Worker {
    pub(super) fn verify(&mut self, id: &str) {
        self.send(State::Checking);
        let Some(mut found) = self.found.take() else {
            self.send(State::Idle);
            return;
        };
        if found.installed(id)
            && let Some(item) = found.manifest.item(id)
        {
            found.repairs.verify(self.files.as_ref(), item);
            self.inventory.publish(&found);
        }
        // A mismatch only changes the proposal. Download and installation keep the normal consent.
        let state = match self.plan(&found, &[]) {
            Ok(plan) => available(&found, &plan),
            Err(error) => State::Failed(error),
        };
        self.found = Some(found);
        self.send(state);
    }
}
