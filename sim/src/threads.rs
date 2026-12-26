//! The engines' threads on the PC: std's, with its default stack, but Gaia's.

use std::thread::JoinHandle;

use femtochess_platform::{ThreadClass, Threads};

/// Gaia's stack on the PC: it builds its per-thread data on the stack and searches deep. A
/// debug build needs several times the board's measured size (`femtochess_gaia::STACK`); the
/// PC's stacks are only reserved, their pages taken as they are used.
const GAIA_STACK: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub struct StdThreads;

impl Threads for StdThreads {
    fn spawn(
        &self,
        class: ThreadClass,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<JoinHandle<()>> {
        let thread = std::thread::Builder::new().name(class.name().into());
        if class == ThreadClass::Gaia {
            thread.stack_size(GAIA_STACK).spawn(run)
        } else {
            thread.spawn(run)
        }
    }
}
