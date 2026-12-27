//! The NVS (the flash's key-value store, partition `nvs`): the game in progress
//! ([`platform::Store`]) and the secrets ([`platform::Secrets`]), each in a namespace of its own.
//!
//! **The secrets are not encrypted** (decided on 2026-12-15): NVS encryption needs flash encryption
//! or an HMAC key in eFuses, which this firmware never turns on. They never go to the SD card or
//! to the logs.

use std::ffi::CString;
use std::io;

use esp_idf_svc::nvs::EspDefaultNvsPartition;
use femtochess_board_logic::nvs::nvs_key;
use femtochess_board_logic::secrets::{self, Kept};
use femtochess_board_logic::threads::Driver;
use femtochess_platform as platform;

use crate::ffi::flash::{self, Access};
use crate::tasks;

/// The game store's namespace.
const STORE: &str = "femtochess";
/// The secrets' namespace.
const SECRETS: &str = "secrets";

/// A namespace of the NVS, for a thread that may use the flash.
struct Namespace(flash::Namespace);

impl Namespace {
    fn open(partition: EspDefaultNvsPartition, name: &str) -> io::Result<Namespace> {
        flash::Namespace::open(&access()?, partition, name)
            .map(Namespace)
            .map_err(io::Error::other)
    }

    /// The value of `key`; what cannot be read is said, and is as none.
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let read = access()
            .and_then(|access| self.0.get(&access, &nvs_key(key)).map_err(io::Error::other));
        read.unwrap_or_else(|e| {
            log::error!("the NVS's {key} not read: {e}");
            None
        })
    }

    fn set(&mut self, key: &str, value: &[u8]) -> io::Result<()> {
        let key = CString::new(nvs_key(key)).map_err(io::Error::other)?;
        self.0
            .set(&access()?, &key, value)
            .map_err(io::Error::other)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.0
            .remove(&access()?, &nvs_key(key))
            .map_err(io::Error::other)
    }
}

fn access() -> io::Result<Access> {
    Access::here().map_err(io::Error::other)
}

/// The game in progress, across a power cut.
pub(crate) struct NvsStore(Namespace);

impl NvsStore {
    pub(crate) fn open(partition: EspDefaultNvsPartition) -> io::Result<NvsStore> {
        Namespace::open(partition, STORE).map(NvsStore)
    }
}

impl platform::Store for NvsStore {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.0.get(key)
    }

    fn set(&mut self, key: &str, value: &[u8]) -> io::Result<()> {
        self.0.set(key, value)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.0.remove(key)
    }
}

/// The secrets (the Lichess token, Wi-Fi passwords, the computers' tokens), unencrypted. Without
/// its namespace (the NVS full or broken), none is kept and every write fails.
struct NvsSecrets(Option<Namespace>);

impl NvsSecrets {
    fn open(partition: EspDefaultNvsPartition) -> NvsSecrets {
        match Namespace::open(partition, SECRETS) {
            Ok(namespace) => NvsSecrets(Some(namespace)),
            Err(e) => {
                log::warn!("the secrets' NVS: {e}");
                NvsSecrets(None)
            }
        }
    }

    fn namespace(&mut self) -> io::Result<&mut Namespace> {
        self.0
            .as_mut()
            .ok_or_else(|| io::Error::other("the secrets' NVS is not open"))
    }
}

/// The secrets for the application's services, whose stacks are in PSRAM: a thread that reaches the
/// flash keeps them. Without it, none is kept.
pub(crate) fn keep_secrets(partition: EspDefaultNvsPartition) -> Kept {
    let (kept, asked) = secrets::keeper();
    let keep = move || asked.serve(&mut NvsSecrets::open(partition));
    if let Err(e) = tasks::spawn(Driver::Secrets, Box::new(keep)) {
        log::error!("no thread to keep the secrets: {e}");
    }
    kept
}

impl platform::Secrets for NvsSecrets {
    fn get(&self, key: &str) -> Option<String> {
        String::from_utf8(self.0.as_ref()?.get(key)?).ok()
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.namespace()?.set(key, value.as_bytes())
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.namespace()?.remove(key)
    }
}
