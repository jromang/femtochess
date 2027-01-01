//! The string instructions, repeated or not.

use super::{AX, Bus, CX, Cpu, DI, DS, DX, SI, exec::segment_prefix, timing as t};

/// A repeated string instruction runs this many cycles in a step at most.
const REP_BUDGET: u32 = 256;

/// A repeated string instruction to go on with at the next step (the V20's way).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct RepState {
    /// The prefix: 0xF2 (REPNE), 0xF3 (REPE), 0x64 (REPNC), 0x65 (REPC).
    pub(super) kind: u8,
    /// The string instruction.
    pub(super) op: u8,
    /// The segment override, or `NO_PREFIX`.
    pub(super) prefix: u8,
    /// Where the instruction ends.
    pub(super) ip: u16,
}

impl<const NEC: bool> Cpu<NEC> {
    /// One string instruction (MOVS, CMPS, STOS, LODS, SCAS; the V20's INS and OUTS).
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn string_op<B: Bus>(&mut self, bus: &mut B, op: u8) {
        let step1: u16 = if self.direction { 0xffff } else { 1 };
        let step2: u16 = if self.direction { 0xfffe } else { 2 };
        match op {
            0xa4 => {
                let value = self.read8(bus, DS, self.regs[SI]);
                let address = self.es_address(self.regs[DI]);
                bus.write(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::MOVS8, 8);
            }
            0xa5 => {
                let value = self.read16(bus, DS, self.regs[SI]);
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::MOVS16, 16);
            }
            0xa6 => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read(address);
                let dst = self.read8(bus, DS, self.regs[SI]);
                self.sub8(u32::from(dst), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::CMPS8, 14);
            }
            0xa7 => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read_word(address);
                let dst = self.read16(bus, DS, self.regs[SI]);
                self.sub16(u32::from(dst), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::CMPS16, 14);
            }
            0xaa => {
                let address = self.es_address(self.regs[DI]);
                bus.write(address, self.al());
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.ck(t::STOS8, 4);
            }
            0xab => {
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, self.regs[AX]);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.ck(t::STOS16, 8);
            }
            0xac => {
                let value = self.read8(bus, DS, self.regs[SI]);
                self.set_al(value);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::LODS8, 4);
            }
            0xad => {
                self.regs[AX] = self.read16(bus, DS, self.regs[SI]);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::LODS16, 8);
            }
            0xae => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read(address);
                self.sub8(u32::from(self.al()), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.ck(t::SCAS8, 4);
            }
            0xaf => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read_word(address);
                self.sub16(u32::from(self.regs[AX]), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.ck(t::SCAS16, 8);
            }
            0x6c => {
                let value = bus.input(self.regs[DX]);
                let address = self.es_address(self.regs[DI]);
                bus.write(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.clk(8);
            }
            0x6d => {
                let value = bus.input_word(self.regs[DX]);
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.clk(18);
            }
            0x6e => {
                let value = self.read8(bus, DS, self.regs[SI]);
                bus.output(self.regs[DX], value);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.clk(8);
            }
            _ => {
                let value = self.read16(bus, DS, self.regs[SI]);
                bus.output_word(self.regs[DX], value);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.clk(18);
            }
        }
    }

    /// A repeat prefix (0xF2, 0xF3; the V20's 0x64 and 0x65): its segment override, then the
    /// string instruction, repeated.
    pub(super) fn rep<B: Bus>(&mut self, bus: &mut B, kind: u8) {
        let next = self.fetch8(bus);
        let next = self.prefixes(bus, next);
        let string =
            matches!(next, 0xa4..=0xa7 | 0xaa..=0xaf) || (NEC && matches!(next, 0x6c..=0x6f));
        if !string {
            // Not a string instruction: it runs once.
            self.execute(bus, next);
            return;
        }
        self.repeat(bus, kind, next);
    }

    /// Takes the segment prefixes and the LOCKs from `op` on: the last segment counts. The opcode
    /// after them.
    pub(super) fn prefixes<B: Bus>(&mut self, bus: &mut B, mut op: u8) -> u8 {
        loop {
            if let Some(seg) = segment_prefix(op) {
                self.prefix = seg;
            } else if op != 0xf0 && (NEC || op != 0xf1) {
                return op;
            }
            self.clk(t::OVERRIDE);
            op = self.fetch8(bus);
        }
    }

    /// Repeats string instruction `op` under prefix `kind` while CX is not zero and the
    /// prefix's condition holds, for `REP_BUDGET` cycles at most; then the 8086 starts the
    /// instruction again at the next step (its prefixes counted again, as MAME's does at a new
    /// time slice), the V20 goes on with it (2 cycles, as MAME's).
    pub(super) fn repeat<B: Bus>(&mut self, bus: &mut B, kind: u8, op: u8) {
        self.clk(2);
        let compares = matches!(op, 0xa6 | 0xa7 | 0xae | 0xaf);
        let mut c = self.regs[CX];
        let start = self.clocks;
        while c != 0 {
            self.string_op(bus, op);
            c -= 1;
            if (compares && self.compared(kind)) || self.clocks - start >= REP_BUDGET {
                break;
            }
        }
        self.regs[CX] = c;
        if c == 0 {
            return;
        }
        if compares && self.compared(kind) {
            return;
        }
        if NEC {
            self.rep = Some(RepState {
                kind,
                op,
                prefix: self.prefix,
                ip: self.ip,
            });
        }
        self.ip = self.prev_ip;
    }

    /// Whether a comparison ends the repetition of a prefix.
    fn compared(&self, prefix: u8) -> bool {
        match prefix {
            0x64 => self.cf(),
            0x65 => !self.cf(),
            0xf2 => self.zf(),
            _ => !self.zf(),
        }
    }
}
