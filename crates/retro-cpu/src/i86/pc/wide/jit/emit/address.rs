use super::super::super::{Address, Mode, virtua};
use super::frame;
use super::{
    Builder, Byte, D, E, Emitter, GPR, Halt, LIMIT, Location, Long, PAGE, RAM, Reg, SP, SS, Size,
    T, TEXT, Test, U, Wide, Word, Z,
};
use Location::{Memory, Packed, Register};

enum Access {
    Load(Reg),
    Store(Reg),
}

pub(super) struct Unaligned {
    branch: femtochess_rv32::Hole,
    resume: usize,
    access: Access,
}

// One load, three load/shift/OR triples and a jump back. Stores are shorter.
pub(super) const MAX_UNALIGNED: usize = 11;

pub(super) fn segment_slot(seg: usize) -> Option<u32> {
    frame::segment(seg).map(frame::offset)
}

impl Builder {
    pub(super) fn narrow(&mut self, to: Reg, from: Reg, size: Size) {
        match size {
            Byte => self.andi(to, from, 255),
            Word => self.zext_h(to, from),
            Long => self.mov(to, from),
        }
    }

    pub(super) fn signed(&mut self, to: Reg, from: Reg, size: Size) {
        match size {
            Byte => self.sext_b(to, from),
            Word => self.sext_h(to, from),
            Long => self.mov(to, from),
        }
    }

    pub(super) fn plus(&mut self, r: Reg, value: u32) {
        self.add_offset(r, r, value);
    }

    fn add_offset(&mut self, to: Reg, base: Reg, value: u32) {
        if value == 0 {
            self.mov(to, base);
        } else if (-2048..2048).contains(&(value as i32)) {
            self.addi(to, base, value);
        } else {
            self.li(T, value);
            self.add(to, base, T);
        }
    }

    // An X-32 negative DGROUP offset uses another base. The interpreter
    // handles those rare accesses, including any wrap into low memory.
    pub(super) fn linear(&mut self, pc: &Wide, seg: usize) {
        if matches!(seg, super::DS | SS) && super::super::flat_data(pc) {
            return;
        }
        if let Mode::Flat(ext) = &pc.mode
            && ext.is_x32()
        {
            if seg == SS && ext.is_virtua() {
                // The normal stack lives at the top of X-32's virtual
                // arena. Interrupts switch to a low stack, which must
                // take the interpreter path before any memory access.
                self.plus(E, virtua::STACK_START.wrapping_neg());
                self.srli(T, E, virtua::STACK_BITS);
                self.require(Test::Eq, T, Z);
                self.plus(E, virtua::STACK_BASE as u32);
                return;
            }
            self.li(T, super::super::super::x32::NEGATIVE);
            self.require(Test::Ltu, E, T);
        }
        if let Some(slot) = segment_slot(seg) {
            if pc.width() == Long {
                if matches!(&pc.mode, Mode::Flat(ext) if ext.is_virtua()) {
                    // The off-screen buffer and VGA window use their own
                    // selectors, including a non-paragraph-aligned base.
                    self.lhu(T, super::FRAME, slot);
                    self.addi(T, T, -0xb0);
                    self.require(Test::Lt, T, Z);
                }
                self.lhu(T, super::FRAME, slot + 2);
                self.slli(T, T, super::super::BASE_SHIFT);
            } else {
                self.lw(T, super::FRAME, slot);
            }
            self.add(E, E, T);
            return;
        }
        self.plus(E, pc.linear(seg, 0));
    }

    // The gate verifies RAM's length and word alignment. Natural alignment
    // means the last possible start below LIMIT is a full operand.
    pub(super) fn pointer(&mut self, size: Size, write: bool) {
        self.checked_pointer(size, write, Memory);
    }

    pub(super) fn checked_pointer(&mut self, size: Size, write: bool, location: Location) {
        self.checked_bytes(size.bytes(), write, location);
    }

    pub(super) fn checked_bytes(&mut self, bytes: u32, write: bool, location: Location) {
        if matches!(location, Packed) && bytes == self.packed_bytes() {
            self.require(Test::Ltu, E, super::PACKED_LIMIT);
        } else if matches!(location, Packed) {
            self.addi(T, LIMIT, 1 - bytes as i32);
            self.require(Test::Ltu, E, T);
        } else {
            self.require(Test::Ltu, E, LIMIT);
        }
        if bytes != 1 && matches!(location, Memory) {
            self.andi(T, E, bytes - 1);
            self.require(Test::Eq, T, Z);
        }
        self.host_address(bytes, write, location);
    }

    fn host_address(&mut self, bytes: u32, write: bool, location: Location) {
        if write {
            if self.registers == super::Registers::Words {
                self.add(T, RAM, E);
                self.require(Test::Geu, T, TEXT);
            } else {
                // Include stores beginning before the first byte of this page.
                self.sub(T, E, TEXT);
                if bytes > 1 {
                    self.addi(T, T, bytes - 1);
                }
                self.sltiu(T, T, super::super::TEXT_BYTES as u32 + bytes - 1);
                self.require(Test::Eq, T, Z);
            }
            self.invalidate(location);
        }
        self.add(E, RAM, E);
    }

    fn invalidate(&mut self, location: Location) {
        let tags = if self.registers == super::Registers::Words {
            self.lw(U, Reg::SP, super::SAVED_TAGS);
            U
        } else {
            super::CHECKED
        };
        self.srli(T, E, PAGE.trailing_zeros());
        self.add(T, T, tags);
        self.sb(Z, T, 0);
        self.sb(Z, T, 1);
        // A packed field may cross one extra physical bucket.
        if matches!(location, Packed) {
            self.sb(Z, T, 2);
        }
    }

    // CS can contain mutable data among the routines. Even an instruction
    // starting before the store may extend into it. Include every candidate
    // entry, since later instructions have yet to be decoded.
    fn outside_instructions(&self, offset: u32, size: Size) -> bool {
        let spill = super::super::super::MAX_INSTRUCTION as u32 - 1;
        let first = offset.saturating_sub(spill).saturating_sub(self.page) as usize;
        let end = offset
            .saturating_add(size.bytes())
            .saturating_sub(self.page) as usize;
        !(first..end.min(PAGE)).any(|at| self.seen.has(at))
    }

    pub(super) fn offset(&mut self, pc: &mut Wide, m: u8) -> Result<usize, Halt> {
        let addr = pc.address(m)?;
        self.effective(pc, &addr);
        Ok(addr.segment)
    }

    fn effective(&mut self, pc: &Wide, addr: &Address) {
        if addr.base.is_none() && addr.index.is_none() {
            self.li(E, addr.displacement & pc.p.address.mask());
            return;
        }
        let base = addr.base.map_or(Z, |i| GPR[i]);
        if let Some(i) = addr.index {
            match addr.scale {
                1 => self.sh1add(E, GPR[i], base),
                2 => self.sh2add(E, GPR[i], base),
                3 => self.sh3add(E, GPR[i], base),
                _ => self.add(E, GPR[i], base),
            }
            self.plus(E, addr.displacement);
        } else {
            self.add_offset(E, base, addr.displacement);
        }
        // A bare 16-bit base in a word-only region is already zero-extended.
        if addr.index.is_some() || addr.displacement != 0 || !self.whole_register(pc.p.address) {
            self.narrow(E, E, pc.p.address);
        }
    }

    fn word_base(&self, seg: usize, size: Size) -> Option<Reg> {
        if self.registers != super::Registers::Words || size == Long {
            return None;
        }
        match seg {
            super::DS => Some(super::DATA_BASE),
            SS => Some(super::STACK_BASE),
            _ => None,
        }
    }

    // The base and limit are checked before entering the chain. The
    // cache lock keeps the upper boundary of translated text fixed.
    fn word_access(&mut self, write: bool) {
        if write {
            self.require(Test::Geu, E, TEXT);
        }
    }

    pub(super) fn direct(
        &mut self,
        pc: &Wide,
        seg: usize,
        offset: u32,
        size: Size,
        write: bool,
    ) -> Location {
        // Real-mode segments start on paragraph boundaries. With a fixed
        // offset the alignment is known even after a segment change.
        if let Some(base) = self.word_base(seg, size) {
            self.add_offset(E, base, offset);
            self.word_access(write);
            return if offset.is_multiple_of(size.bytes()) {
                Memory
            } else {
                Packed
            };
        }
        if write
            && self.registers == super::Registers::Words
            && seg == super::super::CS
            && size != Long
            && self.outside_instructions(offset, size)
        {
            self.li(E, pc.linear(seg, offset));
            let limit = if size == Byte {
                LIMIT
            } else {
                super::PACKED_LIMIT
            };
            self.require(Test::Ltu, E, limit);
            let loc = if offset.is_multiple_of(size.bytes()) {
                Memory
            } else {
                Packed
            };
            // Other pages can still alias these bytes, including through
            // another real-mode code segment.
            self.invalidate(loc);
            self.add(E, RAM, E);
            return loc;
        }
        if pc.width() == Word
            && let Some(slot) = segment_slot(seg)
        {
            self.lw(E, super::FRAME, slot);
            self.plus(E, offset);
        } else {
            self.li(E, offset);
            self.linear(pc, seg);
        }
        if size == Byte || (pc.width() == Word && offset.is_multiple_of(size.bytes())) {
            self.require(Test::Ltu, E, LIMIT);
            self.host_address(size.bytes(), write, Memory);
            Memory
        } else {
            self.checked_pointer(size, write, Packed);
            Packed
        }
    }

    pub(super) fn operand(
        &mut self,
        pc: &mut Wide,
        m: u8,
        size: Size,
        write: bool,
    ) -> Result<Location, Halt> {
        if m >= 192 {
            return Ok(Register(usize::from(m & 7)));
        }
        let addr = pc.address(m)?;
        if addr.base.is_none() && addr.index.is_none() {
            let offset = addr.displacement & pc.p.address.mask();
            return Ok(self.direct(pc, addr.segment, offset, size, write));
        }
        let loc = if size == Byte { Memory } else { Packed };
        if let Some(segment) = self.word_base(addr.segment, size) {
            if let Some(base) = addr.base
                && addr.index.is_none()
                && addr.displacement == 0
            {
                self.add(E, GPR[base], segment);
            } else {
                self.effective(pc, &addr);
                self.add(E, E, segment);
            }
            self.word_access(write);
        } else {
            self.effective(pc, &addr);
            self.linear(pc, addr.segment);
            self.checked_pointer(size, write, loc);
        }
        Ok(loc)
    }

    // Keep the aligned path contiguous. Both paths use the same checked
    // address, so the byte accesses need no additional guards.
    fn packed_long(&mut self, access: Access) {
        self.andi(T, E, 3);
        let branch = self.code.hole();
        match access {
            Access::Load(to) => self.lw(to, E, 0),
            Access::Store(value) => self.sw(value, E, 0),
        }
        self.packed.push(Unaligned {
            branch,
            resume: self.code.len(),
            access,
        });
    }

    pub(super) fn unaligned_accesses(&mut self) {
        while let Some(op) = self.packed.pop() {
            self.code.branch_here(op.branch, Test::Ne, T, Z);
            match op.access {
                Access::Load(to) => self.load_bytes(to, Long),
                Access::Store(value) => self.store_bytes(value, Long),
            }
            self.jump_to(op.resume);
        }
    }

    fn load_bytes(&mut self, to: Reg, size: Size) {
        // Start the high byte first so the shift need not wait for a load.
        if size == Word {
            self.lbu(T, E, 1);
            self.lbu(to, E, 0);
            self.slli(T, T, 8);
            self.or(to, to, T);
            return;
        }
        self.lbu(to, E, 0);
        for i in 1..size.bytes() {
            self.lbu(T, E, i);
            self.slli(T, T, 8 * i);
            self.or(to, to, T);
        }
    }

    fn store_bytes(&mut self, value: Reg, size: Size) {
        self.sb(value, E, 0);
        for i in 1..size.bytes() {
            self.srli(T, value, 8 * i);
            self.sb(T, E, i);
        }
    }

    pub(super) fn read(&mut self, to: Reg, src: Location, size: Size) {
        match src {
            Register(i) if size == Byte && i >= 4 => {
                self.srli(to, GPR[i - 4], 8);
                if !self.whole_register(Word) {
                    self.andi(to, to, 255);
                }
            }
            Register(i) if self.whole_register(size) => self.mov(to, GPR[i]),
            Register(i) => self.narrow(to, GPR[i], size),
            Packed if size == Long => self.packed_long(Access::Load(to)),
            Packed => self.load_bytes(to, size),
            Memory => match size {
                Byte => self.lbu(to, E, 0),
                Word => self.lhu(to, E, 0),
                Long => self.lw(to, E, 0),
            },
        }
    }

    // MOV can use the native register itself unless it needs to extract
    // a high byte or merge a partial destination.
    pub(super) fn transfer(&mut self, dst: Location, size: Size, src: Location) {
        match (dst, src) {
            (Register(i), _) if self.whole_register(size) => self.read(GPR[i], src, size),
            (Memory | Packed, Register(i)) if size != Byte || i < 4 => {
                self.write(dst, size, GPR[i]);
            }
            _ => {
                self.read(super::A, src, size);
                self.write_narrowed(dst, size, super::A);
            }
        }
    }

    pub(super) fn write(&mut self, dst: Location, size: Size, value: Reg) {
        if let Register(i) = dst
            && self.whole_register(size)
        {
            self.narrow(GPR[i], value, size);
        } else if matches!(dst, Register(_)) {
            self.narrow(U, value, size);
            self.write_narrowed(dst, size, U);
        } else {
            self.write_narrowed(dst, size, value);
        }
    }

    // A partial register write needs a zero-extended temporary because
    // clearing the destination also destroys any alias of that register.
    pub(super) fn write_narrowed(&mut self, dst: Location, size: Size, value: Reg) {
        match dst {
            Packed if size == Long => self.packed_long(Access::Store(value)),
            Packed => self.store_bytes(value, size),
            Memory => match size {
                Byte => self.sb(value, E, 0),
                Word => self.sh(value, E, 0),
                Long => self.sw(value, E, 0),
            },
            Register(i) if self.whole_register(size) => self.mov(GPR[i], value),
            Register(i) => {
                let high = size == Byte && i >= 4;
                let reg = GPR[if high { i - 4 } else { i }];
                if high {
                    self.slli(U, value, 8);
                }
                let mask = if high { 0xff00 } else { size.mask() };
                if size == Word {
                    self.zext_h(T, reg);
                    self.xor(reg, reg, T);
                } else if mask == 255 {
                    self.andi(reg, reg, -256);
                } else if self.whole_register(Word) {
                    self.andi(reg, reg, 255);
                } else {
                    self.li(T, mask);
                    self.andn(reg, reg, T);
                }
                self.or(reg, reg, if high { U } else { value });
            }
        }
    }

    // DOS programs can keep an odd SP for a whole call tree. A failed
    // alignment guard would disable each stack instruction on first use.
    fn stack(&mut self, pc: &Wide, offset: Reg, write: bool) -> Location {
        let location = if pc.width() == Word { Packed } else { Memory };
        if let Some(base) = self.word_base(SS, pc.p.data) {
            self.add(E, offset, base);
            self.word_access(write);
        } else {
            self.mov(E, offset);
            self.linear(pc, SS);
            self.checked_pointer(pc.p.data, write, location);
        }
        location
    }

    pub(super) fn push_value(&mut self, pc: &Wide, value: Reg) {
        let size = pc.p.data;
        self.addi(D, GPR[SP], -(size.bytes() as i32));
        self.narrow(D, D, pc.width());
        let dst = self.stack(pc, D, true);
        self.write(dst, size, value);
        self.write_narrowed(Register(SP), pc.width(), D);
    }

    pub(super) fn pop_value(&mut self, pc: &Wide, to: Reg, extra: u32) {
        self.pop_from(pc, to, extra, SP);
    }

    pub(super) fn pop_from(&mut self, pc: &Wide, to: Reg, extra: u32, from: usize) {
        let offset = if self.whole_register(pc.width()) {
            GPR[from]
        } else {
            self.read(E, Register(from), pc.width());
            E
        };
        let src = self.stack(pc, offset, false);
        self.read(to, src, pc.p.data);
        self.add_offset(D, GPR[from], pc.p.data.bytes() + extra);
        self.write(Register(SP), pc.width(), D);
    }
}
