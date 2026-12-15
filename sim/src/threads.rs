//! The engines' threads on the PC: std's, with its default stack.

use std::thread::JoinHandle;

use femtochess_platform::Threads;

#[derive(Debug)]
pub struct StdThreads;

impl Threads for StdThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new().name(name.into()).spawn(run)
    }
}
