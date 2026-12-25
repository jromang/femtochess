//! The NVS (the flash's key-value store, partition `nvs`): the game in progress
//! ([`platform::Store`]) and the secrets ([`platform::Secrets`]), each in a namespace of its own.
//!
//! **The secrets are not encrypted** (decided on 2026-12-15): NVS encryption needs flash encryption
//! or an HMAC key in eFuses, which this firmware never turns on. They never go to the SD card or
//! to the logs.

use std::ffi::CString;
use std::io;

use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::{EspError, esp, nvs_commit, nvs_set_blob};
use femtochess_platform as platform;

/// The game store's namespace.
const STORE: &str = "femtochess";
/// The secrets' namespace.
const SECRETS: &str = "secrets";
/// The NVS's longest key (15 characters, its terminating zero apart).
const KEY_MAX: usize = 15;

fn io_error(e: EspError) -> io::Error {
    io::Error::other(e.to_string())
}

/// The NVS's key for `key`: itself when it fits, else `~` and 14 hexadecimal digits of its FNV-1a
/// hash (`remote.<a bridge's id>` is longer than the NVS allows).
fn nvs_key(key: &str) -> String {
    if key.len() <= KEY_MAX && !key.starts_with('~') {
        return key.to_string();
    }
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("~{:014x}", hash >> 8)
}

/// A namespace of the NVS, opened for reading and writing.
struct Namespace(EspNvs<NvsDefault>);

impl Namespace {
    fn open(partition: EspDefaultNvsPartition, name: &str) -> io::Result<Namespace> {
        EspNvs::new(partition, name, true)
            .map(Namespace)
            .map_err(io_error)
    }

    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let key = nvs_key(key);
        let len = self.0.blob_len(&key).ok()??;
        let mut value = vec![0; len];
        let read = self.0.get_blob(&key, &mut value).ok()??.len();
        value.truncate(read);
        Some(value)
    }

    /// Writes `value` whole or not at all: the NVS keeps the old value until the new one is
    /// written (`EspNvs::set_blob` erases it first, which a power cut must not catch).
    fn set(&mut self, key: &str, value: &[u8]) -> io::Result<()> {
        let key = CString::new(nvs_key(key)).map_err(io::Error::other)?;
        let handle = self.0.handle();
        // SAFETY: `handle` is the namespace's, open as long as `self.0`; `key` is a zero-ended
        // string and `value` a slice, both alive across the call, which only reads them.
        esp!(unsafe { nvs_set_blob(handle, key.as_ptr(), value.as_ptr().cast(), value.len()) })
            .map_err(io_error)?;
        // SAFETY: as above; the commit only uses the handle.
        esp!(unsafe { nvs_commit(handle) }).map_err(io_error)
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.0.remove(&nvs_key(key)).map(|_| ()).map_err(io_error)
    }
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
pub(crate) struct NvsSecrets(Option<Namespace>);

impl NvsSecrets {
    pub(crate) fn open(partition: EspDefaultNvsPartition) -> NvsSecrets {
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
