use std::thread::{Builder, JoinHandle};

use femtochess_platform::Threads;

/// The standard library's threads, with its default stack.
#[derive(Clone, Copy, Debug)]
pub struct StdThreads;

impl Threads for StdThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        Builder::new().name(name.into()).spawn(run)
    }
}
