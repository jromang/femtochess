//! The accesses to memory: the addressing modes, with their dummy reads and writes.

use super::{ABS, ABX, ABY, Bus, Cpu, IMM, IZX, IZY, ZP, ZPX, ZPY, model::Model};

impl<M: Model> Cpu<M> {
    // ---- Bus ----

    #[inline(always)]
    pub(super) fn read<B: Bus>(bus: &mut B, address: u16) -> u8 {
        bus.read(address & M::ADDRESS_MASK)
    }

    #[inline(always)]
    pub(super) fn write<B: Bus>(bus: &mut B, address: u16, value: u8) {
        bus.write(address & M::ADDRESS_MASK, value);
    }

    #[inline(always)]
    pub(super) fn dummy<B: Bus>(bus: &mut B, address: u16) {
        bus.dummy_read(address & M::ADDRESS_MASK);
    }

    #[inline(always)]
    fn dummy_write<B: Bus>(bus: &mut B, address: u16, value: u8) {
        bus.dummy_write(address & M::ADDRESS_MASK, value);
    }

    pub(super) fn read16<B: Bus>(bus: &mut B, address: u16) -> u16 {
        let low = Self::read(bus, address);
        let high = Self::read(bus, address.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    /// The next instruction byte.
    #[inline(always)]
    pub(super) fn arg<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    /// A dummy read of the next instruction byte (an implied instruction's second cycle).
    #[inline(always)]
    pub(super) fn dummy_pc<B: Bus>(&self, bus: &mut B) {
        Self::dummy(bus, self.pc);
    }

    #[inline(always)]
    pub(super) fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        Self::write(bus, 0x0100 | u16::from(self.s), value);
        self.s = self.s.wrapping_sub(1);
    }

    #[inline(always)]
    pub(super) fn pull<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.s = self.s.wrapping_add(1);
        Self::read(bus, 0x0100 | u16::from(self.s))
    }

    /// A pull's first two cycles: the next instruction byte, then the stack (the W65C02S reads
    /// the instruction byte again).
    #[inline(always)]
    pub(super) fn before_pull<B: Bus>(&self, bus: &mut B) {
        self.dummy_pc(bus);
        if M::WDC {
            self.dummy_pc(bus);
        } else {
            Self::dummy(bus, 0x0100 | u16::from(self.s));
        }
    }

    // ---- Addressing ----

    #[inline(always)]
    pub(super) fn zp<B: Bus>(&mut self, bus: &mut B) -> u16 {
        u16::from(self.arg(bus))
    }

    #[inline(always)]
    pub(super) fn abs<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let address = self.pc;
        self.pc = address.wrapping_add(2);
        bus.fetch_pair(
            address & M::ADDRESS_MASK,
            address.wrapping_add(1) & M::ADDRESS_MASK,
        )
    }

    /// `zp,X` or `zp,Y`: the base read first (the W65C02S reads the operand again).
    #[inline(always)]
    pub(super) fn zp_indexed<B: Bus>(&mut self, bus: &mut B, index: u8) -> u16 {
        let base = self.arg(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, u16::from(base));
        }
        u16::from(base.wrapping_add(index))
    }

    /// The extra cycle of an index added to `high:low`: the address with the low byte carried
    /// but not the high one (the W65C02S reads the last operand byte again).
    #[inline(always)]
    pub(super) fn fix_up<B: Bus>(&self, bus: &mut B, high: u8, sum: u16) {
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, (u16::from(high) << 8) | (sum & 0xff));
        }
    }

    /// `abs,X` or `abs,Y`: the address, and 1 if the index crossed a page. The extra cycle is
    /// there when a page is crossed, always when `ALWAYS` (stores, read-modify-writes).
    #[inline(always)]
    pub(super) fn abs_indexed<const ALWAYS: bool, B: Bus>(
        &mut self,
        bus: &mut B,
        index: u8,
    ) -> (u16, u32) {
        let [low, high] = self.abs(bus).to_le_bytes();
        let sum = u16::from(low) + u16::from(index);
        let crossed = u32::from(sum >> 8);
        if ALWAYS || crossed != 0 {
            self.fix_up(bus, high, sum);
        }
        ((u16::from(high) << 8).wrapping_add(sum), crossed)
    }

    /// `(zp,X)`.
    #[inline(always)]
    fn izx<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let pointer = self.arg(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, u16::from(pointer));
        }
        let pointer = pointer.wrapping_add(self.x);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        u16::from_le_bytes([low, high])
    }

    /// `(zp),Y`: the address, and 1 if the index crossed a page (the extra cycle always there
    /// when `ALWAYS`).
    #[inline(always)]
    fn izy<const ALWAYS: bool, B: Bus>(&mut self, bus: &mut B) -> (u16, u32) {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        let sum = u16::from(low) + u16::from(self.y);
        let crossed = u32::from(sum >> 8);
        if ALWAYS || crossed != 0 {
            self.fix_up(bus, high, sum);
        }
        ((u16::from(high) << 8).wrapping_add(sum), crossed)
    }

    /// `(zp)`, CMOS.
    #[inline(always)]
    fn zpi<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        u16::from_le_bytes([low, high])
    }

    /// A read's operand in mode `MODE`, and the instruction's cycles.
    #[inline(always)]
    pub(super) fn operand<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> (u8, u32) {
        match MODE {
            IMM => (self.arg(bus), 2),
            ZP => {
                let address = self.zp(bus);
                (Self::read(bus, address), 3)
            }
            ZPX => {
                let address = self.zp_indexed(bus, self.x);
                (Self::read(bus, address), 4)
            }
            ZPY => {
                let address = self.zp_indexed(bus, self.y);
                (Self::read(bus, address), 4)
            }
            ABS => {
                let address = self.abs(bus);
                (Self::read(bus, address), 4)
            }
            ABX => {
                let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                (Self::read(bus, address), 4 + crossed)
            }
            ABY => {
                let (address, crossed) = self.abs_indexed::<false, B>(bus, self.y);
                (Self::read(bus, address), 4 + crossed)
            }
            IZX => {
                let address = self.izx(bus);
                (Self::read(bus, address), 6)
            }
            IZY => {
                let (address, crossed) = self.izy::<false, B>(bus);
                (Self::read(bus, address), 5 + crossed)
            }
            _ => {
                let address = self.zpi(bus);
                (Self::read(bus, address), 5)
            }
        }
    }

    /// A read in mode `MODE`, then `f`; the cycles.
    #[inline(always)]
    pub(super) fn load<const MODE: u8, B: Bus>(
        &mut self,
        bus: &mut B,
        f: impl FnOnce(&mut Self, u8),
    ) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        f(self, value);
        cycles
    }

    /// A write in mode `MODE`; the cycles.
    #[inline(always)]
    pub(super) fn store<const MODE: u8, B: Bus>(&mut self, bus: &mut B, value: u8) -> u32 {
        let (address, cycles) = match MODE {
            ZP => (self.zp(bus), 3),
            ZPX => (self.zp_indexed(bus, self.x), 4),
            ZPY => (self.zp_indexed(bus, self.y), 4),
            ABS => (self.abs(bus), 4),
            ABX => (self.abs_indexed::<true, B>(bus, self.x).0, 5),
            ABY => (self.abs_indexed::<true, B>(bus, self.y).0, 5),
            IZX => (self.izx(bus), 6),
            IZY => (self.izy::<true, B>(bus).0, 6),
            _ => (self.zpi(bus), 5),
        };
        Self::write(bus, address, value);
        cycles
    }

    /// Reads, changes and writes back the byte at `address`: the NMOS writes the unchanged byte
    /// first, the CMOS reads `cmos_dummy`.
    #[inline(always)]
    pub(super) fn modify_at<B: Bus>(
        &mut self,
        bus: &mut B,
        address: u16,
        cmos_dummy: u16,
        f: impl FnOnce(&mut Self, u8) -> u8,
    ) {
        let value = Self::read(bus, address);
        if M::CMOS {
            Self::dummy(bus, cmos_dummy);
        } else {
            Self::dummy_write(bus, address, value);
        }
        let result = f(self, value);
        Self::write(bus, address, result);
    }

    /// A read-modify-write in mode `MODE`; the cycles.
    #[inline(always)]
    pub(super) fn modify<const MODE: u8, B: Bus>(
        &mut self,
        bus: &mut B,
        f: impl FnOnce(&mut Self, u8) -> u8,
    ) -> u32 {
        let (address, cycles, cmos_dummy) = match MODE {
            ZP => {
                let address = self.zp(bus);
                let dummy = if M::WDC {
                    (address + 1) & 0xff
                } else {
                    address
                };
                (address, 5, dummy)
            }
            ZPX => {
                let address = self.zp_indexed(bus, self.x);
                let dummy = if M::WDC {
                    (address + 1) & 0xff
                } else {
                    address
                };
                (address, 6, dummy)
            }
            ABS => {
                let address = self.abs(bus);
                (address, 6, address)
            }
            ABX => {
                if M::WDC {
                    let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                    (address, 6 + crossed, address.wrapping_add(1))
                } else {
                    let (address, _) = self.abs_indexed::<true, B>(bus, self.x);
                    (address, 7, address)
                }
            }
            // The NMOS's undocumented modes.
            ABY => {
                let (address, _) = self.abs_indexed::<true, B>(bus, self.y);
                (address, 7, address)
            }
            IZX => {
                let address = self.izx(bus);
                (address, 8, address)
            }
            _ => {
                let (address, _) = self.izy::<true, B>(bus);
                (address, 8, address)
            }
        };
        self.modify_at(bus, address, cmos_dummy, f);
        cycles
    }
}
