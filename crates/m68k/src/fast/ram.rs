//! Compact dispatch for branches within zero-wait RAM. Reuse the decode
//! table and flag operations of the ordinary CPU. Load each opcode afresh
//! so even a store to the next instruction takes effect immediately.

use super::{BYTE, Cpu, DECODE, H, LONG, WORD};

#[inline(always)]
fn read<const N: usize>(ram: &[u8], off: u32) -> Option<[u8; N]> {
    ram.get(off as usize..)?.first_chunk().copied()
}

#[inline(always)]
fn write<const N: usize>(ram: &mut [u8], off: u32, data: [u8; N]) -> Option<()> {
    *ram.get_mut(off as usize..)?.first_chunk_mut()? = data;
    Some(())
}

impl Cpu {
    /// Lower MOVE.W (As)+,Dn / MOVEA.L Dn,At / MOVE.W (As)+,(At)
    /// inside a DBRA. The caller handles the branch, count and clocks.
    /// Guard each indirect store before committing that iteration.
    pub fn scatter_words(
        &mut self,
        ram: &mut [u8],
        base: u32,
        entry: u32,
        [load, mova, store]: [u16; 3],
        counter: usize,
        limit: u32,
    ) -> u32 {
        let source = (load & 7) as usize;
        let temp = (load >> 9 & 7) as usize;
        let target = (mova >> 9 & 7) as usize;
        if load & 0xf1f8 != 0x3018
            || mova & 0xf1ff != (0x2040 | temp as u16)
            || store != (0x3098 | ((target as u16) << 9) | source as u16)
            || source == target
            || temp == counter
            || self.a[source] & 1 != 0
        {
            return 0;
        }
        let mut done = 0;
        let high = self.d[temp] & 0xffff0000;
        let mut from = self.a[source];
        let mut last = 0;
        let mut dest = 0;
        while done < limit {
            let Some([a, b, x, y]) = read(ram, from.wrapping_sub(base)) else {
                break;
            };
            let addr = high | u32::from(u16::from_be_bytes([a, b]));
            if addr & 1 != 0
                || addr.wrapping_sub(entry) < 10
                || write(ram, addr.wrapping_sub(base), [x, y]).is_none()
            {
                break;
            }
            from = from.wrapping_add(4);
            dest = addr;
            last = u32::from(u16::from_be_bytes([x, y]));
            done += 1;
        }
        if done != 0 {
            self.d[temp] = dest;
            self.a[target] = dest;
            self.a[source] = from;
            self.nz::<WORD>(last);
        }
        done
    }

    /// Run code from zero-wait RAM with operands in that bank or ROM.
    /// The caller guarantees a flat bus, validated address range and a
    /// constant IRQ level up to the deadline. Return clocks and steps.
    #[inline(never)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub fn run_ram(
        &mut self,
        ram: &mut [u8],
        base: u32,
        rom: &[u8],
        rom_wait: u32,
        budget: u32,
    ) -> (u32, u32) {
        if self.timing
            || !self.model.at_least_020()
            || !self.can_batch(self.ipl)
            || self.stopped
            || self.halted
            || self.sr & 0xc000 != 0
            || self.pc & 1 != 0
        {
            return (0, 0);
        }
        let mut pc = self.pc.wrapping_sub(base);
        let mut steps = 0;
        let mut clocks = 0;
        // Reserve space for the largest instruction. The regular CPU
        // handles the last few cycles and any unsupported instruction.
        while budget - clocks >= 12 {
            let Some(bytes) = read(ram, pc) else { break };
            let op = u32::from(u16::from_be_bytes(bytes));
            let h = DECODE[op as usize];
            let r = (op & 7) as usize;
            let d = ((op >> 9) & 7) as usize;
            let mut next = pc.wrapping_add(2);
            let mut cost = 4;
            match h {
                H::ShortBranch => {
                    if self.cond(op >> 8) {
                        next = next.wrapping_add_signed(i32::from(op as i8));
                    }
                }
                H::Dbra => {
                    let Some(ext) = read(ram, next) else { break };
                    if ext[1] & 1 != 0 {
                        break;
                    }
                    let n = (self.d[r] as u16).wrapping_sub(1);
                    self.d[r] = self.d[r] & !65535 | u32::from(n);
                    next = if n == 65535 {
                        next + 2
                    } else {
                        next.wrapping_add_signed(i32::from(i16::from_be_bytes(ext)))
                    };
                    cost = 8;
                    // The backedge proves this DBRA has at least one more
                    // iteration. Fetch the body again after any earlier store.
                    if n != 65535
                        && ext == [0xff, 0xf8]
                        && budget - clocks >= 40
                        && let Some([a, b, c, d, e, f]) = read(ram, next)
                    {
                        let body = [
                            u16::from_be_bytes([a, b]),
                            u16::from_be_bytes([c, d]),
                            u16::from_be_bytes([e, f]),
                        ];
                        let limit = (u32::from(n) + 1).min((budget - clocks - 8) / 32);
                        let done =
                            self.scatter_words(ram, base, base.wrapping_add(next), body, r, limit);
                        let left = n.wrapping_sub(done as u16);
                        self.d[r] = self.d[r] & !65535 | u32::from(left);
                        if left == 65535 {
                            next = pc + 4;
                        }
                        cost += done * 32;
                        steps += done * 4;
                    }
                }
                H::ShiftW => self.f_shift::<WORD>(op),
                H::CmpW if op & 0x1ff == 0x7c => {
                    let Some(b) = read(ram, next) else {
                        break;
                    };
                    self.sub_flags::<WORD, false>(u32::from(u16::from_be_bytes(b)), self.d[d]);
                    cost = 8;
                    next += 2;
                }
                H::AddqB if op & 0x38 == 0 => {
                    let q = ((op >> 9).wrapping_sub(1) & 7) + 1;
                    let v = if op & 0x100 == 0 {
                        self.add_flags::<BYTE>(q, self.d[r])
                    } else {
                        self.sub_flags::<BYTE, true>(q, self.d[r])
                    };
                    self.d[r] = self.d[r] & !255 | v;
                }
                H::AddqA => {
                    let q = ((op >> 9).wrapping_sub(1) & 7) + 1;
                    self.a[r] = if op & 0x100 == 0 {
                        self.a[r].wrapping_add(q)
                    } else {
                        self.a[r].wrapping_sub(q)
                    };
                }
                H::MoveAddressD => self.a[d] = self.d[r],
                H::MoveAddressA => self.a[d] = self.a[r],
                H::Moveq => {
                    self.d[d] = i32::from(op as i8) as u32;
                    self.nz::<LONG>(self.d[d]);
                }
                H::MoveLongA => {
                    self.d[d] = self.a[r];
                    self.nz::<LONG>(self.d[d]);
                }
                H::CmpLongD => {
                    self.sub_flags::<LONG, false>(self.d[r], self.d[d]);
                    // Fuse an adjacent conditional branch without losing the
                    // original compare flags on either successor.
                    if let Some([cc @ 0x62..=0x6f, disp]) = read(ram, next)
                        && disp != 0
                        && disp & 1 == 0
                    {
                        next += 2;
                        if self.cond(u32::from(cc)) {
                            next = next.wrapping_add_signed(i32::from(disp as i8));
                        }
                        cost += 4;
                        steps += 1;
                    }
                }
                H::XorLongD => {
                    self.d[r] ^= self.d[d];
                    self.nz::<LONG>(self.d[r]);
                }
                H::TestByteD => self.nz::<BYTE>(self.d[r]),
                H::TstW if op & 63 < 8 => self.nz::<WORD>(self.d[r]),
                H::LslByteImm => self.f_shift::<BYTE>((op & 0xe07) | 0xe108),
                H::AddByteD => {
                    let v = self.add_flags::<BYTE>(self.d[r], self.d[d]);
                    self.d[d] = self.d[d] & !255 | v;
                }
                H::AddWordD => {
                    let v = self.add_flags::<WORD>(self.d[r], self.d[d]);
                    self.d[d] = self.d[d] & !65535 | v;
                }
                H::QuickWordD => {
                    let v = self.add_flags::<WORD>(((op >> 9).wrapping_sub(1) & 7) + 1, self.d[r]);
                    self.d[r] = self.d[r] & !65535 | v;
                }
                H::MoveWordD | H::OrW if op & 0x138 == 0 => {
                    let v = if h == H::MoveWordD {
                        self.d[r]
                    } else {
                        self.d[r] | self.d[d]
                    };
                    self.d[d] = self.d[d] & !65535 | v & 65535;
                    self.nz::<WORD>(v);
                }
                H::MoveByteD | H::LoadByte => {
                    let v = if h == H::MoveByteD {
                        self.d[r] & 255
                    } else {
                        cost = 8;
                        if let Some(&v) = ram.get(self.a[r].wrapping_sub(base) as usize) {
                            u32::from(v)
                        } else if let Some(&v) = rom.get(self.a[r] as usize) {
                            cost += rom_wait;
                            if cost > budget - clocks {
                                break;
                            }
                            u32::from(v)
                        } else {
                            break;
                        }
                    };
                    self.d[d] = self.d[d] & !255 | v;
                    self.nz::<BYTE>(v);
                }
                H::LoadWord | H::LoadWordPost | H::PopWordToMem => {
                    cost = if h == H::PopWordToMem { 12 } else { 8 };
                    let b = if let Some(b) = read(ram, self.a[r].wrapping_sub(base)) {
                        b
                    } else if let Some(b) = read(rom, self.a[r]) {
                        cost += rom_wait * (1 + (self.a[r] & 1));
                        if cost > budget - clocks {
                            break;
                        }
                        b
                    } else {
                        break;
                    };
                    let v = u32::from(u16::from_be_bytes(b));
                    if h == H::PopWordToMem {
                        if d == r || write(ram, self.a[d].wrapping_sub(base), b).is_none() {
                            break;
                        }
                    } else {
                        self.d[d] = self.d[d] & !65535 | v;
                    }
                    if h != H::LoadWord {
                        self.a[r] = self.a[r].wrapping_add(2);
                    }
                    self.nz::<WORD>(v);
                }
                H::PushWordD | H::PushWordA | H::StoreWord | H::ClearWord => {
                    let (a, v, push) = match h {
                        H::PushWordD => (d, self.d[r], true),
                        H::PushWordA => (d, self.a[r], true),
                        H::StoreWord => (d, self.d[r], false),
                        _ => (r, 0, false),
                    };
                    let at = self.a[a].wrapping_sub(if push { 2 } else { 0 });
                    if write(ram, at.wrapping_sub(base), (v as u16).to_be_bytes()).is_none() {
                        break;
                    }
                    self.a[a] = at;
                    self.nz::<WORD>(v);
                    cost = 8;
                }
                H::MoveL if op & 0xf1f8 == 0x2100 => {
                    let at = self.a[d].wrapping_sub(4);
                    if write(ram, at.wrapping_sub(base), self.d[r].to_be_bytes()).is_none() {
                        break;
                    }
                    self.a[d] = at;
                    self.nz::<LONG>(self.d[r]);
                    cost = 8;
                }
                H::LoadLongIndex | H::LoadLongPost => {
                    let mut at = self.a[r];
                    if h == H::LoadLongIndex {
                        let Some(b) = read(ram, next) else { break };
                        let ext = u16::from_be_bytes(b);
                        if ext & 0x8f00 != 0 {
                            break;
                        }
                        at = at.wrapping_add_signed(
                            i32::from(self.d[(ext >> 12) as usize] as i16) + i32::from(ext as i8),
                        );
                        next += 2;
                        cost = 12;
                    } else {
                        cost = 8;
                    }
                    let Some(b) = read(ram, at.wrapping_sub(base)) else {
                        break;
                    };
                    if h == H::LoadLongPost {
                        self.a[r] = at.wrapping_add(4);
                    }
                    self.d[d] = u32::from_be_bytes(b);
                    if budget - clocks >= cost + 4
                        && let Some(bytes) = read(ram, next)
                        && let xor = u16::from_be_bytes(bytes)
                        && xor & 0xfff8 == (0xb180 | ((d as u16) << 9))
                    {
                        let dest = (xor & 7) as usize;
                        self.d[dest] ^= self.d[d];
                        self.nz::<LONG>(self.d[dest]);
                        next += 2;
                        cost += 4;
                        steps += 1;
                    } else {
                        self.nz::<LONG>(self.d[d]);
                    }
                }
                H::AndB if op & 0x1ff == 0x3c => {
                    let Some([_, imm]) = read(ram, next) else {
                        break;
                    };
                    self.d[d] &= !255 | u32::from(imm);
                    self.nz::<BYTE>(self.d[d]);
                    next += 2;
                    cost = 8;
                }
                H::EorB if op & 0x38 == 0 => {
                    self.d[r] ^= self.d[d] & 255;
                    self.nz::<BYTE>(self.d[r]);
                }
                _ => break,
            }
            if next & 1 != 0 {
                break;
            }
            pc = next;
            clocks += cost;
            steps += 1;
        }
        self.pc = pc.wrapping_add(base);
        (clocks, steps)
    }
}
