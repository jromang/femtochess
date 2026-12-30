//! Both access modes issue the same kind of session key. Only the local
//! application can choose the mode, when it starts a new listener.
use std::io;
use std::net::IpAddr;
use std::sync::atomic::Ordering;
use std::time::Instant;

use femtochess_platform::Threads;
use femtochess_storage::FolderFiles;
use subtle::ConstantTimeEq;

use crate::api::{Key, WebError};
use crate::{Server, TRIES, Worker};

#[derive(Clone)]
pub(super) enum Pairing {
    Pin { code: String, until: Instant },
    Direct,
}

impl Pairing {
    pub(super) fn code(&self) -> Option<&str> {
        match self {
            Self::Pin { code, until } if Instant::now() < *until => Some(code),
            _ => None,
        }
    }
}

impl Server {
    /// Anyone who can reach this listener can request control of the simulator.
    pub fn start_direct(
        threads: &dyn Threads,
        ip: IpAddr,
        port: u16,
        card: Option<FolderFiles>,
    ) -> io::Result<Self> {
        Self::listen(threads, ip, port, card, Pairing::Direct)
    }

    pub fn direct(&self) -> bool {
        matches!(self.pairing, Pairing::Direct)
    }
}

impl Worker {
    pub(super) fn direct_key(&self) -> Option<Key> {
        matches!(self.pairing, Pairing::Direct).then(|| Key {
            token: self.owner.clone(),
        })
    }

    pub(super) fn check_pin_length(&self, length: usize) -> Result<(), WebError> {
        if self.tries >= TRIES
            || self.paired.load(Ordering::Acquire)
            || self.pairing.code().is_none_or(|pin| pin.len() != length)
        {
            return Err(WebError::WrongPin);
        }
        Ok(())
    }

    pub(super) fn pair(&mut self, pin: &[u8]) -> Result<Key, WebError> {
        // Reading the request body may outlast the code shown on the device.
        let code = self.pairing.code().ok_or(WebError::WrongPin)?;
        if bool::from(pin.ct_eq(code.as_bytes())) {
            self.paired.store(true, Ordering::Release);
            return Ok(Key {
                token: self.owner.clone(),
            });
        }
        self.tries += 1;
        if self.tries >= TRIES {
            self.locked.store(true, Ordering::Release);
        }
        Err(WebError::WrongPin)
    }
}
