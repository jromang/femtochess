//! The engines' threads on the PC: std's, with its default stack, but Gaia's.

use std::thread::JoinHandle;

use femtochess_platform::{GAIA_THREAD, Threads};

/// Gaia's stack on the PC: it builds its per-thread data on the stack and searches deep. A
/// debug build needs several times the board's measured size (`femtochess_gaia::STACK`); the
/// PC's stacks are only reserved, their pages taken as they are used.
const GAIA_STACK: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct StdThreads;

impl Threads for StdThreads {
    fn spawn(&self, name: &str, run: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        let thread = std::thread::Builder::new().name(name.into());
        if name == GAIA_THREAD {
            thread.stack_size(GAIA_STACK).spawn(run)
        } else {
            thread.spawn(run)
        }
    }
}
