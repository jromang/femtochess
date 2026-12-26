mod conformance;

use super::history::STATE;
use super::*;
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Pins(u32);
impl Port for Pins {
    fn input(&self) -> u32 {
        self.0
    }
    fn output(&mut self, data: u32) {
        self.0 = data;
    }
    #[cfg(feature = "sparc-jit")]
    fn pins(&self) -> (u32, u32) {
        (0, 0)
    }
    #[cfg(feature = "sparc-jit")]
    fn finish(&mut self, data: u32, _: u32, _: u32) {
        self.0 = data;
    }
}
fn program(words: &[u32]) -> Core<Pins> {
    let mut chips = vec![0; ROM];
    for (i, w) in words.iter().enumerate() {
        for (lane, b) in w.to_be_bytes().into_iter().enumerate() {
            chips[lane * ROM / 4 + i] = b;
        }
    }
    Core::new(&chips, Pins::default())
}
#[test]
fn branches_execute_or_annul_the_slot_and_never_change_g0() {
    // BA, then BA,a. The second delay slot must not overwrite g1.
    let mut core = program(&[0x10800002, 0x82102001, 0x30800002, 0x82102002, 0x80102003]);
    assert_eq!(core.rom[0], 0x10800002);
    core.step().expect("BA");
    assert_eq!((core.cpu.pc, core.cpu.npc), (4, 8));
    core.step().expect("delay");
    core.step().expect("BA,a");
    assert_eq!(core.cpu.pc, 16);
    core.step().expect("write g0");
    assert_eq!(&core.cpu.regs[..2], &[0, 1]);
    let mut c = program(&[0x22800003, 0x82102001, 0x01000000, 0x01000000]);
    c.step().expect("untaken BE,a");
    assert_eq!(c.cpu.pc, 8);
}

#[test]
fn windows_overlap_across_wrap_and_traps_save_both_pcs() {
    let mut c = Cpu::new();
    c.regs[8] = 42;
    c.regs[17] = 10;
    c.rotate(7);
    assert_eq!(c.regs[24], 42);
    c.regs[24] = 77;
    c.rotate(0);
    assert_eq!((c.regs[8], c.regs[17]), (77, 10));
    c.psr |= ET;
    c.npc = 0x44;
    c.tbr = RAM;
    c.trap(0x11).expect("IRQ1");
    assert_eq!((c.pc, c.npc), (RAM + 0x110, RAM + 0x114));
    assert_eq!((c.regs[17], c.regs[18]), (0, 0x44));
    assert_eq!(c.psr & ET, 0);
    assert_eq!(c.trap(0x11), Err(Halt::Crashed));
}
#[test]
fn arithmetic_sets_borrow_and_signed_overflow() {
    let mut core = program(&[0x80a06001, 0x80806001]);
    core.step().expect("cmp g1,1");
    assert_eq!(core.cpu.psr & ICC, N | C);
    core.cpu.regs[1] = 0x7fffffff;
    core.step().expect("addcc g1,1,g0");
    assert_eq!(core.cpu.psr & ICC, N | V);
    assert!(!core.cpu.condition(3));
}

#[test]
fn big_endian_memory_and_atomic_swap() {
    let mut c = program(&[]);
    c.store(RAM, 11, 0x80ab5678).expect("word");
    c.memory(0, 9, RAM, 1).expect("signed byte");
    c.memory(0, 2, RAM + 2, 2).expect("halfword");
    assert_eq!(&c.cpu.regs[1..3], &[0xffffff80, 0x5678]);
    c.memory(0, 5, RAM + 1, 2).expect("byte store");
    c.memory(0, 15, RAM, 1).expect("swap");
    assert_eq!(c.cpu.regs[1], 0x80785678);
    assert_eq!(c.ram[0], 0xffffff80);
    assert_eq!(c.memory(0, 0, RAM + 1, 3), Err(Halt::Crashed));
    assert_eq!(c.store(RAM + SIZE as u32, 11, 0), Err(Halt::Crashed));
}

#[test]
fn takeback_restores_changed_pages_and_keeps_recent_hash_entries() {
    let mut c = program(&[]);
    c.ram[0] = 1;
    c.compact();
    let initial = c.clone();
    c.run_until(0).expect("restore");
    c.ram[0] = 2;
    c.ram[STATE] = 3;
    c.compact();
    assert!(c.ram.is_empty());
    assert!(!Arc::ptr_eq(&c.history.pages[0], &initial.history.pages[0]));
    assert!(Arc::ptr_eq(&c.history.pages[1], &initial.history.pages[1]));
    let ram = initial.history.resume();
    assert_eq!((ram[0], ram[STATE]), (1, 3));
}
