//! Programs of random instructions, run alike by the interpreter and by QEMU. Each instruction is
//! followed by a store of its result, so that the first difference names it.
//!
//! The encodings are written here a second time, from the manual's tables and not from the
//! interpreter's decoder.

use femtochess_rv32_sim::{Backing, Cause, Code, Hart, Memory, Section, Segment};
use std::sync::Arc;

pub(crate) const CODE: u32 = 0x0010_0000;
pub(crate) const DATA: u32 = 0x0080_0000;
/// Read and written by the program's loads and stores, from its middle.
pub(crate) const DATA_BYTES: u32 = 0x1000;
pub(crate) const RESULTS: u32 = DATA + DATA_BYTES;

/// Registers the harness keeps for itself: the middle of the data, and the next result.
const MIDDLE: u32 = 30;
const NEXT: u32 = 31;
/// Counts the instructions that a jump did not skip.
const COUNT: u32 = 29;

const OPERANDS: [u32; 16] = [
    0,
    1,
    2,
    31,
    32,
    0x7f,
    0x80,
    0x7fff,
    0x8000,
    0xffff,
    0x0001_0000,
    0x1234_5678,
    0x7fff_ffff,
    0x8000_0000,
    0xffff_fffe,
    u32::MAX,
];

/// (funct7, funct3) of every register operation.
const REGISTER: [(u32, u32); 34] = [
    // RV32I
    (0x00, 0),
    (0x20, 0),
    (0x00, 1),
    (0x00, 2),
    (0x00, 3),
    (0x00, 4),
    (0x00, 5),
    (0x20, 5),
    (0x00, 6),
    (0x00, 7),
    // M
    (0x01, 0),
    (0x01, 1),
    (0x01, 2),
    (0x01, 3),
    (0x01, 4),
    (0x01, 5),
    (0x01, 6),
    (0x01, 7),
    // Zba
    (0x10, 2),
    (0x10, 4),
    (0x10, 6),
    // Zbb
    (0x20, 7),
    (0x20, 6),
    (0x20, 4),
    (0x05, 4),
    (0x05, 5),
    (0x05, 6),
    (0x05, 7),
    (0x30, 1),
    (0x30, 5),
    // Zbs
    (0x24, 1),
    (0x24, 5),
    (0x34, 1),
    (0x14, 1),
];

/// The immediate operations with a free immediate, and the shifts with their upper bits.
const IMMEDIATE: [u32; 6] = [0, 2, 3, 4, 6, 7];
const SHIFT: [(u32, u32); 8] = [
    (0x00, 1),
    (0x00, 5),
    (0x20, 5),
    (0x30, 5),
    (0x24, 1),
    (0x24, 5),
    (0x34, 1),
    (0x14, 1),
];
/// clz, ctz, cpop, sext.b, sext.h, orc.b, rev8 and zext.h, without their registers.
const ONE: [u32; 8] = [
    0x6000_1013,
    0x6010_1013,
    0x6020_1013,
    0x6040_1013,
    0x6050_1013,
    0x2870_5013,
    0x6980_5013,
    0x0800_4033,
];
/// Compressed forms that only compute: the fixed bits and the free ones.
const COMPRESSED: [(u16, u16); 15] = [
    (0x0000, 0x1ffc), // c.addi4spn
    (0x0001, 0x1ffc), // c.addi
    (0x4001, 0x1ffc), // c.li
    (0x6101, 0x107c), // c.addi16sp
    (0x6001, 0x1ffc), // c.lui
    (0x8001, 0x03fc), // c.srli
    (0x8401, 0x03fc), // c.srai
    (0x8801, 0x13fc), // c.andi
    (0x8c01, 0x039c), // c.sub
    (0x8c21, 0x039c), // c.xor
    (0x8c41, 0x039c), // c.or
    (0x8c61, 0x039c), // c.and
    (0x0002, 0x0ffc), // c.slli
    (0x8002, 0x0ffc), // c.mv
    (0x9002, 0x0ffc), // c.add
];

/// A sequence that depends only on its seed (SplitMix32).
pub(crate) struct Random(pub(crate) u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        let mut z = self.0;
        z = (z ^ z >> 16).wrapping_mul(0x21f0_aaad);
        z = (z ^ z >> 15).wrapping_mul(0x735a_2d97);
        z ^ z >> 15
    }

    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }
}

enum Encoded {
    Short(u16),
    Full(u32),
}

pub(crate) struct Program {
    halves: Vec<u16>,
    /// The instruction under test of each result.
    pub(crate) tested: Vec<u32>,
    random: Random,
}

fn immediate(funct3: u32, rd: u32, rs1: u32, value: u32) -> u32 {
    value << 20 | rs1 << 15 | funct3 << 12 | rd << 7 | 0x13
}

fn load(funct3: u32, rd: u32, rs1: u32, offset: u32) -> u32 {
    offset << 20 | rs1 << 15 | funct3 << 12 | rd << 7 | 0x03
}

fn store(funct3: u32, rs1: u32, rs2: u32, offset: u32) -> u32 {
    (offset >> 5) << 25 | rs2 << 20 | rs1 << 15 | funct3 << 12 | (offset & 31) << 7 | 0x23
}

fn branch(funct3: u32, rs1: u32, rs2: u32, offset: i32) -> u32 {
    let o = offset as u32;
    (o >> 12 & 1) << 31
        | (o >> 5 & 0x3f) << 25
        | rs2 << 20
        | rs1 << 15
        | funct3 << 12
        | (o >> 1 & 0xf) << 8
        | (o >> 11 & 1) << 7
        | 0x63
}

fn jump(rd: u32, offset: i32) -> u32 {
    let o = offset as u32;
    (o >> 20 & 1) << 31
        | (o >> 1 & 0x3ff) << 21
        | (o >> 11 & 1) << 20
        | (o >> 12 & 0xff) << 12
        | rd << 7
        | 0x6f
}

/// c.j, or c.jal with `funct3` 1.
fn short_jump(funct3: u32, offset: i32) -> u16 {
    let o = offset as u32;
    let bit = |from: u32, to: u32| (o >> from & 1) << to;
    (funct3 << 13
        | bit(11, 12)
        | bit(4, 11)
        | bit(9, 10)
        | bit(8, 9)
        | bit(10, 8)
        | bit(6, 7)
        | bit(7, 6)
        | (o >> 1 & 7) << 3
        | bit(5, 2)
        | 1) as u16
}

/// c.beqz (`funct3` 6) or c.bnez (7) on x(8 + `register`).
fn short_branch(funct3: u32, register: u32, offset: i32) -> u16 {
    let o = offset as u32;
    (funct3 << 13
        | (o >> 8 & 1) << 12
        | (o >> 3 & 3) << 10
        | register << 7
        | (o >> 6 & 3) << 5
        | (o >> 1 & 3) << 3
        | (o >> 5 & 1) << 2
        | 1) as u16
}

impl Program {
    /// `count` rounds of every kind of instruction.
    pub(crate) fn random(seed: u32, count: usize) -> Self {
        let mut program = Self {
            halves: Vec::new(),
            tested: Vec::new(),
            random: Random(seed),
        };
        program.constant(MIDDLE, DATA + DATA_BYTES / 2);
        program.constant(NEXT, RESULTS);
        for _ in 0..count {
            program.refresh();
            for _ in 0..4 {
                program.register();
                program.immediate();
                program.compressed();
            }
            program.one();
            program.upper();
            program.memory();
            program.short_memory();
            program.branch();
            program.jump_register();
        }
        for bit in 3..20 {
            program.far(bit);
        }
        program.finish();
        program
    }

    fn word(&mut self, word: u32) {
        self.halves.extend([word as u16, (word >> 16) as u16]);
    }

    fn constant(&mut self, rd: u32, value: u32) {
        let upper = value.wrapping_add(0x800) & !0xfff;
        self.word(upper | rd << 7 | 0x37);
        self.word(immediate(0, rd, rd, value));
    }

    /// Stores `rd`, which `tested` has written, as the next result.
    fn result(&mut self, tested: u32, rd: u32) {
        self.word(store(2, NEXT, rd, 0));
        self.word(immediate(0, NEXT, NEXT, 4));
        self.tested.push(tested);
    }

    /// New values in the registers, half of them at the edges.
    fn refresh(&mut self) {
        for rd in 1..=COUNT {
            let value = if self.random.below(2) == 0 {
                self.random.pick(&OPERANDS)
            } else {
                self.random.next()
            };
            self.constant(rd, value);
        }
    }

    fn any(&mut self) -> u32 {
        self.random.below(COUNT + 1)
    }

    fn register(&mut self) {
        let (funct7, funct3) = self.random.pick(&REGISTER);
        let (rd, rs1, rs2) = (self.any(), self.any(), self.any());
        let word = funct7 << 25 | rs2 << 20 | rs1 << 15 | funct3 << 12 | rd << 7 | 0x33;
        self.word(word);
        self.result(word, rd);
    }

    fn immediate(&mut self) {
        let (rd, rs1) = (self.any(), self.any());
        let word = if self.random.below(2) == 0 {
            let funct3 = self.random.pick(&IMMEDIATE);
            let value = self.random.next();
            immediate(funct3, rd, rs1, value)
        } else {
            let (upper, funct3) = self.random.pick(&SHIFT);
            immediate(funct3, rd, rs1, upper << 5 | self.random.below(32))
        };
        self.word(word);
        self.result(word, rd);
    }

    fn one(&mut self) {
        for form in ONE {
            let (rd, rs1) = (self.any(), self.any());
            let word = form | rs1 << 15 | rd << 7;
            self.word(word);
            self.result(word, rd);
        }
    }

    fn upper(&mut self) {
        for opcode in [0x37, 0x17] {
            let rd = self.any();
            let word = self.random.next() & !0xfff | rd << 7 | opcode;
            self.word(word);
            self.result(word, rd);
        }
    }

    fn compressed(&mut self) {
        let (fixed, free) = self.random.pick(&COMPRESSED);
        let half = fixed | self.random.next() as u16 & free;
        let full = u32::from(half >> 7 & 31);
        let second = u32::from(half >> 2 & 31);
        let dense = |at: u16| 8 + u32::from(half >> at & 7);
        let zero_immediate = half & 0x107c == 0;
        let rd = match fixed {
            0x0000 if half >> 5 == 0 => return, // reserved
            0x0000 => dense(2),
            0x6101 if zero_immediate => return, // reserved
            0x6101 => 2,
            0x6001 if zero_immediate || full == 2 => return, // reserved, c.addi16sp
            0x8002 | 0x9002 if second == 0 => return,        // jumps
            0x8002 => full,
            0x8001..=0x8c61 => dense(7),
            _ => full,
        };
        if rd >= MIDDLE {
            return;
        }
        self.halves.push(half);
        self.result(half.into(), rd);
    }

    fn memory(&mut self) {
        for (funct3, size) in [(0, 1), (1, 2), (2, 4)] {
            let offset = (self.random.next() & 0xfff & !(size - 1)) as i32 - 0x800;
            let source = self.any();
            let word = store(funct3, MIDDLE, source, offset as u32);
            self.word(word);
            // The whole word that the store is in.
            let rd = 1 + self.random.below(COUNT);
            self.word(load(2, rd, MIDDLE, (offset & !3) as u32));
            self.result(word, rd);
        }
        for (funct3, size) in [(0, 1), (1, 2), (2, 4), (4, 1), (5, 2)] {
            let offset = (self.random.next() & 0xfff & !(size - 1)) as i32 - 0x800;
            let rd = self.any();
            let word = load(funct3, rd, MIDDLE, offset as u32);
            self.word(word);
            self.result(word, rd);
        }
    }

    /// c.sw, c.lw, c.swsp and c.lwsp.
    fn short_memory(&mut self) {
        let (base, source) = (self.random.below(8), self.random.below(8));
        self.word(immediate(0, 8 + base, MIDDLE, 0));
        self.word(immediate(0, 2, MIDDLE, 0));
        let offset = self.random.next() & 0x7c;
        let field = |register: u32| {
            (offset >> 3 & 7) << 10
                | base << 7
                | (offset >> 2 & 1) << 6
                | (offset >> 6) << 5
                | register << 2
        };
        let sw = 0xc000 | field(source);
        self.halves.push(sw as u16);
        self.word(load(2, 1, MIDDLE, offset));
        self.result(sw, 1);
        let rd = self.random.below(8);
        let lw = 0x4000 | field(rd);
        self.halves.push(lw as u16);
        self.result(lw, 8 + rd);

        let offset = self.random.next() & 0xfc;
        let source = self.any();
        let swsp = 0xc002 | (offset >> 2 & 15) << 9 | (offset >> 6) << 7 | source << 2;
        self.halves.push(swsp as u16);
        self.word(load(2, 1, MIDDLE, offset));
        self.result(swsp, 1);
        let rd = 1 + self.random.below(COUNT);
        let lwsp = 0x4002
            | (offset >> 5 & 1) << 12
            | rd << 7
            | (offset >> 2 & 7) << 4
            | (offset >> 6) << 2;
        self.halves.push(lwsp as u16);
        self.result(lwsp, rd);
    }

    /// A branch over a few additions, whose sum tells whether it was taken and how far.
    fn branch(&mut self) {
        for funct3 in [0, 1, 4, 5, 6, 7] {
            let (rs1, rs2) = (self.any(), self.any());
            let rs2 = if self.random.below(4) == 0 { rs1 } else { rs2 };
            let skipped = self.random.below(4);
            let word = branch(funct3, rs1, rs2, 4 + 4 * skipped as i32);
            self.word(word);
            self.additions(skipped + 1);
            self.result(word, COUNT);
        }
        for funct3 in [6, 7] {
            let register = self.random.below(8);
            let half = short_branch(funct3, register, 6);
            self.halves.push(half);
            self.additions(2);
            self.result(half.into(), COUNT);
        }
    }

    fn additions(&mut self, count: u32) {
        for _ in 0..count {
            self.word(immediate(0, COUNT, COUNT, 1));
        }
    }

    /// auipc and jalr (or c.jr, c.jalr) over two additions; the link is a result too.
    fn jump_register(&mut self) {
        let link = 1 + self.random.below(28);
        let base = 1 + self.random.below(28);
        self.word(base << 7 | 0x17);
        // From the auipc: itself, the jump, one addition skipped.
        let word = 12 << 20 | base << 15 | link << 7 | 0x67;
        self.word(word);
        self.additions(2);
        self.result(word, link);
        self.result(word, COUNT);
        for half in [0x8002, 0x9002] {
            self.word(base << 7 | 0x17);
            self.word(immediate(0, base, base, 14));
            let half = half | base << 7;
            self.halves.push(half as u16);
            self.additions(2);
            self.result(half, 1);
            self.result(half, COUNT);
        }
    }

    /// Every jump and branch that can span 2^`bit` bytes, forward and back.
    fn far(&mut self, bit: u32) {
        let distance = 1 << bit;
        self.leap(distance, |offset| Encoded::Full(jump(0, offset)));
        if bit < 12 {
            self.leap(distance, |offset| Encoded::Full(branch(0, 0, 0, offset)));
        }
        if bit < 11 {
            self.leap(distance, |offset| Encoded::Short(short_jump(5, offset)));
            self.leap(distance, |offset| Encoded::Short(short_jump(1, offset)));
        }
        if bit < 8 {
            self.word(immediate(0, 9, 0, 0));
            self.leap(distance, |offset| {
                Encoded::Short(short_branch(6, 1, offset))
            });
        }
    }

    /// Two transfers under test, the first to an addition:
    ///
    /// ```text
    ///        j there
    /// land:  j end
    /// there: forward by `distance`, to `far`
    ///        (nothing)
    /// back:  backward by `distance`, to `land`
    /// far:   addi; j back
    /// end:
    /// ```
    fn leap(&mut self, distance: i32, encode: impl Fn(i32) -> Encoded) {
        self.word(jump(0, 8));
        self.word(jump(0, distance + 12));
        let forward = self.encoded(encode(distance));
        // Zero is no instruction: whoever lands here stops.
        let gap = distance as usize / 2 - 4;
        self.halves.resize(self.halves.len() + gap, 0);
        let backward = self.encoded(encode(-distance));
        self.additions(1);
        self.word(jump(0, -8));
        self.result(forward, COUNT);
        self.result(backward, COUNT);
    }

    /// In four bytes, whatever its size.
    fn encoded(&mut self, encoded: Encoded) -> u32 {
        match encoded {
            Encoded::Short(half) => {
                self.halves.extend([half, 1]); // c.nop
                half.into()
            }
            Encoded::Full(word) => {
                self.word(word);
                word
            }
        }
    }

    /// write(1, RESULTS, …), exit(0).
    fn finish(&mut self) {
        let length = self.tested.len() as u32 * 4;
        for (register, value) in [(17, 64), (10, 1), (11, RESULTS), (12, length)] {
            self.constant(register, value);
        }
        self.word(0x73);
        self.constant(17, 93);
        self.constant(10, 0);
        self.word(0x73);
    }

    pub(crate) fn code(&self) -> Vec<u8> {
        self.halves.iter().flat_map(|h| h.to_le_bytes()).collect()
    }

    /// The data, a pattern, and room for the results.
    pub(crate) fn data(&self) -> Vec<u8> {
        let mut random = Random(1);
        let mut data: Vec<u8> = (0..DATA_BYTES).map(|_| random.next() as u8).collect();
        data.resize(data.len() + self.tested.len() * 4, 0);
        data
    }

    /// The results according to the interpreter.
    pub(crate) fn interpret(&self) -> Vec<u32> {
        let words = self
            .code()
            .chunks(4)
            .map(|bytes| {
                let mut word = [0; 4];
                word[..bytes.len()].copy_from_slice(bytes);
                u32::from_le_bytes(word)
            })
            .collect();
        let code = Code::new(vec![Arc::new(Section::new(CODE, words))]);
        let mut data = self.data();
        let mut memory = Memory::new(vec![Segment {
            name: "data",
            base: DATA,
            backing: Backing::Writable(&mut data),
        }]);
        let mut hart = Hart::new(CODE);
        let trap = loop {
            if let Err(trap) = hart.step(&code, &mut memory) {
                break trap;
            }
        };
        assert_eq!((trap.word, trap.cause), (0x73, Cause::Unknown), "{trap}");
        drop(memory);
        data[DATA_BYTES as usize..]
            .as_chunks()
            .0
            .iter()
            .map(|bytes| u32::from_le_bytes(*bytes))
            .collect()
    }
}
