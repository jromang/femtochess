//! The cores whose translator is left out.

use super::Halt;
use super::accelerator::Accelerator;

/// No accelerator: the interpreter runs everything.
pub(super) struct Interpreted;

impl<C, B: ?Sized> Accelerator<C, B> for Interpreted {
    fn start(_: &mut C, _: &mut B) -> Self {
        Self
    }

    #[inline(always)]
    fn try_run(&mut self, _: &mut C, _: &mut B, _: u32) -> Result<u32, Halt> {
        Ok(0)
    }
}
