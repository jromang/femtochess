//! What runs the SPARClite's program in the interpreter's place: its translated code.

use super::{Core, Port, jit};
use crate::cpu::{Accelerator, Halt};

pub(super) struct Native;

impl<P: Port> Accelerator<Core<P>, ()> for Native {
    fn start(_: &mut Core<P>, (): &mut ()) -> Self {
        Self
    }

    #[inline(always)]
    fn try_run(&mut self, core: &mut Core<P>, (): &mut (), budget: u32) -> Result<u32, Halt> {
        let budget = budget as i32;
        let mut left = budget;
        let cpu = &core.cpu;
        if cpu.pc.wrapping_sub(jit::BASE) < jit::TEXT && cpu.npc == cpu.pc + 4 {
            core.native(&mut left)?;
        }
        #[cfg(feature = "bench-waits")]
        if left > 0 {
            crate::cpu::linked::step();
        }
        Ok((budget - left) as u32)
    }
}
