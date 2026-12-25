//! Programs that exercise a processor by themselves and say what they found.

use femtochess_test_support::data;

/// A processor that runs CP/M programs: an 8080 or a Z80.
pub(in crate::cpu) trait CpM {
    /// PC, the C register, DE.
    fn at(&self) -> (u16, u8, u16);

    fn halted(&self) -> bool;

    fn step(&mut self, memory: &mut [u8]);
}

/// Where CP/M loads a program, and its system calls' entry.
pub(in crate::cpu) const START: u16 = 0x0100;
const BDOS: u16 = 0x0005;
/// The top of the memory a program may use.
pub(in crate::cpu) const TOP: u16 = 0xf000;

/// Runs a CP/M program until it exits, with the system calls that write to the console: what it
/// wrote.
pub(in crate::cpu) fn cpm(cpu: &mut impl CpM, name: &str) -> String {
    let path = data(&format!("exercisers/{name}"));
    let program = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut memory = vec![0u8; 0x1_0000];
    let start = usize::from(START);
    memory[start..start + program.len()].copy_from_slice(&program);
    // HALT where a program goes to exit; RET where it calls the system, and that memory's top.
    memory[0] = 0x76;
    memory[usize::from(BDOS)] = 0xc9;
    memory[usize::from(BDOS) + 1..][..2].copy_from_slice(&TOP.to_le_bytes());
    let mut output = String::new();
    while !cpu.halted() {
        let (pc, call, argument) = cpu.at();
        if pc == BDOS {
            match call {
                2 => output.push(char::from(argument as u8)),
                9 => {
                    let text = memory[usize::from(argument)..].iter();
                    output.extend(text.take_while(|c| **c != b'$').map(|c| char::from(*c)));
                }
                _ => {}
            }
        }
        cpu.step(&mut memory);
    }
    println!("{output}");
    output
}
