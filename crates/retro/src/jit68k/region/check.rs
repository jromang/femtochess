//! The linked regions against the interpreter: synthetic programs, entered at every place, with the
//! budgets and the addresses on both sides of each guard. [`Region::enter`] replays each entry and
//! compares the whole state, so that a case only says how far the native code should have gone.
//!
//! [`check_regions`] runs them on QEMU or a board. On the PC each is a test of its own.

use super::copy_test::NoIo;
use super::{BANK, Region, TEXT, check_copy};
use crate::bus68k::{Bus68k, Pins};
use m68k::{Cpu, Model};
use std::sync::Arc;

mod banks;
mod code;
mod traces;

/// The cases, for [`check_regions`] and for the tests alike.
macro_rules! cases {
    ($($module:ident :: $case:ident,)*) => {
        /// Runs every case on the installed backend, and counts the opcode words that it translates.
        pub fn check_regions() -> usize {
            check_copy();
            $($module::$case();)*
            every_opcode_word()
        }

        #[cfg(all(test, feature = "jit-check"))]
        mod tests {
            use crate::jit68k::TraceMode;
            use crate::rv32::tests::host;

            /// In the layout of a PC or QEMU, then in the board's, which copies with the P4's
            /// vector unit.
            fn in_both_layouts(case: fn()) {
                host::install();
                for mode in [TraceMode::LongCounted, TraceMode::Latency] {
                    mode.select();
                    case();
                }
            }

            #[test]
            fn check_copy() {
                in_both_layouts(super::check_copy);
            }

            #[test]
            fn every_opcode_word() {
                // One that goes down says that the emitter declines what it used to translate.
                in_both_layouts(|| assert_eq!(super::every_opcode_word(), 33_897));
            }

            $(
                #[test]
                fn $case() {
                    in_both_layouts(super::$module::$case);
                }
            )*
        }
    };
}

cases! {
    code::bits_and_unary_operations,
    code::grouped_instructions,
    code::the_guarded_data_base,
    code::indexed_probes,
    code::masks_and_guarded_arithmetic,
    code::signed_literals,
    code::moves_between_pointers,
    code::word_sums,
    code::a_counted_copy,
    code::compare_and_branch,
    code::batches_of_guards,
    code::counted_sums,
    banks::the_hash_bank,
    code::a_frame_reload,
    code::bit_test_flags,
    traces::the_exits_of_a_trace,
    traces::indexed_scans,
    traces::a_probe_at_the_end_of_the_ram,
    traces::counted_branches,
    traces::a_shared_budget,
    traces::indexed_bytes,
    traces::indirect_links,
    traces::a_cold_return,
    banks::both_ends_of_every_bank,
    banks::a_guard_inside_a_block,
    banks::reads_of_a_slow_rom,
    banks::a_chain_of_pointers,
    banks::a_split_store_beside_the_code,
    banks::a_split_store_at_both_ends,
    banks::a_call_and_its_return,
    banks::either_bank_with_an_index,
}

const BASE: u32 = 0x8000_0000;
/// The value of A5 that most regions are compiled for.
const ANCHOR: u32 = BASE + 0x5100;
/// The last byte of the RAM.
const LAST: u32 = BASE + BANK as u32 - 1;

/// The memories of a 68040 board: RAM full of a word that is no instruction, and an empty ROM.
struct Board {
    base: u32,
    ram: Vec<u8>,
    rom: Vec<u32>,
    pins: Pins,
    io: NoIo,
}

impl Board {
    fn new() -> Self {
        Self::at(BASE)
    }

    fn at(base: u32) -> Self {
        Self {
            base,
            ram: vec![0xff; BANK],
            rom: vec![0; 0x8000],
            pins: Pins::default(),
            io: NoIo,
        }
    }

    fn bus(&mut self) -> Bus68k<'_> {
        Bus68k::new(u32::MAX, &mut self.pins, &mut self.io)
            .rom(0, bytemuck::cast_slice(&self.rom), 0)
            .ram(self.base, &mut self.ram, 0)
    }

    /// Without its ROM, which the compiler then leaves out of its reads.
    fn ram_only(&mut self) -> Bus68k<'_> {
        Bus68k::new(u32::MAX, &mut self.pins, &mut self.io).ram(self.base, &mut self.ram, 0)
    }
}

fn compile(bus: &Bus68k<'_>, anchor: Option<u32>) -> Arc<Region> {
    Region::compile(bus, 0..TEXT, anchor).expect("a region")
}

/// A 68040 at `pc` in the region, with the A5 that it was compiled for.
fn cpu(pc: u32) -> Cpu {
    let mut cpu = Cpu::new(Model::M68040);
    cpu.pc = BASE + pc;
    cpu.a[5] = ANCHOR;
    cpu
}

/// Every opcode word, with one instruction to run. The forms that are rejected must return with
/// nothing changed. Returns how many are not.
fn every_opcode_word() -> usize {
    let mut board = Board::new();
    board.ram.fill(0x83);
    let mut supported = 0;
    for root in (0..65536).step_by(TEXT / 8) {
        for (i, chunk) in board.ram[..TEXT]
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .enumerate()
        {
            let op = (root + i) as u16;
            chunk[..2].copy_from_slice(&op.to_be_bytes());
            chunk[2..].copy_from_slice(&[0x00, 0x04, 0, 0x08, 0x4e, 0x71]);
        }
        let mut bus = board.ram_only();
        let region = compile(&bus, None);
        for i in 0..TEXT / 8 {
            let op = (root + i) as u32;
            let mut cpu = Cpu::new(Model::M68040);
            let pc = (8 * i) as u32;
            cpu.pc = BASE + pc;
            cpu.d = [
                0x0000_0004,
                0xffffffff,
                0x7fff,
                0x8000,
                0x7fffffff,
                0x80000000,
                0x7f,
                0x80,
            ];
            cpu.a = std::array::from_fn(|r| BASE + 0x5000 + 64 * r as u32);
            cpu.set_ccr(op as u16);
            let (_, n) = region.enter(&mut cpu, &mut bus, pc, 1);
            assert!(n <= 1);
            supported += n as usize;
        }
    }
    supported
}
