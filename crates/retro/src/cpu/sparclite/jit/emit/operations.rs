//! The instructions that go on to the next one.
use super::{
    BASE, Builder, CY, DATA, Emitter, FRAME, GLOBAL, LEFT, MEM, NZ, OV, PC, R, RAM, SideExits, T,
    TEXT, X, Y, jal, small,
};
use crate::cpu::sparclite::OSA_LOAD;

impl Builder {
    // Standard memory operations only. The RAM is stored as native u32
    // words. The low address bits select big-endian byte and halfword lanes.
    fn load(&mut self, d: u32, kind: u32, addr: u32, offset: u32) {
        let dst = self.destination(d, R);
        self.i(3 | kind << 12, dst, addr, offset);
        self.write(d, dst);
    }

    fn memory(&mut self, w: u32, op: u32, d: u32) -> Option<u32> {
        // OSA is synchronous: the host pins cannot change during a
        // slice. Preserve every RTS fall and any STB rise until poll.
        if (op == 16 || op == 20) && w & 0x7ffff == 0x80 {
            if op == 16 {
                self.i(0x2003, X, FRAME, 16);
                self.write(d, X);
                return Some(OSA_LOAD);
            }
            let value = self.read(d, X);
            self.i(0x2003, Y, FRAME, 20);
            self.i(0x2003, R, FRAME, 28);
            self.i(0x40007033, T, Y, value);
            self.i(0x7013, T, T, 512);
            self.i(0x5013, T, T, 8);
            self.add(R, R, T);
            self.i(0x40007033, T, value, Y);
            self.i(0x7013, T, T, 256);
            self.i(0x5013, T, T, 8);
            self.i(0x6033, R, R, T);
            self.store(R, FRAME, 28, 2);
            self.li(Y, 0x80000000);
            self.i(0x6033, Y, value, Y);
            self.store(Y, FRAME, 20, 2);
            self.i(0x5013, Y, value, 1);
            self.i(0x7013, Y, Y, 256);
            self.i(0x2003, T, FRAME, 24);
            self.skip(0, Y, T, 4);
            self.i(0x2003, R, FRAME, 16);
            self.i(0x7013, R, R, 255);
            self.i(0x6033, R, R, Y);
            self.store(R, FRAME, 16, 2);
            return Some(OSA_LOAD + 1);
        }
        if !matches!(op, 0..=7 | 9 | 10) {
            return None;
        }
        let pair = op & 3 == 3;
        if pair && d & 1 != 0 {
            return None;
        }
        let lane = match op & 3 {
            0 | 3 => 0,
            1 => 3,
            _ => 2,
        };
        let store = op & 4 != 0;
        let size = match op & 3 {
            0 | 3 => 2,
            1 => 0,
            _ => 1,
        };
        let kind = match op {
            0 | 3 => 2,
            1 => 4,
            2 => 5,
            9 => 0,
            _ => 1,
        };
        let cost = 2 + u32::from(store) + u32::from(pair);
        let window = match (w >> 14) & 31 {
            3 => small(w).map(|k| (GLOBAL, k)),
            6 if !pair && w & 0x3000 == 0x3000 => Some((DATA, (w & 4095).wrapping_sub(2048))),
            _ => None,
        };
        if let Some((base, k)) = window
            && k & (if pair { 7 } else { 3 - lane }) == 0
        {
            self.guard(1, base, 0);
            let off = k ^ lane;
            if store {
                let value = self.read(d, Y);
                self.store(value, base, off, size);
                if pair {
                    let v = self.read(d + 1, Y);
                    self.store(v, base, off.wrapping_add(4), 2);
                }
            } else {
                self.load(d, kind, base, off);
                if pair {
                    self.load(d + 1, 2, base, off.wrapping_add(4));
                }
            }
            return Some(cost);
        }
        let a = self.read((w >> 14) & 31, X);
        let addr = if w & 0x3fff == 0 || w & 0x3fff == 8192 {
            a
        } else {
            if let Some(k) = small(w) {
                self.imm(X, a, k);
            } else {
                let b = self.operand(w);
                self.add(X, a, b);
            }
            X
        };
        self.aligned_page(Y, addr, 20, if pair { 3 } else { size });
        // An indirect jump needs x31 for its target until its delay
        // slot has executed. Other memory guards use the resident tag.
        let tag = if self.in_jump {
            self.imm(Y, Y, (RAM >> 20).wrapping_neg());
            0
        } else {
            PC
        };
        let mut rom_path = None;
        if op == 3 {
            let ram_path = self.code.len();
            self.emit(0);
            self.aligned_page(Y, addr, 18, 3);
            self.guard(0, Y, 0);
            self.i(0x2003, Y, FRAME, 48);
            self.add(X, addr, Y);
            self.imm(LEFT, LEFT, (-2i32) as u32);
            rom_path = Some(self.code.len());
            self.emit(0);
            self.patch(ram_path, 0, Y, tag);
        } else {
            self.guard(0, Y, tag);
        }
        if store {
            // The copied program fits a single aligned 64 KiB page.
            // Writes to its unused tail also go through the checked bus.
            const {
                assert!(BASE & 0xffff == 0 && TEXT <= 0x10000);
            }
            self.i(0x5013, Y, addr, 16);
            self.imm(Y, Y, (BASE >> 16).wrapping_neg());
            self.guard(1, Y, 0);
        }
        if lane != 0 {
            self.i(0x4013, X, addr, lane);
            self.add(X, X, MEM);
        } else {
            self.add(X, addr, MEM);
        }
        if let Some(at) = rom_path {
            self.code[at] = jal((self.code.len() - at) as i32 * 4);
        }
        if store {
            let value = self.read(d, Y);
            self.store(value, X, 0, size);
            if pair {
                let v = self.read(d + 1, Y);
                self.store(v, X, 4, 2);
            }
            Some(if pair { 4 } else { 3 })
        } else {
            self.load(d, kind, X, 0);
            if pair {
                self.load(d + 1, 2, X, 4);
            }
            Some(if pair { 3 } else { 2 })
        }
    }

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
                return Some(1);
            }
            3 => return self.memory(w, op, d),
            2 if op == 60 || op == 61 => {
                let a = self.read(w >> 14 & 31, X);
                let b = self.operand(w);
                self.add(R, a, b);
                self.i(0x2003, X, FRAME, 32);
                self.imm(Y, X, if op == 60 { u32::MAX } else { 1 });
                self.i(0x7013, Y, Y, 7);
                self.i(0x2003, T, FRAME, 36);
                self.i(0x5033, T, T, Y);
                self.i(0x7013, T, T, 1);
                self.guard(0, T, 0);
                self.store(OV, FRAME, 4, 2);
                // JAL writes the actual return PC after RV32C relaxation.
                self.emit(jal((self.rotate as i32 - self.code.len() as i32) * 4) | T << 7);
                self.write(d, R);
                return Some(1);
            }
            2 if matches!(op, 10 | 11 | 26 | 27 | 40 | 44 | 48) => {
                let a = self.read(w >> 14 & 31, X);
                let b = self.operand(w);
                match op {
                    40 => self.i(0x2003, R, FRAME, 52), // RDY
                    48 => {
                        self.i(0x4033, R, a, b);
                        self.store(R, FRAME, 52, 2);
                        return Some(1);
                    }
                    44 => {
                        // SCAN returns 63 if no bit differs.
                        self.i(0x40005013, R, b, 1);
                        self.i(0x4033, R, R, a);
                        self.i(0x1013, R, R, 0x600);
                        self.i(0x3013, T, R, 32);
                        self.skip(1, T, 0, 1);
                        self.li(R, 63);
                    }
                    _ => {
                        // MUL[SU] writes the high half to Y. Account for
                        // the multiplier width before overwriting either input.
                        self.i(0x5013, T, b, 8);
                        self.i(0x3033, T, 0, T);
                        self.sub(LEFT, LEFT, T);
                        self.i(0x5013, T, b, 16);
                        self.i(0x3033, T, 0, T);
                        self.sub(LEFT, LEFT, T);
                        self.sub(LEFT, LEFT, T);
                        self.i(if op & 1 != 0 { 0x02001033 } else { 0x02003033 }, T, a, b);
                        self.store(T, FRAME, 52, 2);
                        self.i(0x02000033, R, a, b);
                        if op & 16 != 0 {
                            self.mov(NZ, R);
                            self.mov(OV, 0);
                            self.mov(CY, 0);
                        }
                        self.write(d, R);
                        return Some(2);
                    }
                }
                self.write(d, R);
                return Some(1);
            }
            2 if matches!(op,0..=8|12|16..=23|37..=39) => (),
            _ => return None,
        }
        let a = self.read(w >> 14 & 31, X);
        if matches!(op, 37..=39) && w & 8192 != 0 {
            let code = match op {
                37 => 0x1013,
                38 => 0x5013,
                _ => 0x40005013,
            };
            let dst = self.destination(d, R);
            self.i(code, dst, a, w & 31);
            self.write(d, dst);
            return Some(1);
        }
        if op == 4
            && let Some(k) = small(w)
            && k != (-2048i32) as u32
        {
            let dst = self.destination(d, R);
            self.imm(dst, a, k.wrapping_neg());
            self.write(d, dst);
            return Some(1);
        }
        if matches!(op, 2 | 18) && a == 0 && w & 8192 == 0 {
            let value = self.read(w & 31, Y);
            if op == 18 {
                self.mov(NZ, value);
                self.mov(CY, 0);
                self.mov(OV, 0);
            }
            self.write(d, value);
            return Some(1);
        }
        // SUBcc immediate. Only the sign bit of OV is live. For a
        // positive subtrahend overflow means negative input and positive
        // result, and vice versa for a negative subtrahend.
        if op == 20
            && let Some(k) = small(w)
            && k != (-2048i32) as u32
        {
            self.imm(NZ, a, k.wrapping_neg());
            self.i(0x3013, CY, a, k);
            if k as i32 >= 0 {
                self.i(0x40007033, OV, a, NZ);
            } else {
                self.i(0x40007033, OV, NZ, a);
            }
            self.write(d, NZ);
            return Some(1);
        }
        if op == 18 && w & 0x3fff == 0 {
            self.mov(NZ, a);
            self.mov(CY, 0);
            self.mov(OV, 0);
            self.write(d, a);
            return Some(1);
        }
        if let Some(k) = small(w)
            && matches!(op,0..=3|17..=19)
        {
            let r = self.destination(d, if op & 16 != 0 { NZ } else { R });
            let code = match op & 3 {
                0 => 0x13,
                1 => 0x7013,
                2 => 0x6013,
                _ => 0x4013,
            };
            self.i(code, r, a, k);
            if op & 16 != 0 {
                self.mov(NZ, r);
                self.mov(OV, 0);
                self.mov(CY, 0);
            }
            self.write(d, r);
            return Some(1);
        }
        let b = self.operand(w);
        // ADDcc/SUBcc still need both inputs for overflow and carry,
        // even when one of them aliases the output. NZ is independent.
        let dst = if matches!(op, 16 | 20) {
            NZ
        } else {
            self.destination(d, if op & 16 != 0 { NZ } else { R })
        };
        match op & 15 {
            0 | 8 => {
                self.add(dst, a, b);
                if op == 8 {
                    self.add(dst, dst, CY)
                }
            }
            1 => self.i(0x7033, dst, a, b),
            2 => self.i(0x6033, dst, a, b),
            3 => self.i(0x4033, dst, a, b),
            4 | 12 => {
                self.sub(dst, a, b);
                if op == 12 {
                    self.sub(dst, dst, CY)
                }
            }
            5 if op == 37 => self.i(0x1033, dst, a, b),
            6 if op == 38 => self.i(0x5033, dst, a, b),
            7 if op == 39 => self.i(0x40005033, dst, a, b),
            5 => self.i(0x40007033, dst, a, b),
            6 => self.i(0x40006033, dst, a, b),
            _ => self.i(0x40004033, dst, a, b),
        }
        if op & 16 != 0 {
            self.mov(NZ, dst);
            if op == 16 || op == 20 {
                self.i(0x4033, T, a, b);
                self.i(0x4033, OV, a, dst);
                if op == 16 {
                    self.i(0x40007033, OV, OV, T);
                    self.i(0x3033, CY, dst, a);
                } else {
                    self.i(0x7033, OV, OV, T);
                    self.i(0x3033, CY, a, b);
                }
            } else {
                self.mov(CY, 0);
                self.mov(OV, 0);
            }
        }
        self.write(d, dst);
        Some(1)
    }
}
