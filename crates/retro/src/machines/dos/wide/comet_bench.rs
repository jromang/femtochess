//! Comet B62 has a variable piece list after its start-up search.
//! Request a new game and disable the hardware-dependent hash table.
use super::{HZ, Halt, Wide, command};
use std::time::Instant;

pub(super) fn enabled() -> bool {
    super::super::depth_control() && option_env!("FEMTOCHESS_COMET_CONTROL") == Some("1")
}

pub(super) fn restart(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    command(pc, b"an\r", stop)?;
    pc.run(4 * HZ, None, stop)?;
    command(pc, b"hash\r", stop)?;
    pc.run(3 * HZ, None, stop)?;
    Ok(())
}

// The same string routine draws and removes "searching". Check the
// source pointer and the caller's stack to exclude unrelated labels.
fn label(pc: &mut Wide, end: u64, stack: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    while pc.cycles() < end {
        if !pc.run(end - pc.cycles(), Some(0x3923c), stop)? {
            break;
        }
        if pc.source_index() == 0x15041a && pc.stack_pointer() == stack {
            return Ok(());
        }
    }
    Err(Halt::Refused)
}

pub(super) fn measure(pc: &mut Wide, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    label(pc, end, 0x4be4, stop)?;
    let start = pc.cycles();
    let clock = Instant::now();
    label(pc, end, 0x4bb4, stop)?;
    let wall = clock.elapsed().as_micros();
    println!("COMET LABEL {} {wall}", pc.cycles() - start);
    Ok(())
}
