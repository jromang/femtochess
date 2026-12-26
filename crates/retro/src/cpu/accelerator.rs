//! What may run a program in the interpreter's place.

use super::Halt;

/// An accelerator of the core `C`, whose board is `B`: the program's code translated for the host,
/// a loop of it run whole. It leaves the registers, the memory and the clock as the interpreter
/// would. The tests check it at every budget, and the `jit-check` features each time it runs.
///
/// A core asks for it at one place, before each instruction. Without the feature of its translator
/// it asks `Interpreted`, and the compiler removes the question.
pub(super) trait Accelerator<C, B: ?Sized> {
    /// At the start of a run of the core.
    fn start(cpu: &mut C, board: &mut B) -> Self;

    /// Runs the program from the next instruction on for `budget` clocks, or to the end of the
    /// instruction that crosses them, or less. The clocks it took: 0 if it leaves the instruction
    /// to the interpreter, which also goes on when some are left.
    fn try_run(&mut self, cpu: &mut C, board: &mut B, budget: u32) -> Result<u32, Halt>;
}
