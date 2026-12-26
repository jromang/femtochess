//! The instructions that go on to the next one.
use super::{
    BASE, Builder, CY, DATA, Emitter, FRAME, GLOBAL, LEFT, MEM, NZ, OV, PC, R, RAM, Reg, SideExits,
    T, TEXT, Test, X, Y, ZERO, immediate, small, small_negated,
};
use crate::cpu::sparclite::OSA_LOAD;
use femtochess_rv32::{Alu, AluImm, Extent, Load, Page, Shift, Store};

impl Builder {
    // Standard memory operations only. The RAM is stored as native u32
    // words. The low address bits select big-endian byte and halfword lanes.
    fn load(&mut self, d: u32, width: Load, addr: Reg, offset: i32) {
        let dst = self.destination(d, R);
        self.op_load(width, dst, addr, offset);
        self.write(d, dst);
    }

    fn memory(&mut self, w: u32, op: u32, d: u32) -> Option<u32> {
        if (op == 16 || op == 20) && w & 0x7ffff == 0x80 {
            return Some(self.pins(op == 20, d));
        }
        let access = Access::decode(op, d)?;
        let window = match (w >> 14) & 31 {
            3 => small(w).map(|k| (GLOBAL, k)),
            6 if !access.pair && w & 0x3000 == 0x3000 => Some((DATA, immediate(w) + 2048)),
            _ => None,
        };
        if let Some((base, k)) = window
            && k & ((1 << access.align) - 1) == 0
        {
            self.guard(Test::Ne, base, ZERO);
            self.access(access, d, base, k ^ access.lane);
            return Some(2 + u32::from(access.store) + u32::from(access.pair));
        }
        let a = self.read((w >> 14) & 31, X);
        let addr = if w & 0x3fff == 0 || w & 0x3fff == 8192 {
            a
        } else {
            if let Some(k) = small(w) {
                self.addi(X, a, k);
            } else {
                let b = self.operand(w);
                self.add(X, a, b);
            }
            X
        };
        self.checked_access(access, d, addr);
        Some(match (access.store, access.pair) {
            (true, true) => 4,
            (true, false) | (false, true) => 3,
            (false, false) => 2,
        })
    }

    // OSA is synchronous: the host pins cannot change during a
    // slice. Preserve every RTS fall and any STB rise until poll.
    fn pins(&mut self, store: bool, d: u32) -> u32 {
        if !store {
            self.lw(X, FRAME, 16);
            self.write(d, X);
            return OSA_LOAD;
        }
        let value = self.read(d, X);
        self.lw(Y, FRAME, 20);
        self.lw(R, FRAME, 28);
        self.andn(T, Y, value);
        self.andi(T, T, 512);
        self.srli(T, T, 8);
        self.add(R, R, T);
        self.andn(T, value, Y);
        self.andi(T, T, 256);
        self.srli(T, T, 8);
        self.or(R, R, T);
        self.sw(R, FRAME, 28);
        self.li(Y, 0x8000_0000u32);
        self.or(Y, value, Y);
        self.sw(Y, FRAME, 20);
        self.srli(Y, value, 1);
        self.andi(Y, Y, 256);
        self.lw(T, FRAME, 24);
        self.skip(Test::Eq, Y, T, 4);
        self.lw(R, FRAME, 16);
        self.andi(R, R, 255);
        self.or(R, R, Y);
        self.sw(R, FRAME, 16);
        OSA_LOAD + 1
    }

    /// The access itself, `offset` after a pointer that was checked.
    fn access(&mut self, access: Access, d: u32, base: Reg, offset: i32) {
        if access.store {
            let value = self.read(d, Y);
            self.op_store(access.size, value, base, offset);
            if access.pair {
                let v = self.read(d + 1, Y);
                self.sw(v, base, offset + 4);
            }
        } else {
            self.load(d, access.width, base, offset);
            if access.pair {
                self.load(d + 1, Load::Lw, base, offset + 4);
            }
        }
    }

    /// An access to the RAM, or to the ROM too for a pair of words that is read.
    fn checked_access(&mut self, access: Access, d: u32, addr: Reg) {
        let align = access.align;
        // An indirect jump needs x31 for its target until its delay
        // slot has executed. Other memory guards use the resident tag.
        let page = if self.in_jump {
            Page::Number(RAM >> 20)
        } else {
            Page::Held(PC)
        };
        let mut rom_path = None;
        if access.pair && !access.store {
            self.aligned_page(Y, addr, 20, align);
            let tag = self.page_tag(Y, page);
            let ram_path = self.code.hole();
            let in_rom = Extent::Page {
                shift: 18,
                align,
                page: Page::Number(0),
                scratch: Y,
            };
            self.mem_guard(addr, in_rom, self.retry());
            self.lw(Y, FRAME, 48);
            self.add(X, addr, Y);
            self.addi(LEFT, LEFT, -2);
            rom_path = Some(self.code.hole());
            self.code.branch_here(ram_path, Test::Eq, Y, tag);
        } else {
            let in_ram = Extent::Page {
                shift: 20,
                align,
                page,
                scratch: Y,
            };
            self.mem_guard(addr, in_ram, self.retry());
        }
        if access.store {
            // The copied program fits a single aligned 64 KiB page.
            // Writes to its unused tail also go through the checked bus.
            const {
                assert!(BASE & 0xffff == 0 && TEXT <= 0x10000);
            }
            let outside = Extent::Outside {
                shift: 16,
                first: BASE >> 16,
                count: 1,
                scratch: Y,
            };
            self.mem_guard(addr, outside, self.retry());
        }
        if access.lane != 0 {
            self.xori(X, addr, access.lane);
            self.add(X, X, MEM);
        } else {
            self.add(X, addr, MEM);
        }
        if let Some(at) = rom_path {
            self.code.jump_here(at);
        }
        self.access(access, d, X, 0);
    }

    /// An instruction that goes on to the next one. Returns its clocks.
    pub(super) fn simple(&mut self, w: u32) -> Option<u32> {
        let d = w >> 25 & 31;
        let op = w >> 19 & 63;
        match w >> 30 {
            0 if w >> 22 & 7 == 4 => {
                if d != 0 {
                    let dst = self.destination(d, R);
                    self.li(dst, w << 10);
                    self.write(d, dst);
                }
                Some(1)
            }
            3 => self.memory(w, op, d),
            2 => match op {
                60 | 61 => {
                    self.rotate_window(w, d);
                    Some(1)
                }
                10 | 11 | 26 | 27 => {
                    self.product(w, d);
                    Some(2)
                }
                40 | 44 | 48 => {
                    self.special(w, d);
                    Some(1)
                }
                0..=8 | 12 | 16..=23 | 37..=39 => {
                    let a = self.read(w >> 14 & 31, X);
                    if !self.immediate_sum(w, a, d) {
                        self.sum(w, a, d);
                    }
                    Some(1)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// SAVE and RESTORE.
    fn rotate_window(&mut self, w: u32, d: u32) {
        let a = self.read(w >> 14 & 31, X);
        let b = self.operand(w);
        self.add(R, a, b);
        self.lw(X, FRAME, 32);
        self.addi(Y, X, if w >> 19 & 63 == 60 { -1 } else { 1 });
        self.andi(Y, Y, 7);
        self.lw(T, FRAME, 36);
        self.srl(T, T, Y);
        self.andi(T, T, 1);
        self.guard(Test::Eq, T, ZERO);
        self.sw(OV, FRAME, 4);
        // JAL writes the actual return PC after RV32C relaxation.
        self.jump_and_link(T, self.rotate);
        self.write(d, R);
    }

    /// RDY, WRY and SCAN.
    fn special(&mut self, w: u32, d: u32) {
        let a = self.read(w >> 14 & 31, X);
        let b = self.operand(w);
        match w >> 19 & 63 {
            40 => self.lw(R, FRAME, 52),
            48 => {
                self.xor(R, a, b);
                self.sw(R, FRAME, 52);
                return;
            }
            _ => {
                // SCAN returns 63 if no bit differs.
                self.srai(R, b, 1);
                self.xor(R, R, a);
                self.clz(R, R);
                self.sltiu(T, R, 32);
                self.skip(Test::Ne, T, ZERO, 1);
                self.li(R, 63);
            }
        }
        self.write(d, R);
    }

    // MUL[SU] writes the high half to Y. Account for
    // the multiplier width before overwriting either input.
    fn product(&mut self, w: u32, d: u32) {
        let op = w >> 19 & 63;
        let a = self.read(w >> 14 & 31, X);
        let b = self.operand(w);
        self.srli(T, b, 8);
        self.snez(T, T);
        self.sub(LEFT, LEFT, T);
        self.srli(T, b, 16);
        self.snez(T, T);
        self.sub(LEFT, LEFT, T);
        self.sub(LEFT, LEFT, T);
        self.op(if op & 1 != 0 { Alu::Mulh } else { Alu::Mulhu }, T, a, b);
        self.sw(T, FRAME, 52);
        self.mul(R, a, b);
        if op & 16 != 0 {
            self.mov(NZ, R);
            self.mov(OV, ZERO);
            self.mov(CY, ZERO);
        }
        self.write(d, R);
    }

    /// The forms that take fewer instructions than two operands in registers.
    /// Whether this is one, and it is written.
    fn immediate_sum(&mut self, w: u32, a: Reg, d: u32) -> bool {
        let op = w >> 19 & 63;
        let result = match op {
            37..=39 if w & 8192 != 0 => {
                let shift = match op {
                    37 => Shift::Slli,
                    38 => Shift::Srli,
                    _ => Shift::Srai,
                };
                let dst = self.destination(d, R);
                self.op_shift(shift, dst, a, w & 31);
                dst
            }
            4 if let Some(k) = small_negated(w) => {
                let dst = self.destination(d, R);
                self.addi(dst, a, -k);
                dst
            }
            2 | 18 if a == ZERO && w & 8192 == 0 => {
                let value = self.read(w & 31, Y);
                if op == 18 {
                    self.mov(NZ, value);
                    self.mov(CY, ZERO);
                    self.mov(OV, ZERO);
                }
                value
            }
            // SUBcc immediate. Only the sign bit of OV is live. For a
            // positive subtrahend overflow means negative input and positive
            // result, and vice versa for a negative subtrahend.
            20 if let Some(k) = small_negated(w) => {
                self.addi(NZ, a, -k);
                self.sltiu(CY, a, k);
                if k >= 0 {
                    self.andn(OV, a, NZ);
                } else {
                    self.andn(OV, NZ, a);
                }
                NZ
            }
            18 if w & 0x3fff == 0 => {
                self.mov(NZ, a);
                self.mov(CY, ZERO);
                self.mov(OV, ZERO);
                a
            }
            0..=3 | 17..=19 if let Some(k) = small(w) => {
                let r = self.destination(d, if op & 16 != 0 { NZ } else { R });
                let operation = match op & 3 {
                    0 => AluImm::Addi,
                    1 => AluImm::Andi,
                    2 => AluImm::Ori,
                    _ => AluImm::Xori,
                };
                self.op_imm(operation, r, a, k);
                if op & 16 != 0 {
                    self.mov(NZ, r);
                    self.mov(OV, ZERO);
                    self.mov(CY, ZERO);
                }
                r
            }
            _ => return false,
        };
        self.write(d, result);
        true
    }

    fn sum(&mut self, w: u32, a: Reg, d: u32) {
        let op = w >> 19 & 63;
        let b = self.operand(w);
        // ADDcc/SUBcc still need both inputs for overflow and carry,
        // even when one of them aliases the output. NZ is independent.
        let dst = if matches!(op, 16 | 20) {
            NZ
        } else {
            self.destination(d, if op & 16 != 0 { NZ } else { R })
        };
        let operation = match op {
            37 => Alu::Sll,
            38 => Alu::Srl,
            39 => Alu::Sra,
            _ => match op & 15 {
                0 | 8 => Alu::Add,
                1 => Alu::And,
                2 => Alu::Or,
                3 => Alu::Xor,
                4 | 12 => Alu::Sub,
                5 => Alu::Andn,
                6 => Alu::Orn,
                _ => Alu::Xnor,
            },
        };
        self.op(operation, dst, a, b);
        if op == 8 || op == 12 {
            self.op(operation, dst, dst, CY);
        }
        if op & 16 != 0 {
            self.mov(NZ, dst);
            if op == 16 || op == 20 {
                self.xor(T, a, b);
                self.xor(OV, a, dst);
                if op == 16 {
                    self.andn(OV, OV, T);
                    self.sltu(CY, dst, a);
                } else {
                    self.and(OV, OV, T);
                    self.sltu(CY, a, b);
                }
            } else {
                self.mov(CY, ZERO);
                self.mov(OV, ZERO);
            }
        }
        self.write(d, dst);
    }
}

/// A load or a store.
#[derive(Clone, Copy)]
struct Access {
    store: bool,
    /// Two registers at once.
    pair: bool,
    size: Store,
    width: Load,
    align: u32,
    /// What finds a byte or a half of a big-endian word in the native one.
    lane: i32,
}

impl Access {
    fn decode(op: u32, d: u32) -> Option<Self> {
        if !matches!(op, 0..=7 | 9 | 10) {
            return None;
        }
        let pair = op & 3 == 3;
        if pair && d & 1 != 0 {
            return None;
        }
        let (size, align, lane) = match op & 3 {
            0 => (Store::Sw, 2, 0),
            3 => (Store::Sw, 3, 0),
            1 => (Store::Sb, 0, 3),
            _ => (Store::Sh, 1, 2),
        };
        let width = match op {
            0 | 3 => Load::Lw,
            1 => Load::Lbu,
            2 => Load::Lhu,
            9 => Load::Lb,
            _ => Load::Lh,
        };
        Some(Self {
            store: op & 4 != 0,
            pair,
            size,
            width,
            align,
            lane,
        })
    }
}
