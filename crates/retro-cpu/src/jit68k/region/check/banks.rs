//! Regions that reach a second bank of RAM: the hash tables, and the boards of the Mephisto
//! modules and tournament machines.

use super::{ANCHOR, BASE, Board, compile, cpu};
use crate::bus68k::{Bus68k, Pins};
use crate::jit68k::JitProfile;
use crate::jit68k::region::Region;
use crate::jit68k::region::copy_test::NoIo;
use crate::jit68k::{ALMERIA, GENIUS, MODULE, TOURNAMENT};
use m68k::{Cpu, Model};
use std::sync::Arc;

/// The 68040's hash table.
const HASH_BASE: u32 = 0x28_0000;
const HASH_BYTES: usize = 0x10_0000;

const GENIUS_RAM: u32 = 0x8000_0000;
const GENIUS_HASH: u32 = 0x4000_0000;
const GENIUS_ROM_WAIT: u32 = 20;

/// MOVEQ #-1,D0 / MOVE.W D0,(A0) / MOVE.W (A0),D1. The failed store must recover the flags of MOVEQ
/// and refund its clocks. The last aligned word fits, the next address is outside the bank.
pub(super) fn the_hash_bank() {
    let mut extra = vec![0u32; HASH_BYTES / 4];
    let mut board = Board::new();
    let mut bus = board.bus();
    bus.ram[..8].copy_from_slice(&[0x70, 0xff, 0x30, 0x80, 0x32, 0x10, 0xff, 0xff]);
    let region = compile(&bus, Some(ANCHOR));
    let mut cpu = cpu(0);
    cpu.a[0] = HASH_BASE;
    assert_eq!(region.enter(&mut cpu, &mut bus, 0, 100), (4, 1));
    assert_eq!(cpu.ccr() & 15, 8);
    let mut bus = bus.ram(HASH_BASE, bytemuck::cast_slice_mut(&mut extra), 0);
    for (offset, budget, expected) in [
        (0, 19, (0, 0)),
        (0, 20, (20, 3)),
        (HASH_BYTES - 2, 100, (20, 3)),
        (1, 100, (4, 1)),
        (HASH_BYTES, 100, (4, 1)),
    ] {
        cpu.pc = BASE;
        cpu.a[0] = HASH_BASE + offset as u32;
        cpu.set_ccr(0x17);
        assert_eq!(region.enter(&mut cpu, &mut bus, 0, budget), expected);
        assert_eq!(cpu.ccr(), if expected.1 == 0 { 0x17 } else { 0x18 });
    }
}

/// A machine that uses the full 32-bit bus, whose search runs from the middle of its RAM.
struct Module {
    base: u32,
    ram: Vec<u8>,
    hash: Vec<u32>,
    book: Vec<u32>,
    pins: Pins,
    io: NoIo,
}

impl Module {
    /// The search is where the profile has it in the RAM.
    fn new(profile: &'static JitProfile, base: u32) -> Self {
        let mut ram = vec![0xff; profile.ram];
        let start = profile.window.start;
        let mut put = |at: usize, code: &[u8]| ram[at..at + code.len()].copy_from_slice(code);
        // MOVE.L D0,(A2) / MOVE.L (A2),D1 / unsupported
        put(start, &[0x24, 0x80, 0x22, 0x12]);
        // EOR.L D5,2(A4) / unsupported
        put(start + 8, &[0xbb, 0xac, 0, 2]);
        // MOVEQ #1,D0 / MOVE.L (A2),D1 / unsupported
        put(start + 16, &[0x70, 0x01, 0x22, 0x12]);
        // RTS / data word / MOVEQ #7,D2. A linear decoder sees the data and MOVEQ together as
        // ORI.W #$7407,D0.
        put(start + 24, &[0x4e, 0x75, 0x00, 0x40, 0x74, 0x07]);
        // MOVE.B (A6),D1 / MOVE.W (A6)+,D0 / unsupported
        put(start + 32, &[0x12, 0x16, 0x30, 0x1e]);
        // MOVEA.L (A5)+,A0 / MOVE.L -4(A3),D0 / MOVE.L D0,(A1)
        put(
            start + 40,
            &[0x20, 0x5d, 0x20, 0x2b, 0xff, 0xfc, 0x22, 0x80],
        );
        put(0x7efc, &0x7654_3210u32.to_be_bytes());
        Self {
            base,
            ram,
            hash: vec![0; 0x80000 / 4],
            book: vec![0x1234_5678u32.to_be(); 0x40000 / 4],
            pins: Pins::default(),
            io: NoIo,
        }
    }

    fn genius() -> Self {
        Self::new(&GENIUS, GENIUS_RAM)
    }

    /// The Genius alone has a hash bank and a ROM within reach.
    fn bus(&mut self) -> Bus68k<'_> {
        let bus = Bus68k::new(u32::MAX, &mut self.pins, &mut self.io);
        let bus = bus.ram(self.base, &mut self.ram, 0);
        if self.base == GENIUS_RAM {
            bus.ram(GENIUS_HASH, bytemuck::cast_slice_mut(&mut self.hash), 0)
                .rom(0, bytemuck::cast_slice(&self.book), GENIUS_ROM_WAIT)
        } else {
            bus
        }
    }
}

fn search(profile: &'static JitProfile, bus: &Bus68k<'_>) -> Arc<Region> {
    Region::compile(bus, profile, None).expect("a region")
}

/// Both ends of each bank and both sides of the protected code, with an alias at the bottom of the
/// address space.
/// MOVE.L D0,(A2) / MOVE.L (A2),D1 / unsupported.
pub(super) fn both_ends_of_every_bank() {
    for (model, base, profile) in [
        (Model::M68020, 0x4000_0000, &ALMERIA),
        (Model::M68020, 0x4000_0000, &MODULE),
        (Model::M68030, GENIUS_RAM, &GENIUS),
    ] {
        let mut machine = Module::new(profile, base);
        let mut bus = machine.bus();
        let mut cpu = Cpu::new(model);
        let region = search(profile, &bus);
        let text = base + profile.window.start as u32;
        let end = base + profile.ram as u32;
        for (addr, writable) in [
            (0, false),
            (base, true),
            (text - 4, true),
            (text, false),
            (text + 0x7ffc, false),
            (text + 0x8000, true),
            (end - 4, true),
            (end, false),
        ]
        .into_iter()
        .chain(
            [
                (GENIUS_HASH, true),
                (GENIUS_HASH + 0x7fffc, true),
                (GENIUS_HASH + 0x7fffe, false),
                (GENIUS_HASH + 0x80000, false),
            ]
            .into_iter()
            .filter(|_| model == Model::M68030),
        ) {
            cpu.pc = text;
            cpu.a[2] = addr;
            cpu.d[0] = 0x1234_abcd;
            cpu.d[1] = 0;
            let (_, steps) = region.enter(&mut cpu, &mut bus, 0, 100);
            assert_eq!(steps, if writable { 2 } else { 0 }, "{addr:x}");
            assert_eq!(cpu.d[1], if writable { cpu.d[0] } else { 0 });
            assert!(region.valid(&bus));
        }
    }
}

/// A guard that fails in the middle of a block must leave only the MOVEQ before it, with its clocks
/// and flags. When only the first instruction fits, the whole group goes to the interpreter before
/// it changes a register. The MOVEQ after the RTS and its data word has an entry of its own.
/// MOVEQ #1,D0 / MOVE.L (A2),D1 / unsupported / RTS / data / MOVEQ #7,D2.
pub(super) fn a_guard_inside_a_block() {
    let mut machine = Module::genius();
    let (text, end) = (GENIUS_RAM + 0x25000, GENIUS_RAM + 0x40000);
    let mut bus = machine.bus();
    let mut cpu = Cpu::new(Model::M68030);
    let region = search(&GENIUS, &bus);
    bus.ram[0x3fffc..].copy_from_slice(&0x1234_abcdu32.to_be_bytes());
    for (addr, n) in [(end - 4, 2), (end - 3, 1), (end - 2, 1), (end, 1)] {
        cpu.pc = text + 16;
        cpu.a[2] = addr;
        cpu.d[0] = 0;
        cpu.d[1] = 0;
        cpu.set_ccr(0x1f);
        let (cost, steps) = region.enter(&mut cpu, &mut bus, 16, 100);
        assert_eq!(steps, n);
        if n == 1 {
            assert_eq!(cost, 4);
        }
        assert_eq!(cpu.ccr(), 0x10);
        assert_eq!(cpu.d[0], 1);
        assert_eq!(cpu.d[1], if n == 2 { 0x1234_abcd } else { 0 });
    }
    // Only the first instruction fits. The entire group must
    // yield to the interpreter before modifying any register.
    cpu.pc = text + 16;
    cpu.a[2] = end - 4;
    cpu.d[0] = 0;
    assert_eq!(region.enter(&mut cpu, &mut bus, 16, 4), (0, 0));
    assert_eq!(cpu.d[0], 0);
    cpu.pc = text + 28;
    assert_eq!(region.enter(&mut cpu, &mut bus, 28, 100), (4, 1));
    assert_eq!(cpu.d[2], 7);
    assert_eq!(cpu.d[0], 0);
}

/// Both reads of the book wait 20 clocks. A direct entry on the second MOVE must still check the
/// alignment and the bounds, and a ROM without its waits is not the one that was compiled.
/// MOVE.B (A6),D1 / MOVE.W (A6)+,D0 / unsupported.
pub(super) fn reads_of_a_slow_rom() {
    let mut machine = Module::genius();
    let (base, text) = (GENIUS_RAM, GENIUS_RAM + 0x25000);
    let mut bus = machine.bus();
    let mut cpu = Cpu::new(Model::M68030);
    let region = search(&GENIUS, &bus);
    for (pc, address, steps) in [
        (32, 0x3fffe, 2),
        (32, 0x3ffff, 1),
        (32, 0x40000, 0),
        (32, base, 0),
        (34, 0, 1),
        (34, 1, 0),
        (34, 0x40000, 0),
    ] {
        cpu.pc = text + pc;
        cpu.a[6] = address;
        assert_eq!(
            region.enter(&mut cpu, &mut bus, pc, 100),
            (28 * steps, steps)
        );
    }
    bus.rom_wait = 0;
    assert!(!region.valid(&bus));
    bus.rom_wait = GENIUS_ROM_WAIT;
    assert!(region.valid(&bus));
}

/// Three guards in one block: a vector, the frame and the destination.
/// MOVEA.L (A5)+,A0 / MOVE.L -4(A3),D0 / MOVE.L D0,(A1).
pub(super) fn a_chain_of_pointers() {
    let mut machine = Module::genius();
    let (base, end) = (GENIUS_RAM, GENIUS_RAM + 0x40000);
    let text = base + 0x25000;
    let mut bus = machine.bus();
    let mut cpu = Cpu::new(Model::M68030);
    let region = search(&GENIUS, &bus);
    let frame = base + 0x7f00;
    for (vector, a3, dest, n) in [
        (end - 2, frame, base, 0),
        (end - 6, frame, base, 0),
        (end - 4, frame - 4, base, 1),
        (end - 4, frame, base + 0x20000, 2),
        (end - 4, frame, base + 0x1fffc, 3),
    ] {
        cpu.pc = text + 40;
        cpu.a[5] = vector;
        cpu.a[3] = a3;
        cpu.a[1] = dest;
        assert_eq!(region.enter(&mut cpu, &mut bus, 40, 100).1, n);
        assert_eq!(cpu.a[5], vector + if n == 0 { 0 } else { 4 });
        if n >= 2 {
            assert_eq!(cpu.d[0], 0x7654_3210);
        }
    }
}

/// A long that is not aligned, below and across the start of the code.
/// EOR.L D5,2(A4) / unsupported.
pub(super) fn a_split_store_beside_the_code() {
    let mut machine = Module::genius();
    let (base, text) = (GENIUS_RAM, GENIUS_RAM + 0x25000);
    let mut bus = machine.bus();
    let mut cpu = Cpu::new(Model::M68030);
    let region = search(&GENIUS, &bus);
    for (addr, n) in [
        (base - 2, 0),
        (base, 1),
        (base + 2, 1),
        (text - 4, 1),
        (text - 2, 0),
        (text, 0),
    ] {
        cpu.pc = text + 8;
        cpu.a[4] = addr - 2;
        cpu.d[5] = 0x1122_3344;
        assert_eq!(region.enter(&mut cpu, &mut bus, 8, 100).1, n);
        assert!(region.valid(&bus));
    }
}

/// The tournament machines' map: the search in the middle of the RAM at zero, and a hash bank.
fn tournament(check: impl FnOnce(&Region, &mut Bus68k<'_>)) {
    let mut ram = vec![0xff; 0x40000];
    ram[0x4000..0x4010].copy_from_slice(&[
        0x4e, 0x95, 0xff, 0xff, 0x4a, 0xd4, 0x4e, 0x75,
        // MOVE.L D0,(A2) / MOVE.L (A2,D4.L),D6 / unsupported
        0x24, 0x80, 0x2c, 0x32, 0x48, 0x00, 0xff, 0xff,
    ]);
    ram[0x4010..0x4014].copy_from_slice(&[0xbb, 0xac, 0, 2]);
    let mut extra = vec![0u32; 0x20_0000 / 4];
    let (mut pins, mut io) = (Pins::default(), NoIo);
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
        .ram(0, &mut ram, 0)
        .ram(0x8000_0000, bytemuck::cast_slice_mut(&mut extra), 0);
    let region = Region::compile(&bus, &TOURNAMENT, None).expect("a region");
    check(&region, &mut bus);
}

/// The split store at both ends of what can be written, and across into code or I/O.
/// EOR.L D5,2(A4) / unsupported.
pub(super) fn a_split_store_at_both_ends() {
    tournament(|region, bus| {
        for (addr, n) in [
            (0xbffe, 0),
            (0xc000, 1),
            (0xc002, 1),
            (0x3fffc, 1),
            (0x3fffe, 0),
        ] {
            let mut cpu = Cpu::new(Model::M68030);
            cpu.pc = 0x4010;
            cpu.a[4] = addr - 2;
            cpu.d[5] = 0x1234_abcd;
            assert_eq!(region.enter(&mut cpu, bus, 16, 100).1, n);
        }
    });
}

/// The return link, both guards of the JSR and the barrier on writes to the text.
/// JSR (A5) / trap / TAS (A4) / RTS.
pub(super) fn a_call_and_its_return() {
    tournament(|region, bus| {
        for (target, sp, data, n) in [
            (0x4004, 0x28000, 0x20000, 3),
            (0x4005, 0x28000, 0x20000, 0),
            (0xc000, 0x28000, 0x20000, 0),
            (0x4004, 0x5000, 0x20000, 0),
            (0x4004, 0x28000, 0x4000, 1),
        ] {
            let mut cpu = Cpu::new(Model::M68030);
            cpu.pc = 0x4000;
            cpu.a[4] = data;
            cpu.a[5] = target;
            cpu.a[7] = sp;
            assert_eq!(region.enter(&mut cpu, bus, 0, 100).1, n);
        }
    });
}

/// The main RAM and the hash bank through the same instructions.
/// MOVE.L D0,(A2) / MOVE.L (A2,D4.L),D6 / unsupported.
pub(super) fn either_bank_with_an_index() {
    tournament(|region, bus| {
        for (addr, index, n) in [
            (0x20000, 0, 2),
            (0x8000_0000, 0, 2),
            (0x801f_fffc, 0, 2),
            (0x801f_fffc, 4, 1),
            (0x801f_fffe, 0, 0),
            (0x8020_0000, 0, 0),
        ] {
            let mut cpu = Cpu::new(Model::M68030);
            cpu.pc = 0x4008;
            cpu.a[2] = addr;
            cpu.d[0] = 0x1234_abcd;
            cpu.d[4] = index;
            assert_eq!(region.enter(&mut cpu, bus, 8, 100).1, n);
        }
    });
}
