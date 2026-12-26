use std::thread::{Builder, JoinHandle};

use femtochess_platform::{ThreadClass, Threads};

/// The standard library's threads, with its default stack.
#[derive(Clone, Copy, Debug)]
pub struct StdThreads;

impl Threads for StdThreads {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        Builder::new().name(class.name().into()).spawn(run)
    }
}
