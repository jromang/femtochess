//! The Zilog Z80 as MAME models the NMOS part (and its clones, the East German U880 among them):
//! the CPU of Fidelity's Chess Challenger 7 and 10 (versions A and B), Voice Chess Challenger,
//! Sensory Chess Challenger 8 and Voice Sensory Chess Challenger, the Chess-Master, Chess-Master
//! Diamond, SC 2 and SLC 1 of the GDR, La Régence, Novag's Robot Adversary and Savant, Newcrest's
//! Chess 2001. Follows MAME's `src/devices/cpu/z80/` (`z80.cpp`, `z80.lst`; BSD-3-Clause,
//! copyright Juergen Buchmueller, Andrei I. Holub).
//!
//! - [`Cpu`]: the registers (the main and alternate sets, IX, IY, SP, PC, I, R), the hidden
//!   ones that show in the flags (WZ, also called MEMPTR, and Q, the latch SCF and CCF read),
//!   the interrupt flip-flops IFF1 and IFF2, the interrupt mode, the HALT state and the
//!   interrupt lines.
//! - [`Bus`]: the machine around it: memory, opcode fetches (M1) apart if the machine wants
//!   them, I/O ports (the full 16-bit address: B or A on the high byte), the interrupt
//!   acknowledge cycle (the data byte the interrupting device puts on the bus) and RETI, which
//!   the Z80 PIO and CTC of a daisy chain watch for.
//!
//! Every opcode runs, the undocumented ones as MAME runs them: the CB, ED, DD, FD, DDCB and
//! FDCB groups, IXH, IXL, IYH and IYL, SLL, the register copies of the DDCB shifts, the ED
//! mirrors of NEG, RETN and IM, `IN (C)` and `OUT (C),0`; the undocumented flags X (bit 3) and
//! Y (bit 5) everywhere, from WZ for `BIT n,(HL)` and from the address for `BIT n,(IX+d)`, from
//! PC's high byte when a block instruction repeats, from Q for SCF and CCF. A DD or FD prefix
//! that changes nothing runs as a 4-state NOP before its opcode; ED opcodes that do nothing are
//! 8-state NOPs.
//!
//! [`Cpu::step`] runs one instruction (or takes an interrupt, or idles one M1 cycle when
//! halted) and returns the clock cycles (T-states) it took, as MAME counts them without wait
//! states: 4 for an opcode fetch (the refresh included), 3 for a memory read or write, 4 for an
//! I/O cycle, plus the internal cycles. A machine runs its devices with them:
//!
//! ```text
//! let clocks = cpu.step(&mut bus);
//! bus.timer.clock(clocks);
//! cpu.set_irq(bus.timer.irq());
//! ```
//!
//! Interrupts: the INT line is a level ([`Cpu::set_irq`], or [`Cpu::hold_irq`] for MAME's
//! `HOLD_LINE`: asserted until acknowledged); it is taken before an instruction when IFF1 is
//! set, but never right after EI, nor between a prefix and its opcode. The NMI line latches on
//! its rising edge ([`Cpu::set_nmi`]). IM 0 runs the byte the bus supplies as MAME does: an RST
//! (0xff, RST 38h, when nothing drives the bus), a CALL or JP (their address read by two more
//! acknowledge cycles), EI or NOP. IM 1 calls 0x38; IM 2 calls the address at (I × 256 + the
//! byte supplied). A taken interrupt takes a step of its own: 11 states for an NMI, 13 for
//! IM 0 (RST) and IM 1, 19 for IM 2.
//!
//! Not modelled, as in MAME unless said: the WAIT and BUSREQ lines (a machine holds the CPU by
//! not stepping it), wait states the machine adds (MAME's `z80_set_m1_cycles` and the like; a
//! machine adds them to the clocks returned), the reset of the P/V flag when an interrupt
//! follows `LD A,I` or `LD A,R` (off in MAME too), the refresh address on the bus, and the CMOS
//! part's differences (`OUT (C),0` outputs 0 here, as on NMOS parts).

use super::Halt;

mod alu;
mod block;
mod exec;

/// The carry flag.
pub const CARRY: u8 = 0x01;
/// The subtract flag (N), set by subtractions for DAA.
pub const SUBTRACT: u8 = 0x02;
/// The parity / overflow flag (P/V): parity for logic, overflow for arithmetic, BC ≠ 0 for the
/// block transfers, IFF2 for `LD A,I` and `LD A,R`.
pub const PARITY: u8 = 0x04;
/// The undocumented flag X: bit 3.
pub const FLAG_X: u8 = 0x08;
/// The half-carry flag: a carry or borrow out of bit 3.
pub const HALF_CARRY: u8 = 0x10;
/// The undocumented flag Y: bit 5.
pub const FLAG_Y: u8 = 0x20;
/// The zero flag.
pub const ZERO: u8 = 0x40;
/// The sign flag: bit 7 of the result.
pub const SIGN: u8 = 0x80;

const CF: u8 = CARRY;
const NF: u8 = SUBTRACT;
const PF: u8 = PARITY;
const XF: u8 = FLAG_X;
const HF: u8 = HALF_CARRY;
const YF: u8 = FLAG_Y;
const ZF: u8 = ZERO;
const SF: u8 = SIGN;
const YXF: u8 = YF | XF;

/// The registers' places in `regs`: the order of the opcodes' register fields, with F where
/// `(HL)` would be (no opcode reaches F through the field).
const B: usize = 0;
const C: usize = 1;
const D: usize = 2;
const E: usize = 3;
const H: usize = 4;
const L: usize = 5;
const F: usize = 6;
const A: usize = 7;

/// What a step must see to before the next opcode fetch.
const ATTN_PREFIX: u8 = 0x01;
const ATTN_NMI: u8 = 0x02;
const ATTN_IRQ: u8 = 0x04;
const ATTN_AFTER_EI: u8 = 0x08;
const ATTN_HALT: u8 = 0x10;

/// The flag each condition code (bits 3–5 of the opcode, halved) tests: NZ/Z, NC/C, PO/PE,
/// P/M; an odd code wants it set.
const CONDITION_FLAGS: [u8; 4] = [ZF, CF, PF, SF];

/// What the CPU sees of its machine. The calls are monomorphised: a machine's bus is a plain
/// struct, its devices fields of it. Only memory is required: nothing on the I/O bus reads
/// 0xff, and an interrupt acknowledged with nothing on the bus reads 0xff too (RST 38h in
/// IM 0).
pub trait Bus {
    /// Reads memory: operands, data, the stack, the IM 2 vector table.
    fn read(&mut self, address: u16) -> u8;

    /// Writes memory.
    fn write(&mut self, address: u16, value: u8);

    /// Reads an opcode in an M1 cycle: the first byte of an instruction and each prefix (not
    /// the opcode of a DDCB or FDCB instruction, an ordinary read after its displacement).
    /// Memory by default.
    #[inline(always)]
    fn fetch(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    /// Reads an I/O port: the full address, C or the immediate operand on the low byte, B or A
    /// on the high one.
    fn input(&mut self, _port: u16) -> u8 {
        0xff
    }

    /// Writes an I/O port (the address as for [`Bus::input`]).
    fn output(&mut self, _port: u16, _value: u8) {}

    /// The interrupt acknowledge cycle (M1 with IORQ): the byte the interrupting device puts on
    /// the data bus, the IM 2 vector's low byte or the IM 0 opcode (and for an IM 0 CALL or JP,
    /// the address's low then high byte, read with two more calls). A daisy chain gives the
    /// vector of its highest device asking; a device that interrupts until acknowledged drops
    /// its request here.
    fn interrupt_ack(&mut self) -> u8 {
        0xff
    }

    /// RETI ran (any of its ED mirrors): the devices of a daisy chain end the interrupt they
    /// served.
    fn reti(&mut self) {}
}

/// A Z80: its registers and interrupt state. A clone is a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// B, C, D, E, H, L, F, A.
    regs: [u8; 8],
    af_alt: u16,
    bc_alt: u16,
    de_alt: u16,
    hl_alt: u16,
    ix: u16,
    iy: u16,
    sp: u16,
    pc: u16,
    /// The internal address register that shows in X and Y after `BIT n,(HL)` (MEMPTR).
    wz: u16,
    i: u8,
    /// R's counter: its low 7 bits count the M1 cycles.
    r: u8,
    /// R's bit 7, as `LD R,A` last set it.
    r7: u8,
    iff1: bool,
    iff2: bool,
    /// The interrupt mode: 0, 1 or 2.
    im: u8,
    halted: bool,
    /// Q as SCF and CCF read it, MAME's way: 0 when the instruction before changed the flags,
    /// X and Y otherwise.
    q: u8,
    /// Q of the instruction under way.
    qt: u8,
    nmi_line: bool,
    irq_line: bool,
    /// The INT line drops when the CPU acknowledges it.
    irq_hold: bool,
    /// ATTN_* bits: the next step looks at them before its opcode fetch.
    attention: u8,
    /// A DD or FD prefix fetched right after another: the next step's opcode.
    prefix: u8,
    cycles: u64,
}

impl Default for Cpu {
    fn default() -> Cpu {
        Cpu::new()
    }
}

impl Cpu {
    /// The CPU at power-on, as MAME starts it: the registers clear but for IX and IY (0xffff)
    /// and the zero flag; interrupts disabled, IM 0, PC 0.
    pub fn new() -> Cpu {
        let mut regs = [0; 8];
        regs[F] = ZF;
        Cpu {
            regs,
            af_alt: 0,
            bc_alt: 0,
            de_alt: 0,
            hl_alt: 0,
            ix: 0xffff,
            iy: 0xffff,
            sp: 0,
            pc: 0,
            wz: 0,
            i: 0,
            r: 0,
            r7: 0,
            iff1: false,
            iff2: false,
            im: 0,
            halted: false,
            q: 0,
            qt: 0,
            nmi_line: false,
            irq_line: false,
            irq_hold: false,
            attention: 0,
            prefix: 0,
            cycles: 0,
        }
    }

    /// The RESET line: PC, WZ, I and R to 0, interrupts disabled, IM 0, out of HALT; a pending
    /// NMI and the EI delay are forgotten. The other registers keep their contents, and the
    /// interrupt lines their levels. (MAME keeps the interrupt mode; the Z80 sets mode 0.)
    pub fn reset(&mut self) {
        self.pc = 0;
        self.wz = 0;
        self.i = 0;
        self.r = 0;
        self.r7 = 0;
        self.iff1 = false;
        self.iff2 = false;
        self.im = 0;
        self.halted = false;
        self.prefix = 0;
        self.attention &= ATTN_IRQ;
    }

    /// Sets the INT line: true while it is asserted (low on the pin). It is taken before an
    /// instruction while IFF1 is set, except right after EI and between a prefix and its
    /// opcode.
    pub fn set_irq(&mut self, asserted: bool) {
        self.irq_line = asserted;
        self.irq_hold = false;
        self.update_irq_attention();
    }

    /// Asserts the INT line until the CPU acknowledges the interrupt (MAME's `HOLD_LINE`): a
    /// timer that requests an interrupt and needs no clearing.
    pub fn hold_irq(&mut self) {
        self.irq_line = true;
        self.irq_hold = true;
        self.update_irq_attention();
    }

    /// Sets the NMI line: true while asserted. Its rising edge latches a non-maskable interrupt,
    /// taken before the next instruction (but not between a prefix and its opcode).
    pub fn set_nmi(&mut self, asserted: bool) {
        if asserted && !self.nmi_line {
            self.attention |= ATTN_NMI;
        }
        self.nmi_line = asserted;
    }

    fn update_irq_attention(&mut self) {
        if self.irq_line {
            self.attention |= ATTN_IRQ;
        } else {
            self.attention &= !ATTN_IRQ;
        }
    }

    /// Runs one instruction, or takes a pending interrupt, or idles an M1 cycle while halted,
    /// and returns the clock cycles (T-states) it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let clocks = if self.attention == 0 {
            let op = self.fetch_op(bus);
            self.execute(bus, op)
        } else {
            self.service(bus)
        };
        self.cycles += u64::from(clocks);
        clocks
    }

    /// A step with something to see to first: a prefix to finish, an interrupt, the EI delay,
    /// HALT.
    #[inline(never)]
    fn service<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.attention & ATTN_PREFIX != 0 {
            self.attention &= !ATTN_PREFIX;
            return self.execute(bus, self.prefix);
        }
        if self.attention & ATTN_NMI != 0 {
            self.attention &= !(ATTN_NMI | ATTN_AFTER_EI);
            return self.take_nmi(bus);
        }
        if self.attention & (ATTN_IRQ | ATTN_AFTER_EI) == ATTN_IRQ && self.iff1 {
            return self.take_irq(bus);
        }
        self.attention &= !ATTN_AFTER_EI;
        if self.halted {
            // An M1 cycle at the byte after HALT, its opcode ignored.
            self.fetch_op(bus);
            self.pc = self.pc.wrapping_sub(1);
            return 4;
        }
        let op = self.fetch_op(bus);
        self.execute(bus, op)
    }

    fn leave_halt(&mut self) {
        self.halted = false;
        self.attention &= !ATTN_HALT;
    }

    fn take_nmi<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.leave_halt();
        self.iff1 = false;
        self.r = self.r.wrapping_add(1);
        self.push(bus, self.pc);
        self.pc = 0x0066;
        self.wz = self.pc;
        11
    }

    fn take_irq<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.leave_halt();
        self.iff1 = false;
        self.iff2 = false;
        self.r = self.r.wrapping_add(1);
        let vector = bus.interrupt_ack();
        if self.irq_hold {
            self.set_irq(false);
        }
        let clocks = match self.im {
            2 => {
                self.push(bus, self.pc);
                let address = u16::from_be_bytes([self.i, vector]);
                self.pc = self.read16(bus, address);
                19
            }
            1 => {
                self.push(bus, self.pc);
                self.pc = 0x0038;
                13
            }
            _ => match vector {
                0xcd => {
                    let low = bus.interrupt_ack();
                    let high = bus.interrupt_ack();
                    self.push(bus, self.pc);
                    self.pc = u16::from_le_bytes([low, high]);
                    19
                }
                0xc3 => {
                    let low = bus.interrupt_ack();
                    let high = bus.interrupt_ack();
                    self.pc = u16::from_le_bytes([low, high]);
                    12
                }
                _ if vector & 0xc7 == 0xc7 => {
                    self.push(bus, self.pc);
                    self.pc = u16::from(vector & 0x38);
                    13
                }
                0xfb => {
                    self.ei();
                    6
                }
                // NOP, or an opcode MAME does not run in IM 0.
                _ => 2,
            },
        };
        self.wz = self.pc;
        clocks
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// The program counter.
    pub fn pc(&self) -> u16 {
        self.pc
    }

    /// Sets the program counter (a machine that starts its program elsewhere than 0).
    pub fn set_pc(&mut self, pc: u16) {
        self.pc = pc;
    }

    /// The stack pointer.
    pub fn sp(&self) -> u16 {
        self.sp
    }

    /// Sets the stack pointer.
    pub fn set_sp(&mut self, sp: u16) {
        self.sp = sp;
    }

    /// The accumulator.
    pub fn a(&self) -> u8 {
        self.regs[A]
    }

    /// The flags: [`SIGN`], [`ZERO`], [`FLAG_Y`], [`HALF_CARRY`], [`FLAG_X`], [`PARITY`],
    /// [`SUBTRACT`], [`CARRY`].
    pub fn f(&self) -> u8 {
        self.regs[F]
    }

    /// Register B.
    pub fn b(&self) -> u8 {
        self.regs[B]
    }

    /// Register C.
    pub fn c(&self) -> u8 {
        self.regs[C]
    }

    /// Register D.
    pub fn d(&self) -> u8 {
        self.regs[D]
    }

    /// Register E.
    pub fn e(&self) -> u8 {
        self.regs[E]
    }

    /// Register H.
    pub fn h(&self) -> u8 {
        self.regs[H]
    }

    /// Register L.
    pub fn l(&self) -> u8 {
        self.regs[L]
    }

    /// The pair AF.
    pub fn af(&self) -> u16 {
        u16::from_be_bytes([self.regs[A], self.regs[F]])
    }

    /// The pair BC.
    pub fn bc(&self) -> u16 {
        u16::from_be_bytes([self.regs[B], self.regs[C]])
    }

    /// The pair DE.
    pub fn de(&self) -> u16 {
        u16::from_be_bytes([self.regs[D], self.regs[E]])
    }

    /// The pair HL.
    pub fn hl(&self) -> u16 {
        u16::from_be_bytes([self.regs[H], self.regs[L]])
    }

    /// Sets AF (the flags as `POP AF` sets them).
    pub fn set_af(&mut self, value: u16) {
        [self.regs[A], self.regs[F]] = value.to_be_bytes();
    }

    /// Sets BC.
    pub fn set_bc(&mut self, value: u16) {
        [self.regs[B], self.regs[C]] = value.to_be_bytes();
    }

    /// Sets DE.
    pub fn set_de(&mut self, value: u16) {
        [self.regs[D], self.regs[E]] = value.to_be_bytes();
    }

    /// Sets HL.
    pub fn set_hl(&mut self, value: u16) {
        [self.regs[H], self.regs[L]] = value.to_be_bytes();
    }

    /// The alternate AF'.
    pub fn af_alt(&self) -> u16 {
        self.af_alt
    }

    /// The alternate BC'.
    pub fn bc_alt(&self) -> u16 {
        self.bc_alt
    }

    /// The alternate DE'.
    pub fn de_alt(&self) -> u16 {
        self.de_alt
    }

    /// The alternate HL'.
    pub fn hl_alt(&self) -> u16 {
        self.hl_alt
    }

    /// The index register IX.
    pub fn ix(&self) -> u16 {
        self.ix
    }

    /// Sets IX.
    pub fn set_ix(&mut self, value: u16) {
        self.ix = value;
    }

    /// The index register IY.
    pub fn iy(&self) -> u16 {
        self.iy
    }

    /// Sets IY.
    pub fn set_iy(&mut self, value: u16) {
        self.iy = value;
    }

    /// The interrupt vector register I.
    pub fn i(&self) -> u8 {
        self.i
    }

    /// Sets I.
    pub fn set_i(&mut self, value: u8) {
        self.i = value;
    }

    /// The refresh register R: bit 7 as last loaded, bits 0–6 counting the M1 cycles.
    pub fn r(&self) -> u8 {
        (self.r & 0x7f) | self.r7
    }

    /// Sets R (as `LD R,A` does).
    pub fn set_r(&mut self, value: u8) {
        self.r = value;
        self.r7 = value & 0x80;
    }

    /// WZ, the internal address register (MEMPTR).
    pub fn wz(&self) -> u16 {
        self.wz
    }

    /// The interrupt flip-flop IFF1: maskable interrupts enabled.
    pub fn iff1(&self) -> bool {
        self.iff1
    }

    /// The interrupt flip-flop IFF2: IFF1's copy kept during an NMI, restored by RETN.
    pub fn iff2(&self) -> bool {
        self.iff2
    }

    /// The interrupt mode: 0, 1 or 2.
    pub fn im(&self) -> u8 {
        self.im
    }

    /// Sets the interrupt mode (0, 1 or 2) as IM does.
    pub fn set_im(&mut self, mode: u8) {
        self.im = mode.min(2);
    }

    /// Enables or disables maskable interrupts as EI (without its delay) and DI do.
    pub fn set_interrupts_enabled(&mut self, enabled: bool) {
        self.iff1 = enabled;
impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

        self.iff2 = enabled;
    }

    /// The CPU is halted: it idles until an interrupt or a reset.
    pub fn halted(&self) -> bool {
        self.halted
    }

    // ---- bus cycles ----

    /// An M1 cycle: the opcode at PC; R counts it and Q passes to the new instruction.
    #[inline(always)]
    fn fetch_op<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let op = bus.fetch(self.pc);
        self.pc = self.pc.wrapping_add(1);
        self.r = self.r.wrapping_add(1);
        self.q = self.qt;
        self.qt = YXF;
        op
    }

    /// The operand byte at PC.
    #[inline(always)]
    fn arg<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    #[inline(always)]
    fn arg16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = self.arg(bus);
        let high = self.arg(bus);
        u16::from_le_bytes([low, high])
    }

    #[inline(always)]
    fn read16<B: Bus>(&mut self, bus: &mut B, address: u16) -> u16 {
        let low = bus.read(address);
        let high = bus.read(address.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    #[inline(always)]
    fn write16<B: Bus>(&mut self, bus: &mut B, address: u16, value: u16) {
        let [low, high] = value.to_le_bytes();
        bus.write(address, low);
        bus.write(address.wrapping_add(1), high);
    }

    /// Pushes the high byte, then the low one.
    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, high);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, low);
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let high = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([low, high])
    }

    /// `EX (SP),rr`: returns the word on the stack, replaced by `value`.
    #[inline(always)]
    fn exchange_stack<B: Bus>(&mut self, bus: &mut B, value: u16) -> u16 {
        let low = bus.read(self.sp);
        let high = bus.read(self.sp.wrapping_add(1));
        let [new_low, new_high] = value.to_le_bytes();
        bus.write(self.sp.wrapping_add(1), new_high);
        bus.write(self.sp, new_low);
        let word = u16::from_le_bytes([low, high]);
        self.wz = word;
        word
    }

    // ---- registers ----

    /// BC, DE, HL or SP by the pair field (bits 4–5 of the opcode).
    #[inline(always)]
    fn pair(&self, n: u8) -> u16 {
        match n & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    #[inline(always)]
    fn set_pair(&mut self, n: u8, value: u16) {
        match n & 3 {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_hl(value),
            _ => self.sp = value,
        }
    }

    /// The register at field `n`, with IXH or IYH for H and IXL or IYL for L.
    #[inline(always)]
    fn index_reg(&self, n: u8, xy: u16) -> u8 {
        match n & 7 {
            4 => (xy >> 8) as u8,
            5 => xy as u8,
            n => self.regs[usize::from(n)],
        }
    }

    #[inline(always)]
    fn set_index_reg(&mut self, n: u8, xy: &mut u16, value: u8) {
        match n & 7 {
            4 => *xy = (*xy & 0x00ff) | u16::from(value) << 8,
            5 => *xy = (*xy & 0xff00) | u16::from(value),
            n => self.regs[usize::from(n)] = value,
        }
    }

    /// Condition code `cc` (0 to 7: NZ, Z, NC, C, PO, PE, P, M).
    #[inline(always)]
    fn condition(&self, cc: u8) -> bool {
        let set = self.regs[F] & CONDITION_FLAGS[usize::from((cc >> 1) & 3)] != 0;
        set == (cc & 1 != 0)
    }

    /// New flags from an instruction that changes them (Q follows).
    #[inline(always)]
    fn set_flags(&mut self, flags: u8) {
        self.regs[F] = flags;
        self.qt = 0;
    }

    fn ei(&mut self) {
        self.iff1 = true;
        self.iff2 = true;
        self.attention |= ATTN_AFTER_EI;
    }

    #[inline(always)]
    fn jump_relative(&mut self, offset: u8) {
        self.pc = self.pc.wrapping_add(offset as i8 as u16);
        self.wz = self.pc;
    }
}

#[cfg(test)]
mod tests;
