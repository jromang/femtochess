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

/// The same, on a device that has no room for the threads of these classes.
#[derive(Clone, Copy, Debug)]
pub struct NoRoomFor(pub &'static [ThreadClass]);

impl Threads for NoRoomFor {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        if self.0.contains(&class) {
            return Err(std::io::ErrorKind::OutOfMemory.into());
        }
        StdThreads.spawn(class, run)
    }
}
