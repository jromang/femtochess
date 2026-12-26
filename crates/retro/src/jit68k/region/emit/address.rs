//! The guest's addresses: how each addressing mode makes one, and what makes sure that it is in
//! a memory before the access.
use super::{
    A, Alu, BASE, BIASED, Builder, D, EA, Emitter, Extent, FRAME, GUEST, HASH_BASE, LIMIT, Load, P,
    PAGE, PAGE_OFFSET, Page, RAM, Reg, SP, Store, T, TM_HASH_BASE, Test, V, ZERO, signed_byte,
    signed_half,
};
use crate::jit68k::region::{GENIUS_HASH, GENIUS_RAM};

impl Builder<'_> {
    // Fold the scale into Zba SH1ADD/SH2ADD/SH3ADD. A long index
    // can be read directly out of the resident guest register.
    pub(super) fn indexed(&mut self, ext: u32, base: Reg) -> Option<()> {
        if ext & 0x100 != 0 {
            return None;
        }
        let mut ix = GUEST.at(ext >> 12);
        if ext & 0x800 == 0 {
            self.sx(T, ix, 1);
            ix = T;
        }
        let shift = if self.classic.is_some() {
            0
        } else {
            (ext >> 9) & 3
        };
        let add = match shift {
            0 => Alu::Add,
            1 => Alu::Sh1add,
            2 => Alu::Sh2add,
            _ => Alu::Sh3add,
        };
        self.op(add, EA, ix, base);
        Some(())
    }

    // EA is a guest address. Delay postincrement and predecrement until
    // after the last check, including the A7 byte increment exception.
    pub(super) fn addr(&mut self, ea: u32, size: u32) -> Option<()> {
        let reg = A.at(ea);
        if self.classic.is_some() && matches!(ea, 48..=55 | 59) {
            self.cost += 2;
        }
        match ea & 63 {
            16..=31 => self.mov(EA, reg),
            32..=39 => self.addi(EA, reg, delta(reg, size).wrapping_neg()),
            40..=47 => {
                let off = signed_half(self.fetch()?).cast_unsigned();
                if reg == PAGE
                    && let Some(anchor) = self.anchor
                {
                    self.li(EA, anchor.wrapping_add(off))
                } else {
                    self.offset(EA, reg, off)
                }
            }
            48..=55 | 59 => {
                let pc = self.base + self.next;
                let ext = self.fetch()?;
                if ea == 53
                    && let Some(anchor) = self.anchor
                {
                    self.li(EA, anchor.wrapping_add_signed(signed_byte(ext)));
                    self.indexed(ext, EA)?;
                    return Some(());
                }
                if ea & 63 == 59 {
                    self.li(EA, pc);
                    self.indexed(ext, EA)?
                } else {
                    self.indexed(ext, reg)?
                }
                if ext & 255 != 0 {
                    self.addi(EA, EA, signed_byte(ext));
                }
            }
            56 => {
                let v = signed_half(self.fetch()?);
                self.li(EA, v);
            }
            57 => {
                let v = self.constant(2)?;
                self.li(EA, v)
            }
            58 => {
                let pc = self.base + self.next;
                let v = self.fetch()?;
                self.li(EA, pc.wrapping_add_signed(signed_half(v)));
            }
            _ => return None,
        }
        Some(())
    }

    pub(super) fn advance(&mut self, ea: u32, size: u32) {
        let reg = A.at(ea);
        let step = delta(reg, size);
        match ea & 63 {
            24..=31 => self.addi(reg, reg, step),
            32..=39 => self.addi(reg, reg, step.wrapping_neg()),
            _ => {}
        }
    }

    // A displacement from a guarded data base can be resolved at
    // translation time. Only naturally aligned, in-bank operands qualify.
    pub(super) fn fixed(&mut self, ea: u32, size: u32) -> bool {
        let genius_frame = self.genius() && ea == 43;
        if !genius_frame && self.anchor.is_none() && (self.classic_a5.is_none() || ea != 45) {
            return false;
        }
        let Some(disp) = self.peek(self.next).map(signed_half) else {
            return false;
        };
        if genius_frame {
            // Genius uses A3 as a frame pointer. Fold the displacement
            // only after checking the live register and the entire field.
            let frame = 0x7f00u32;
            let off = frame.wrapping_add_signed(disp);
            if off >= 0x20000 || off & ((1 << size) - 1) != 0 {
                return false;
            }
            self.li(T, GENIUS_RAM + frame);
            self.require(Test::Eq, A.at(3), T);
            let page = (off + 2048) & !4095;
            self.memory = if page == 0 {
                RAM
            } else {
                self.li(EA, page);
                self.add(EA, EA, RAM);
                EA
            };
            self.displacement = off.wrapping_sub(page);
            self.aligned = true;
            self.cost += 4;
            self.next += 2;
            return true;
        }
        if let Some(expected) = self.classic_a5 {
            let off = expected
                .wrapping_add_signed(disp)
                .wrapping_sub(self.ram_base);
            if !(0x1800..0x2800).contains(&off) || off & ((1 << size) - 1) != 0 {
                return false;
            }
            // Test the live register even when a previous instruction set A5.
            self.require(Test::Eq, PAGE, LIMIT);
            self.cost += 4;
            self.next += 2;
            self.memory = BASE;
            self.displacement = off.wrapping_sub(0x2000);
            self.aligned = true;
            return true;
        }
        let Some(anchor) = self.anchor else {
            return false;
        };
        let off = match ea {
            45 => {
                let off = anchor.wrapping_add_signed(disp).wrapping_sub(self.ram_base);
                if !(0x4000..0x8000).contains(&off) || off & ((1 << size) - 1) != 0 {
                    return false;
                }
                if off & !4095 != PAGE_OFFSET {
                    self.li(EA, off & !4095);
                }
                off
            }
            46 if (0..4096).contains(&disp) && disp & ((1 << size) - 1) == 0 => {
                // A frame anywhere in the first 8 KiB of data can
                // address a further 4 KiB without touching guest code.
                if !self.frame_checked {
                    self.require(Test::Ne, FRAME, ZERO);
                    self.frame_checked = true;
                }
                disp.cast_unsigned()
            }
            _ => return false,
        };
        self.next += 2;
        self.cost += 4;
        self.memory = if ea == 46 {
            FRAME
        } else if off & !4095 == PAGE_OFFSET {
            PAGE
        } else {
            self.add(EA, EA, RAM);
            EA
        };
        self.displacement = (off & 4095).wrapping_sub(2048);
        self.aligned = true;
        true
    }

    pub(super) fn operand(&mut self, ea: u32, size: u32, write: bool) -> Option<()> {
        if !self.fixed(ea, size) {
            self.address_for_memory(ea, size, write)?;
        }
        Some(())
    }

    pub(super) fn address_for_memory(&mut self, ea: u32, size: u32, write: bool) -> Option<()> {
        if self.genius() && (16..32).contains(&ea) && ea & 7 != 2 && (write || size < 2 || ea == 29)
        {
            // Fold (An) and (An)+ into the bank check. A2 also
            // addresses the hash bank. Only (A5)+ routinely reads
            // aligned long pointers, so keep split loads elsewhere.
            self.genius_aligned(A.at(ea), size, write);
            return Some(());
        }
        // d8(A5,Xn) has a constant base. Fold the bank subtraction
        // into that constant. A word index (even scaled by 8) cannot
        // reach the low ROM or wrap across zero in this address range.
        if ea == 53
            && let Some(anchor) = self.anchor
        {
            let ext = self.peek(self.next)?;
            if write || !self.rom || ext & 0x800 == 0 && (0x70000..0xfffb0000).contains(&anchor) {
                let ext = self.fetch()?;
                self.li(
                    EA,
                    anchor
                        .wrapping_sub(self.ram_base)
                        .wrapping_add_signed(signed_byte(ext)),
                );
                self.indexed(ext, EA)?;
                self.checked_offset(size, write, false, false);
                return Some(());
            }
        }
        let rom = !write
            && self.rom
            && !self.genius()
            && (self.classic.is_some() || self.text.len() == 4096 || matches!(ea, 48..=55));
        if self.anchor.is_some() && (16..32).contains(&ea) && (ea != 16 || size == 2) {
            self.sub(EA, A.at(ea), BASE);
            self.checked_offset(size, write, false, false);
            return Some(());
        }
        self.addr(ea, size)?;
        if rom && self.anchor.is_some() && self.base >= 0x20000 && size == 0 {
            // Keep the RAM hit straight-line. The cold ROM path rejoins
            // immediately after the ADD, at the same checked byte load.
            self.sub(EA, EA, BASE);
            let index = self.guards.len();
            self.require_in(EA, Extent::Under { limit: LIMIT });
            self.guards[index].recovery.rom_probe = Some(index);
            self.add(EA, EA, RAM);
            self.point(BIASED, false);
        } else if rom {
            self.srli(T, EA, self.classic.map_or(17, |m| m.rom.trailing_zeros()));
            self.skip(Test::Ne, T, ZERO, if size == 0 { 3 } else { 5 });
            if size != 0 {
                self.require_aligned(EA, size, T);
            }
            self.lw(T, SP, 60);
            self.add(EA, EA, T);
            let done = self.code.hole();
            self.pointer(size, false);
            self.code.jump_here(done);
        } else {
            self.data_pointer(ea, size, write);
        }
        Some(())
    }

    pub(super) fn data_pointer(&mut self, ea: u32, size: u32, write: bool) {
        // Genius walks word fields in main RAM via d16(A2). Avoid
        // probing the hash bank on every iteration. An unexpected
        // address still falls back through the normal bus guard.
        if self.genius() && ea == 42 && size == 1 && !write {
            return self.pointer(size, false);
        }
        // The 040 probes the table via A0, the 030 engines via A2.
        // Select it only when the bus supplies the entire linear mapping.
        let base = match self.anchor {
            Some(_) if matches!(ea, 16 | 40) && size <= 1 => HASH_BASE,
            None if self.hash_bytes != 0 && matches!(ea, 18 | 26 | 34 | 42 | 50) => {
                if self.ram_base == GENIUS_RAM {
                    GENIUS_HASH
                } else {
                    TM_HASH_BASE
                }
            }
            _ => return self.primary_pointer(size, write),
        };
        self.li(T, base);
        self.sub(T, EA, T);
        self.srli(P, T, self.hash_bytes.trailing_zeros());
        let primary = self.code.hole();
        if size != 0 {
            self.require_aligned(T, size, P);
        }
        self.lw(EA, SP, 64);
        self.require(Test::Ne, EA, ZERO);
        self.add(EA, EA, T);
        let done = self.code.hole();
        self.code.branch_here(primary, Test::Ne, P, ZERO);
        self.pointer(size, write);
        self.code.jump_here(done);
    }

    /// The checked operand is `displacement` after EA.
    pub(super) fn point(&mut self, displacement: u32, aligned: bool) {
        self.memory = EA;
        self.displacement = displacement;
        self.aligned = aligned;
    }

    pub(super) fn require_aligned(&mut self, address: Reg, size: u32, scratch: Reg) {
        let align = size;
        self.require_in(address, Extent::Aligned { align, scratch });
    }

    pub(super) fn genius_aligned(&mut self, addr: Reg, size: u32, write: bool) {
        self.binvi(EA, addr, 31);
        self.require_in(EA, in_page(if write { 17 } else { 18 }, size, 0));
        self.add(EA, EA, RAM);
        self.point(0, true);
    }

    pub(super) fn primary_pointer(&mut self, size: u32, write: bool) {
        if self.genius() && write {
            // Stack and data stores in the lower half need just one
            // range/alignment check. All translated code is above it.
            self.genius_aligned(EA, size, true);
        } else {
            self.pointer(size, write);
        }
    }

    pub(super) fn pointer(&mut self, size: u32, write: bool) {
        if self.genius() {
            // Subtracting 0x80000000 modulo 2^32 just flips the top bit.
            self.binvi(EA, EA, 31);
            if !write && size == 2 {
                // Odd offsets rotate above LIMIT. An even offset must
                // leave at least two words before the end of RAM.
                self.rori(T, EA, 1);
                self.require_in(T, Extent::Under { limit: LIMIT });
            } else {
                self.require_in(EA, in_page(18, size, 0));
                if write {
                    // The translated pages are contiguous and 4 KiB aligned.
                    self.require_outside_text(12, 8);
                }
            }
            self.add(EA, EA, RAM);
            self.point(0, false);
            return;
        }
        let large = self.classic.is_none() && self.text.len() == 0x8000;
        let relocated = large && self.ram_base != 0;
        if relocated || (self.ram_base != self.base && !large) {
            self.li(T, self.ram_base);
            self.sub(EA, EA, T);
        } else if !large {
            self.sub(EA, EA, BASE);
        }
        self.checked_offset(size, write, large, relocated);
    }

    /// The address EA is not in the `count` pages of `1 << shift` bytes of
    /// translated code.
    pub(super) fn require_outside_text(&mut self, shift: u32, count: u32) {
        let outside = Extent::Outside {
            shift,
            first: (self.base - self.ram_base) >> shift,
            count,
            scratch: T,
        };
        self.require_in(EA, outside);
    }

    pub(super) fn checked_offset(&mut self, size: u32, write: bool, large: bool, megabyte: bool) {
        self.point(if self.anchor.is_some() { BIASED } else { 0 }, false);
        if write && size != 0 && self.anchor.is_some() {
            // Rotate the low alignment bits into the page number. Only
            // an aligned access to page one (0x4000..0x8000) may write.
            self.require_in(EA, in_page(14, size, 1));
            self.add(EA, EA, RAM);
            return;
        }
        if size != 0 {
            self.require_aligned(EA, if write { size } else { 1 }, T);
        }
        let ram = if megabyte {
            0x100000
        } else if large {
            0x40000
        } else {
            self.ram_bytes()
        };
        if !write && size == 2 {
            let last = Extent::AtMost {
                last: ram - 4,
                scratch: T,
            };
            self.require_in(EA, last);
        } else if self.classic_a5.is_some() || large {
            if large && write {
                // Exclude the two 16 KiB pages occupied by translated code.
                self.require_outside_text(14, 2);
            }
            self.require_in(EA, in_page(ram.trailing_zeros(), 0, 0));
        } else if write && self.classic.is_none() {
            self.require_in(EA, in_page(14, 0, 1));
        } else {
            self.require_in(EA, Extent::Under { limit: LIMIT });
        }
        self.add(EA, EA, RAM);
    }

    /// The size of the primary bank, but for the machines whose code runs
    /// from the middle of it.
    pub(super) fn ram_bytes(&self) -> u32 {
        self.classic.map_or(0x8000, |map| map.ram)
    }

    pub(super) fn load(&mut self, size: u32) {
        self.load_raw(size);
        if size != 0 {
            self.rev8(V, V)
        }
        if size == 1 {
            self.srli(V, V, 16)
        }
    }

    pub(super) fn load_raw(&mut self, size: u32) {
        let off = self.displacement;
        if size == 2 && self.aligned {
            self.lw(V, self.memory, off);
        } else if size == 2 {
            self.lhu(V, self.memory, off);
            self.lhu(T, self.memory, off.wrapping_add(2));
            self.slli(T, T, 16);
            self.or(V, V, T);
        } else {
            let width = if size == 0 { Load::Lbu } else { Load::Lhu };
            self.op_load(width, V, self.memory, off);
        }
        self.cost += if self.classic.is_some() && size == 2 {
            8
        } else {
            4
        };
    }

    pub(super) fn write(&mut self, size: u32) {
        self.write_from(size, V)
    }

    pub(super) fn write_from(&mut self, size: u32, mut src: Reg) {
        if size != 0 {
            self.rev8(T, src);
            if size == 1 {
                self.srli(T, T, 16)
            }
            src = T;
        }
        self.store_raw(size, src);
    }

    pub(super) fn store_raw(&mut self, size: u32, src: Reg) {
        let width = match size {
            0 => Store::Sb,
            1 => Store::Sh,
            _ => Store::Sw,
        };
        self.op_store(width, src, self.memory, self.displacement);
        self.cost += if self.classic.is_some() && size == 2 {
            8
        } else {
            4
        };
    }

    pub(super) fn read_memory(&mut self, ea: u32, size: u32) -> Option<()> {
        if self.classic.is_some() && (32..40).contains(&ea) {
            self.cost += 2;
        }
        self.operand(ea, size, false)
    }

    pub(super) fn read(&mut self, ea: u32, size: u32) -> Option<()> {
        match ea & 63 {
            0..=7 => self.mov(V, D.at(ea)),
            13 if size != 0 && self.anchor.is_some() => self.li(V, self.anchor?),
            8..=15 if size != 0 => self.mov(V, A.at(ea)),
            60 => {
                let v = self.constant(size)?;
                self.li(V, v)
            }
            _ => {
                self.read_memory(ea, size)?;
                self.load(size)
            }
        }
        Some(())
    }

    pub(super) fn push_address(&mut self, address: u32) -> Option<()> {
        self.addr(39, 2)?;
        self.primary_pointer(2, true);
        self.li(T, address.swap_bytes());
        self.sw(T, self.memory, self.displacement);
        self.cost += if self.classic.is_some() { 8 } else { 4 };
        self.advance(39, 2);
        Some(())
    }

    // MOVE.B (An),Dx followed by MOVE.W (An)+,Dy. Recognise both
    // halves independently so each pays its own ROM wait and can
    // stop at an interrupt boundary.
    pub(super) fn book_read(&self, op: u32) -> bool {
        let at = self.pc;
        let (other, expected) = match op & 0xf1f8 {
            0x1010 => (at + 2, 0x3018),
            0x3018 if at >= 2 => (at - 2, 0x1010),
            _ => return false,
        };
        self.peek(other)
            .is_some_and(|other| other & 0xf1ff == expected | (op & 7))
    }
}

fn delta(reg: Reg, size: u32) -> u32 {
    if reg == A.at(7) && size == 0 {
        2
    } else {
        1 << size
    }
}

/// In the page of `1 << shift` bytes with this number, and aligned to the operand's size.
pub(super) fn in_page(shift: u32, size: u32, number: u32) -> Extent {
    Extent::Page {
        shift,
        align: size,
        page: Page::Number(number),
        scratch: T,
    }
}
