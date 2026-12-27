//! The secrets kept by one thread for the others.
//!
//! The flash's driver refuses a thread whose stack is in PSRAM. The network's services keep a few
//! secrets a day, and their stacks would take 16 KB each of the internal RAM for it: they ask this
//! thread instead, whose stack is small.

use std::io;
use std::sync::mpsc::{self, Receiver, Sender};

use femtochess_platform::Secrets;

/// What is asked of the keeper, and where its answer goes.
enum Request {
    Get(String, Sender<Option<String>>),
    Set(String, String, Sender<io::Result<()>>),
    Remove(String, Sender<io::Result<()>>),
}

/// The secrets, asked of their keeper: one for each service.
#[derive(Clone, Debug)]
pub struct Kept(Sender<Request>);

/// The keeper's side: what it is asked.
#[derive(Debug)]
pub struct Asked(Receiver<Request>);

/// A keeper's two sides.
pub fn keeper() -> (Kept, Asked) {
    let (kept, asked) = mpsc::channel();
    (Kept(kept), Asked(asked))
}

impl Asked {
    /// Answers from `secrets` until nobody can ask any more.
    pub fn serve(self, secrets: &mut dyn Secrets) {
        for request in self.0 {
            // Whoever asked waits for the answer: it is gone only if its thread is.
            let _answered = match request {
                Request::Get(key, answer) => answer.send(secrets.get(&key)).is_ok(),
                Request::Set(key, value, answer) => answer.send(secrets.set(&key, &value)).is_ok(),
                Request::Remove(key, answer) => answer.send(secrets.remove(&key)).is_ok(),
            };
        }
    }
}

impl Kept {
    fn ask<T>(&self, request: impl FnOnce(Sender<T>) -> Request) -> io::Result<T> {
        let gone = || io::Error::other("nobody keeps the secrets");
        let (answer, answered) = mpsc::channel();
        self.0.send(request(answer)).map_err(|_| gone())?;
        answered.recv().map_err(|_| gone())
    }
}

impl Secrets for Kept {
    fn get(&self, key: &str) -> Option<String> {
        self.ask(|answer| Request::Get(key.into(), answer))
            .unwrap_or_else(|e| {
                log::error!("the secret {key} not read: {e}");
                None
            })
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.ask(|answer| Request::Set(key.into(), value.into(), answer))?
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.ask(|answer| Request::Remove(key.into(), answer))?
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use femtochess_platform::MemorySecrets;

    use super::*;

    #[test]
    fn each_service_finds_what_another_keeps() {
        let (kept, asked) = keeper();
        let thread = thread::spawn(move || asked.serve(&mut MemorySecrets::default()));
        let mut wifi = kept.clone();
        let mut lichess = kept;
        assert_eq!(wifi.get("wifi"), None);
        wifi.set("wifi", "password").expect("kept");
        lichess.set("token", "lip_1").expect("kept");
        assert_eq!(lichess.get("wifi").as_deref(), Some("password"));
        assert_eq!(wifi.get("token").as_deref(), Some("lip_1"));
        wifi.remove("wifi").expect("removed");
        assert_eq!(lichess.get("wifi"), None);
        drop((wifi, lichess));
        thread
            .join()
            .expect("the keeper ends with its last service");
    }

    /// The flash full or broken.
    struct Refuses;

    impl Secrets for Refuses {
        fn get(&self, _: &str) -> Option<String> {
            None
        }

        fn set(&mut self, _: &str, _: &str) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }

        fn remove(&mut self, _: &str) -> io::Result<()> {
            Err(io::Error::from(io::ErrorKind::StorageFull))
        }
    }

    #[test]
    fn a_service_is_told_why_its_secret_is_not_kept() {
        let (mut kept, asked) = keeper();
        thread::spawn(move || asked.serve(&mut Refuses));
        let refused = kept.set("token", "lip_1").expect_err("refused");
        assert_eq!(refused.kind(), io::ErrorKind::StorageFull);
        let refused = kept.remove("token").expect_err("refused");
        assert_eq!(refused.kind(), io::ErrorKind::StorageFull);
    }

    #[test]
    fn without_a_keeper_nothing_is_kept_and_nobody_waits() {
        let (mut kept, asked) = keeper();
        drop(asked);
        assert_eq!(kept.get("token"), None);
        kept.set("token", "lip_1").expect_err("nobody keeps it");
        kept.remove("token").expect_err("nobody keeps it");
    }
}
