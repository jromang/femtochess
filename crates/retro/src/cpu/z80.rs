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

/// S, Z, Y and X of a byte, with P (even parity) or without.
const fn flag_table(parity: bool) -> [u8; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let value = i as u8;
        let mut flags = value & (SF | YF | XF);
        if value == 0 {
            flags |= ZF;
        }
        if parity && value.count_ones().is_multiple_of(2) {
            flags |= PF;
        }
        table[i] = flags;
        i += 1;
    }
    table
}

static SZ53: [u8; 256] = flag_table(false);
static SZ53P: [u8; 256] = flag_table(true);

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

    // ---- arithmetic and logic ----

    #[inline(always)]
    fn add8(&mut self, value: u8, carry: u8) {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let result = a + v + u32::from(carry);
        let flags = SZ53[(result & 0xff) as usize]
            | ((result >> 8) as u8 & CF)
            | ((a ^ v ^ result) as u8 & HF)
            | ((((a ^ result) & (v ^ result)) >> 5) as u8 & PF);
        self.regs[A] = result as u8;
        self.set_flags(flags);
    }

    /// A − value − carry: the result, the flags set (X and Y from the result).
    #[inline(always)]
    fn sub8(&mut self, value: u8, carry: u8) -> u8 {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let result = a.wrapping_sub(v).wrapping_sub(u32::from(carry));
        let flags = SZ53[(result & 0xff) as usize]
            | NF
            | ((result >> 8) as u8 & CF)
            | ((a ^ v ^ result) as u8 & HF)
            | ((((a ^ v) & (a ^ result)) >> 5) as u8 & PF);
        self.set_flags(flags);
        result as u8
    }

    /// One of the eight operations of the ALU block (bits 3–5 of the opcode) on A.
    #[inline(always)]
    fn alu(&mut self, operation: u8, value: u8) {
        match operation & 7 {
            0 => self.add8(value, 0),
            1 => self.add8(value, self.regs[F] & CF),
            2 => self.regs[A] = self.sub8(value, 0),
            3 => self.regs[A] = self.sub8(value, self.regs[F] & CF),
            4 => {
                self.regs[A] &= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])] | HF);
            }
            5 => {
                self.regs[A] ^= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])]);
            }
            6 => {
                self.regs[A] |= value;
                self.set_flags(SZ53P[usize::from(self.regs[A])]);
            }
            _ => {
                // CP: X and Y from the operand.
                self.sub8(value, 0);
                self.regs[F] = (self.regs[F] & !YXF) | (value & YXF);
            }
        }
    }

    #[inline(always)]
    fn inc8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let mut flags = (self.regs[F] & CF) | SZ53[usize::from(result)];
        if result == 0x80 {
            flags |= PF;
        }
        if result & 0x0f == 0 {
            flags |= HF;
        }
        self.set_flags(flags);
        result
    }

    #[inline(always)]
    fn dec8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let mut flags = (self.regs[F] & CF) | SZ53[usize::from(result)] | NF;
        if result == 0x7f {
            flags |= PF;
        }
        if result & 0x0f == 0x0f {
            flags |= HF;
        }
        self.set_flags(flags);
        result
    }

    /// `ADD rr,rr'`: S, Z and P/V kept.
    #[inline(always)]
    fn add16(&mut self, a: u16, b: u16) -> u16 {
        self.wz = a.wrapping_add(1);
        let (a, b) = (u32::from(a), u32::from(b));
        let result = a + b;
        let flags = (self.regs[F] & (SF | ZF | PF))
            | ((result >> 8) as u8 & YXF)
            | (((a ^ b ^ result) >> 8) as u8 & HF)
            | ((result >> 16) as u8 & CF);
        self.set_flags(flags);
        result as u16
    }

    /// `ADC HL,rr` and `SBC HL,rr`.
    fn adc_sbc16(&mut self, value: u16, subtract: bool) {
        let hl = u32::from(self.hl());
        self.wz = self.hl().wrapping_add(1);
        let v = u32::from(value);
        let carry = u32::from(self.regs[F] & CF);
        let (result, overflow, n) = if subtract {
            let result = hl.wrapping_sub(v).wrapping_sub(carry);
            (result, (v ^ hl) & (hl ^ result) & 0x8000, NF)
        } else {
            let result = hl + v + carry;
            (result, !(v ^ hl) & (v ^ result) & 0x8000, 0)
        };
        let mut flags = ((result >> 8) as u8 & (SF | YXF))
            | (((hl ^ v ^ result) >> 8) as u8 & HF)
            | ((result >> 16) as u8 & CF)
            | n;
        if result & 0xffff == 0 {
            flags |= ZF;
        }
        if overflow != 0 {
            flags |= PF;
        }
        self.set_hl(result as u16);
        self.set_flags(flags);
    }

    fn daa(&mut self) {
        let a = self.regs[A];
        let f = self.regs[F];
        let mut adjust = 0;
        if f & HF != 0 || a & 0x0f > 9 {
            adjust |= 0x06;
        }
        let carry = f & CF != 0 || a > 0x99;
        if carry {
            adjust |= 0x60;
        }
        let result = if f & NF != 0 {
            a.wrapping_sub(adjust)
        } else {
            a.wrapping_add(adjust)
        };
        let flags = (f & NF) | SZ53P[usize::from(result)] | ((a ^ result) & HF) | u8::from(carry);
        self.regs[A] = result;
        self.set_flags(flags);
    }

    /// RLCA, RRCA, RLA, RRA: S, Z and P kept.
    #[inline(always)]
    fn rotate_a(&mut self, result: u8, carry: u8) {
        self.regs[A] = result;
        let flags = (self.regs[F] & (SF | ZF | PF)) | (result & YXF) | carry;
        self.set_flags(flags);
    }

    /// SCF and CCF: X and Y from A ORed with the flags unless the instruction before changed
    /// them (Q).
    #[inline(always)]
    fn set_carry(&mut self, carry: bool, half: bool) {
        let f = self.regs[F];
        let yx = ((f & self.q) | self.regs[A]) & YXF;
        let flags = (f & (SF | ZF | PF)) | yx | if half { HF } else { 0 } | u8::from(carry);
        self.set_flags(flags);
    }

    /// The CB group's shifts and rotations (bits 3–5): RLC, RRC, RL, RR, SLA, SRA, SLL, SRL.
    #[inline(always)]
    fn shift(&mut self, operation: u8, value: u8) -> u8 {
        let carry_in = self.regs[F] & CF;
        let (result, carry) = match operation & 7 {
            0 => (value.rotate_left(1), value >> 7),
            1 => (value.rotate_right(1), value & 1),
            2 => ((value << 1) | carry_in, value >> 7),
            3 => ((value >> 1) | (carry_in << 7), value & 1),
            4 => (value << 1, value >> 7),
            5 => ((value >> 1) | (value & 0x80), value & 1),
            6 => ((value << 1) | 1, value >> 7),
            _ => (value >> 1, value & 1),
        };
        self.set_flags(SZ53P[usize::from(result)] | carry);
        result
    }

    /// `BIT n`: X and Y from `yx` (the register, WZ's high byte, or the address's high byte).
    #[inline(always)]
    fn bit(&mut self, n: u8, value: u8, yx: u8) {
        let tested = value & (1 << (n & 7));
        let mut flags = (self.regs[F] & CF) | HF | (yx & YXF) | (tested & SF);
        if tested == 0 {
            flags |= ZF | PF;
        }
        self.set_flags(flags);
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

    // ---- block instructions ----

    /// LDI (`step` 1) or LDD (0xffff).
    fn block_load<B: Bus>(&mut self, bus: &mut B, step: u16) {
        let hl = self.hl();
        let de = self.de();
        let value = bus.read(hl);
        bus.write(de, value);
        self.set_hl(hl.wrapping_add(step));
        self.set_de(de.wrapping_add(step));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let n = self.regs[A].wrapping_add(value);
        let mut flags = (self.regs[F] & (SF | ZF | CF)) | (n & XF) | ((n << 4) & YF);
        if bc != 0 {
            flags |= PF;
        }
        self.set_flags(flags);
    }

    /// CPI or CPD: returns whether A matched.
    fn block_compare<B: Bus>(&mut self, bus: &mut B, step: u16) -> bool {
        let hl = self.hl();
        let value = bus.read(hl);
        self.wz = self.wz.wrapping_add(step);
        self.set_hl(hl.wrapping_add(step));
        let bc = self.bc().wrapping_sub(1);
        self.set_bc(bc);
        let a = self.regs[A];
        let result = a.wrapping_sub(value);
        let half = (a ^ value ^ result) & HF;
        let n = if half != 0 {
            result.wrapping_sub(1)
        } else {
            result
        };
        let mut flags = (self.regs[F] & CF)
            | (SZ53[usize::from(result)] & (SF | ZF))
            | half
            | (n & XF)
            | ((n << 4) & YF)
            | NF;
        if bc != 0 {
            flags |= PF;
        }
        self.set_flags(flags);
        result == 0
    }

    /// The flags of INI, IND, OUTI and OUTD: `value` moved, `t` the sum of its quirk.
    fn block_io_flags(&mut self, value: u8, t: u32) {
        let b = self.regs[B];
        let mut flags = SZ53[usize::from(b)] | ((value >> 6) & NF);
        if t > 0xff {
            flags |= HF | CF;
        }
        flags |= SZ53P[usize::from((t as u8 & 7) ^ b)] & PF;
        self.set_flags(flags);
    }

    /// INI or IND: returns the byte moved.
    fn block_in<B: Bus>(&mut self, bus: &mut B, step: u16) -> u8 {
        let bc = self.bc();
        let value = bus.input(bc);
        self.wz = bc.wrapping_add(step);
        self.regs[B] = self.regs[B].wrapping_sub(1);
        let hl = self.hl();
        bus.write(hl, value);
        self.set_hl(hl.wrapping_add(step));
        let c = self.regs[C].wrapping_add(step as u8);
        self.block_io_flags(value, u32::from(c) + u32::from(value));
        value
    }

    /// OUTI or OUTD: returns the byte moved.
    fn block_out<B: Bus>(&mut self, bus: &mut B, step: u16) -> u8 {
        let hl = self.hl();
        let value = bus.read(hl);
        self.regs[B] = self.regs[B].wrapping_sub(1);
        let bc = self.bc();
        self.wz = bc.wrapping_add(step);
        bus.output(bc, value);
        self.set_hl(hl.wrapping_add(step));
        self.block_io_flags(value, u32::from(self.regs[L]) + u32::from(value));
        value
    }

    /// LDIR, LDDR, CPIR, CPDR going round again: back to the instruction, X and Y from its
    /// address's high byte.
    fn block_repeat(&mut self) -> u32 {
        self.pc = self.pc.wrapping_sub(2);
        self.wz = self.pc.wrapping_add(1);
        self.regs[F] = (self.regs[F] & !YXF) | ((self.pc >> 8) as u8 & YXF);
        21
    }

    /// INIR, INDR, OTIR, OTDR going round again: their flags then differ.
    fn block_io_repeat(&mut self, value: u8) -> u32 {
        self.pc = self.pc.wrapping_sub(2);
        let b = self.regs[B];
        let mut f = (self.regs[F] & !YXF) | ((self.pc >> 8) as u8 & YXF);
        let parity = f & PF;
        let bits = if f & CF != 0 {
            f &= !HF;
            if value & 0x80 != 0 {
                if b & 0x0f == 0 {
                    f |= HF;
                }
                b.wrapping_sub(1) & 7
            } else {
                if b & 0x0f == 0x0f {
                    f |= HF;
                }
                b.wrapping_add(1) & 7
            }
        } else {
            b & 7
        };
        let even = SZ53P[usize::from(bits)] & PF;
        self.regs[F] = (f & !PF) | (!(parity ^ even) & PF);
        21
    }

    // ---- instructions ----

    /// Runs the instruction of opcode `op`, fetched: returns its clock cycles, the fetch's
    /// among them.
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        match op {
            // NOP
            0x00 => 4,
            // LD rr,nn
            0x01 | 0x11 | 0x21 | 0x31 => {
                let value = self.arg16(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // LD (BC),A; LD (DE),A
            0x02 | 0x12 => {
                let address = self.pair(op >> 4);
                let a = self.regs[A];
                bus.write(address, a);
                self.wz = u16::from_be_bytes([a, (address as u8).wrapping_add(1)]);
                7
            }
            // INC rr
            0x03 | 0x13 | 0x23 | 0x33 => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_add(1));
                6
            }
            // DEC rr
            0x0b | 0x1b | 0x2b | 0x3b => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_sub(1));
                6
            }
            // INC r
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x3c => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.inc8(self.regs[r]);
                4
            }
            // DEC r
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x3d => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.dec8(self.regs[r]);
                4
            }
            // INC (HL)
            0x34 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.inc8(value);
                bus.write(hl, value);
                11
            }
            // DEC (HL)
            0x35 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.dec8(value);
                bus.write(hl, value);
                11
            }
            // LD r,n
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e => {
                self.regs[usize::from((op >> 3) & 7)] = self.arg(bus);
                7
            }
            // LD (HL),n
            0x36 => {
                let value = self.arg(bus);
                bus.write(self.hl(), value);
                10
            }
            // RLCA
            0x07 => {
                let a = self.regs[A];
                self.rotate_a(a.rotate_left(1), a >> 7);
                4
            }
            // RRCA
            0x0f => {
                let a = self.regs[A];
                self.rotate_a(a.rotate_right(1), a & 1);
                4
            }
            // RLA
            0x17 => {
                let a = self.regs[A];
                self.rotate_a((a << 1) | (self.regs[F] & CF), a >> 7);
                4
            }
            // RRA
            0x1f => {
                let a = self.regs[A];
                self.rotate_a((a >> 1) | (self.regs[F] << 7), a & 1);
                4
            }
            // EX AF,AF'
            0x08 => {
                let af = self.af();
                self.set_af(self.af_alt);
                self.af_alt = af;
                4
            }
            // ADD HL,rr
            0x09 | 0x19 | 0x29 | 0x39 => {
                let value = self.add16(self.hl(), self.pair(op >> 4));
                self.set_hl(value);
                11
            }
            // LD A,(BC); LD A,(DE)
            0x0a | 0x1a => {
                let address = self.pair(op >> 4);
                self.regs[A] = bus.read(address);
                self.wz = address.wrapping_add(1);
                7
            }
            // DJNZ e
            0x10 => {
                let offset = self.arg(bus);
                self.regs[B] = self.regs[B].wrapping_sub(1);
                if self.regs[B] != 0 {
                    self.jump_relative(offset);
                    13
                } else {
                    8
                }
            }
            // JR e
            0x18 => {
                let offset = self.arg(bus);
                self.jump_relative(offset);
                12
            }
            // JR NZ/Z/NC/C,e
            0x20 | 0x28 | 0x30 | 0x38 => {
                let offset = self.arg(bus);
                if self.condition((op >> 3) & 3) {
                    self.jump_relative(offset);
                    12
                } else {
                    7
                }
            }
            // LD (nn),HL
            0x22 => {
                let address = self.arg16(bus);
                self.write16(bus, address, self.hl());
                self.wz = address.wrapping_add(1);
                16
            }
            // LD HL,(nn)
            0x2a => {
                let address = self.arg16(bus);
                let value = self.read16(bus, address);
                self.set_hl(value);
                self.wz = address.wrapping_add(1);
                16
            }
            // LD (nn),A
            0x32 => {
                let address = self.arg16(bus);
                let a = self.regs[A];
                bus.write(address, a);
                self.wz = u16::from_be_bytes([a, (address as u8).wrapping_add(1)]);
                13
            }
            // LD A,(nn)
            0x3a => {
                let address = self.arg16(bus);
                self.regs[A] = bus.read(address);
                self.wz = address.wrapping_add(1);
                13
            }
            // DAA
            0x27 => {
                self.daa();
                4
            }
            // CPL: Q is left alone, as in MAME.
            0x2f => {
                let a = !self.regs[A];
                self.regs[A] = a;
                self.regs[F] = (self.regs[F] & (SF | ZF | PF | CF)) | (a & YXF) | HF | NF;
                4
            }
            // SCF
            0x37 => {
                self.set_carry(true, false);
                4
            }
            // CCF
            0x3f => {
                let carry = self.regs[F] & CF != 0;
                self.set_carry(!carry, carry);
                4
            }
            // HALT: the PC stays on the next instruction.
            0x76 => {
                self.halted = true;
                self.attention |= ATTN_HALT;
                4
            }
            // LD r,r'; LD r,(HL); LD (HL),r
            0x40..=0x7f => {
                let destination = usize::from((op >> 3) & 7);
                let source = usize::from(op & 7);
                if source == 6 {
                    self.regs[destination] = bus.read(self.hl());
                    7
                } else if destination == 6 {
                    bus.write(self.hl(), self.regs[source]);
                    7
                } else {
                    self.regs[destination] = self.regs[source];
                    4
                }
            }
            // ADD, ADC, SUB, SBC, AND, XOR, OR, CP with r or (HL)
            0x80..=0xbf => {
                let source = usize::from(op & 7);
                if source == 6 {
                    let value = bus.read(self.hl());
                    self.alu(op >> 3, value);
                    7
                } else {
                    self.alu(op >> 3, self.regs[source]);
                    4
                }
            }
            // RET cc
            0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
                if self.condition(op >> 3) {
                    self.pc = self.pop(bus);
                    self.wz = self.pc;
                    11
                } else {
                    5
                }
            }
            // POP BC, DE, HL
            0xc1 | 0xd1 | 0xe1 => {
                let value = self.pop(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // POP AF
            0xf1 => {
                let value = self.pop(bus);
                self.set_af(value);
                10
            }
            // JP cc,nn
            0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => {
                let address = self.arg16(bus);
                self.wz = address;
                if self.condition(op >> 3) {
                    self.pc = address;
                }
                10
            }
            // JP nn
            0xc3 => {
                self.pc = self.arg16(bus);
                self.wz = self.pc;
                10
            }
            // CALL cc,nn
            0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
                let address = self.arg16(bus);
                self.wz = address;
                if self.condition(op >> 3) {
                    self.push(bus, self.pc);
                    self.pc = address;
                    17
                } else {
                    10
                }
            }
            // PUSH BC, DE, HL
            0xc5 | 0xd5 | 0xe5 => {
                self.push(bus, self.pair(op >> 4));
                11
            }
            // PUSH AF
            0xf5 => {
                self.push(bus, self.af());
                11
            }
            // ADD, ADC, SUB, SBC, AND, XOR, OR, CP with n
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let value = self.arg(bus);
                self.alu(op >> 3, value);
                7
            }
            // RST p
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                self.push(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                self.wz = self.pc;
                11
            }
            // RET
            0xc9 => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                10
            }
            0xcb => self.prefix_cb(bus),
            // CALL nn
            0xcd => {
                let address = self.arg16(bus);
                self.wz = address;
                self.push(bus, self.pc);
                self.pc = address;
                17
            }
            // OUT (n),A
            0xd3 => {
                let n = self.arg(bus);
                let a = self.regs[A];
                bus.output(u16::from_be_bytes([a, n]), a);
                self.wz = u16::from_be_bytes([a, n.wrapping_add(1)]);
                11
            }
            // EXX
            0xd9 => {
                let (bc, de, hl) = (self.bc(), self.de(), self.hl());
                self.set_bc(self.bc_alt);
                self.set_de(self.de_alt);
                self.set_hl(self.hl_alt);
                (self.bc_alt, self.de_alt, self.hl_alt) = (bc, de, hl);
                4
            }
            // IN A,(n)
            0xdb => {
                let n = self.arg(bus);
                let port = u16::from_be_bytes([self.regs[A], n]);
                self.regs[A] = bus.input(port);
                self.wz = port.wrapping_add(1);
                11
            }
            0xdd => self.prefix_index(bus, false),
            // EX (SP),HL
            0xe3 => {
                let value = self.exchange_stack(bus, self.hl());
                self.set_hl(value);
                19
            }
            // JP (HL)
            0xe9 => {
                self.pc = self.hl();
                4
            }
            // EX DE,HL
            0xeb => {
                let de = self.de();
                self.set_de(self.hl());
                self.set_hl(de);
                4
            }
            0xed => self.prefix_ed(bus),
            // DI
            0xf3 => {
                self.iff1 = false;
                self.iff2 = false;
                4
            }
            // LD SP,HL
            0xf9 => {
                self.sp = self.hl();
                6
            }
            // EI
            0xfb => {
                self.ei();
                4
            }
            0xfd => self.prefix_index(bus, true),
        }
    }

    /// The CB group: shifts, rotations, BIT, RES and SET on r or (HL).
    fn prefix_cb<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch_op(bus);
        let n = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if r == 6 {
            let hl = self.hl();
            let value = bus.read(hl);
            let result = match op >> 6 {
                0 => self.shift(n, value),
                1 => {
                    self.bit(n, value, (self.wz >> 8) as u8);
                    return 12;
                }
                2 => value & !(1 << n),
                _ => value | (1 << n),
            };
            bus.write(hl, result);
            15
        } else {
            let value = self.regs[r];
            self.regs[r] = match op >> 6 {
                0 => self.shift(n, value),
                1 => {
                    self.bit(n, value, value);
                    value
                }
                2 => value & !(1 << n),
                _ => value | (1 << n),
            };
            8
        }
    }

    /// The DD (IX) or FD (IY) group: the instructions that use HL with IX or IY instead, H and
    /// L with the index register's halves, (HL) with (IX+d); the others run as they would
    /// without the prefix, 4 cycles later.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn prefix_index<B: Bus>(&mut self, bus: &mut B, iy: bool) -> u32 {
        let op = self.fetch_op(bus);
        let mut xy = if iy { self.iy } else { self.ix };
        let clocks = match op {
            // ADD xy,rr
            0x09 | 0x19 | 0x29 | 0x39 => {
                let value = if op == 0x29 { xy } else { self.pair(op >> 4) };
                xy = self.add16(xy, value);
                15
            }
            // LD xy,nn
            0x21 => {
                xy = self.arg16(bus);
                14
            }
            // LD (nn),xy
            0x22 => {
                let address = self.arg16(bus);
                self.write16(bus, address, xy);
                self.wz = address.wrapping_add(1);
                20
            }
            // INC xy
            0x23 => {
                xy = xy.wrapping_add(1);
                10
            }
            // DEC xy
            0x2b => {
                xy = xy.wrapping_sub(1);
                10
            }
            // LD xy,(nn)
            0x2a => {
                let address = self.arg16(bus);
                xy = self.read16(bus, address);
                self.wz = address.wrapping_add(1);
                20
            }
            // INC xyh, xyl
            0x24 | 0x2c => {
                let value = self.index_reg(op >> 3, xy);
                let value = self.inc8(value);
                self.set_index_reg(op >> 3, &mut xy, value);
                8
            }
            // DEC xyh, xyl
            0x25 | 0x2d => {
                let value = self.index_reg(op >> 3, xy);
                let value = self.dec8(value);
                self.set_index_reg(op >> 3, &mut xy, value);
                8
            }
            // LD xyh,n; LD xyl,n
            0x26 | 0x2e => {
                let value = self.arg(bus);
                self.set_index_reg(op >> 3, &mut xy, value);
                11
            }
            // INC (xy+d)
            0x34 => {
                let address = self.displace(bus, xy);
                let value = bus.read(address);
                let value = self.inc8(value);
                bus.write(address, value);
                23
            }
            // DEC (xy+d)
            0x35 => {
                let address = self.displace(bus, xy);
                let value = bus.read(address);
                let value = self.dec8(value);
                bus.write(address, value);
                23
            }
            // LD (xy+d),n
            0x36 => {
                let address = self.displace(bus, xy);
                let value = self.arg(bus);
                bus.write(address, value);
                19
            }
            // HALT
            0x76 => return 4 + self.execute(bus, op),
            // LD r,r' with xyh and xyl; LD r,(xy+d); LD (xy+d),r (H and L themselves)
            0x40..=0x7f => {
                let destination = (op >> 3) & 7;
                let source = op & 7;
                if source == 6 {
                    let address = self.displace(bus, xy);
                    self.regs[usize::from(destination)] = bus.read(address);
                    19
                } else if destination == 6 {
                    let address = self.displace(bus, xy);
                    bus.write(address, self.regs[usize::from(source)]);
                    19
                } else {
                    let value = self.index_reg(source, xy);
                    self.set_index_reg(destination, &mut xy, value);
                    8
                }
            }
            // The ALU with xyh, xyl or (xy+d)
            0x80..=0xbf => {
                if op & 7 == 6 {
                    let address = self.displace(bus, xy);
                    let value = bus.read(address);
                    self.alu(op >> 3, value);
                    19
                } else {
                    let value = self.index_reg(op, xy);
                    self.alu(op >> 3, value);
                    8
                }
            }
            0xcb => return self.prefix_index_cb(bus, xy),
            // Another index prefix: this one was a NOP, the next step runs the other.
            0xdd | 0xfd => {
                self.prefix = op;
                self.attention |= ATTN_PREFIX;
                return 4;
            }
            // POP xy
            0xe1 => {
                xy = self.pop(bus);
                14
            }
            // EX (SP),xy
            0xe3 => {
                xy = self.exchange_stack(bus, xy);
                23
            }
            // PUSH xy
            0xe5 => {
                self.push(bus, xy);
                15
            }
            // JP (xy)
            0xe9 => {
                self.pc = xy;
                8
            }
            // LD SP,xy
            0xf9 => {
                self.sp = xy;
                10
            }
            // The prefix changes nothing (an ED instruction among them).
            _ => return 4 + self.execute(bus, op),
        };
        if iy {
            self.iy = xy;
        } else {
            self.ix = xy;
        }
        clocks
    }

    /// The address xy+d of an indexed instruction, d read at PC; WZ takes it.
    #[inline(always)]
    fn displace<B: Bus>(&mut self, bus: &mut B, xy: u16) -> u16 {
        let offset = self.arg(bus);
        let address = xy.wrapping_add(offset as i8 as u16);
        self.wz = address;
        address
    }

    /// DDCB and FDCB: the displacement, then the opcode (an ordinary read), on (xy+d); the
    /// shifts, RES and SET also copy their result to the register of the opcode's field (but
    /// for 6). Returns the cycles of the whole instruction, both prefixes' among them.
    fn prefix_index_cb<B: Bus>(&mut self, bus: &mut B, xy: u16) -> u32 {
        let address = self.displace(bus, xy);
        let op = self.arg(bus);
        let value = bus.read(address);
        let n = (op >> 3) & 7;
        let result = match op >> 6 {
            0 => self.shift(n, value),
            1 => {
                self.bit(n, value, (address >> 8) as u8);
                return 20;
            }
            2 => value & !(1 << n),
            _ => value | (1 << n),
        };
        bus.write(address, result);
        let r = usize::from(op & 7);
        if r != 6 {
            self.regs[r] = result;
        }
        23
    }

    /// The ED group.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn prefix_ed<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch_op(bus);
        match op {
            // IN r,(C); IN (C) (0x70) sets the flags only
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x70 | 0x78 => {
                let bc = self.bc();
                let value = bus.input(bc);
                self.set_flags((self.regs[F] & CF) | SZ53P[usize::from(value)]);
                let r = usize::from((op >> 3) & 7);
                if r != F {
                    self.regs[r] = value;
                }
                self.wz = bc.wrapping_add(1);
                12
            }
            // OUT (C),r; OUT (C),0 (0x71)
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x71 | 0x79 => {
                let r = usize::from((op >> 3) & 7);
                let value = if r == F { 0 } else { self.regs[r] };
                let bc = self.bc();
                bus.output(bc, value);
                self.wz = bc.wrapping_add(1);
                12
            }
            // SBC HL,rr
            0x42 | 0x52 | 0x62 | 0x72 => {
                self.adc_sbc16(self.pair(op >> 4), true);
                15
            }
            // ADC HL,rr
            0x4a | 0x5a | 0x6a | 0x7a => {
                self.adc_sbc16(self.pair(op >> 4), false);
                15
            }
            // LD (nn),rr
            0x43 | 0x53 | 0x63 | 0x73 => {
                let address = self.arg16(bus);
                self.write16(bus, address, self.pair(op >> 4));
                self.wz = address.wrapping_add(1);
                20
            }
            // LD rr,(nn)
            0x4b | 0x5b | 0x6b | 0x7b => {
                let address = self.arg16(bus);
                let value = self.read16(bus, address);
                self.set_pair(op >> 4, value);
                self.wz = address.wrapping_add(1);
                20
            }
            // NEG
            0x44 | 0x4c | 0x54 | 0x5c | 0x64 | 0x6c | 0x74 | 0x7c => {
                let value = self.regs[A];
                self.regs[A] = 0;
                self.regs[A] = self.sub8(value, 0);
                8
            }
            // RETN
            0x45 | 0x55 | 0x65 | 0x75 => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                self.iff1 = self.iff2;
                14
            }
            // RETI
            0x4d | 0x5d | 0x6d | 0x7d => {
                self.pc = self.pop(bus);
                self.wz = self.pc;
                self.iff1 = self.iff2;
                bus.reti();
                14
            }
            // IM 0, IM 1, IM 2
            0x46 | 0x4e | 0x66 | 0x6e => {
                self.im = 0;
                8
            }
            0x56 | 0x76 => {
                self.im = 1;
                8
            }
            0x5e | 0x7e => {
                self.im = 2;
                8
            }
            // LD I,A
            0x47 => {
                self.i = self.regs[A];
                9
            }
            // LD R,A
            0x4f => {
                self.set_r(self.regs[A]);
                9
            }
            // LD A,I; LD A,R: P/V from IFF2
            0x57 | 0x5f => {
                let a = if op == 0x57 { self.i } else { self.r() };
                self.regs[A] = a;
                let mut flags = (self.regs[F] & CF) | SZ53[usize::from(a)];
                if self.iff2 {
                    flags |= PF;
                }
                self.set_flags(flags);
                9
            }
            // RRD; RLD
            0x67 | 0x6f => {
                let hl = self.hl();
                let value = bus.read(hl);
                self.wz = hl.wrapping_add(1);
                let a = self.regs[A];
                let (memory, low) = if op == 0x67 {
                    ((value >> 4) | (a << 4), value & 0x0f)
                } else {
                    ((value << 4) | (a & 0x0f), value >> 4)
                };
                bus.write(hl, memory);
                self.regs[A] = (a & 0xf0) | low;
                self.set_flags((self.regs[F] & CF) | SZ53P[usize::from(self.regs[A])]);
                18
            }
            // LDI, LDD
            0xa0 | 0xa8 => {
                self.block_load(bus, block_step(op));
                16
            }
            // CPI, CPD
            0xa1 | 0xa9 => {
                self.block_compare(bus, block_step(op));
                16
            }
            // INI, IND
            0xa2 | 0xaa => {
                self.block_in(bus, block_step(op));
                16
            }
            // OUTI, OUTD
            0xa3 | 0xab => {
                self.block_out(bus, block_step(op));
                16
            }
            // LDIR, LDDR
            0xb0 | 0xb8 => {
                self.block_load(bus, block_step(op));
                if self.bc() != 0 {
                    self.block_repeat()
                } else {
                    16
                }
            }
            // CPIR, CPDR
            0xb1 | 0xb9 => {
                let found = self.block_compare(bus, block_step(op));
                if self.bc() != 0 && !found {
                    self.block_repeat()
                } else {
                    16
                }
            }
            // INIR, INDR
            0xb2 | 0xba => {
                let value = self.block_in(bus, block_step(op));
                if self.regs[B] != 0 {
                    self.block_io_repeat(value)
                } else {
                    16
                }
            }
            // OTIR, OTDR
            0xb3 | 0xbb => {
                let value = self.block_out(bus, block_step(op));
                if self.regs[B] != 0 {
                    self.block_io_repeat(value)
                } else {
                    16
                }
            }
            // The others: 8-state NOPs.
            _ => 8,
        }
    }
}

/// The address step of a block instruction: up (1) for LDI and its kin (bit 3 clear), down for
/// LDD and its kin.
#[inline(always)]
fn block_step(op: u8) -> u16 {
    if op & 0x08 == 0 { 1 } else { 0xffff }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// 64 KB of RAM (NOPs), ports that read what the test queues (else their low byte XOR
    /// 0xa5), and logs of the port accesses, the acknowledges, the RETIs and the M1 fetches.
    struct TestBus {
        memory: Vec<u8>,
        inputs: VecDeque<u8>,
        input_ports: Vec<u16>,
        outputs: Vec<(u16, u8)>,
        vectors: VecDeque<u8>,
        acks: usize,
        retis: usize,
        fetches: usize,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                memory: vec![0; 0x10000],
                inputs: VecDeque::new(),
                input_ports: Vec::new(),
                outputs: Vec::new(),
                vectors: VecDeque::new(),
                acks: 0,
                retis: 0,
                fetches: 0,
            }
        }

        fn load(&mut self, at: u16, code: &[u8]) {
            for (i, &byte) in code.iter().enumerate() {
                self.memory[(usize::from(at) + i) & 0xffff] = byte;
            }
        }

        fn word(&self, at: u16) -> u16 {
            u16::from_le_bytes([
                self.memory[usize::from(at)],
                self.memory[usize::from(at.wrapping_add(1))],
            ])
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.memory[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.memory[usize::from(address)] = value;
        }

        fn fetch(&mut self, address: u16) -> u8 {
            self.fetches += 1;
            self.memory[usize::from(address)]
        }

        fn input(&mut self, port: u16) -> u8 {
            self.input_ports.push(port);
            self.inputs.pop_front().unwrap_or(port as u8 ^ 0xa5)
        }

        fn output(&mut self, port: u16, value: u8) {
            self.outputs.push((port, value));
        }

        fn interrupt_ack(&mut self) -> u8 {
            self.acks += 1;
            self.vectors.pop_front().unwrap_or(0xff)
        }

        fn reti(&mut self) {
            self.retis += 1;
        }
    }

    /// A CPU with `code` at 0 and the stack at 0xf000.
    fn machine(code: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0, code);
        let mut cpu = Cpu::new();
        cpu.set_sp(0xf000);
        (cpu, bus)
    }

    /// Runs `steps` steps; their clock cycles.
    fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
        (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
    }

    /// Runs until the PC is `pc` (no prefix pending); the clock cycles.
    fn run_until(cpu: &mut Cpu, bus: &mut TestBus, pc: u16) -> u64 {
        let start = cpu.cycles();
        for _ in 0..10_000_000 {
            if cpu.pc() == pc && cpu.attention & ATTN_PREFIX == 0 {
                return cpu.cycles() - start;
            }
            cpu.step(bus);
        }
        panic!("the PC never reached {pc:#06x}");
    }

    // ---- references: the documented formulas, written apart from the core ----

    fn sz53(r: u8) -> u8 {
        let mut f = 0;
        if r & 0x80 != 0 {
            f |= SIGN;
        }
        if r == 0 {
            f |= ZERO;
        }
        if r & 0x20 != 0 {
            f |= FLAG_Y;
        }
        if r & 0x08 != 0 {
            f |= FLAG_X;
        }
        f
    }

    fn parity(r: u8) -> u8 {
        if r.count_ones().is_multiple_of(2) {
            PARITY
        } else {
            0
        }
    }

    /// The eight ALU operations: the new A and flags.
    fn reference_alu(operation: u8, a: u8, v: u8, carry_in: bool) -> (u8, u8) {
        let c = i32::from(carry_in && (operation == 1 || operation == 3));
        match operation {
            0 | 1 => {
                let unsigned = i32::from(a) + i32::from(v) + c;
                let signed = i32::from(a as i8) + i32::from(v as i8) + c;
                let r = unsigned as u8;
                let mut f = sz53(r);
                if i32::from(a & 15) + i32::from(v & 15) + c > 15 {
                    f |= HALF_CARRY;
                }
                if !(-128..=127).contains(&signed) {
                    f |= PARITY;
                }
                if unsigned > 255 {
                    f |= CARRY;
                }
                (r, f)
            }
            2 | 3 | 7 => {
                let unsigned = i32::from(a) - i32::from(v) - c;
                let signed = i32::from(a as i8) - i32::from(v as i8) - c;
                let r = unsigned as u8;
                let mut f = sz53(r) | SUBTRACT;
                if i32::from(a & 15) - i32::from(v & 15) - c < 0 {
                    f |= HALF_CARRY;
                }
                if !(-128..=127).contains(&signed) {
                    f |= PARITY;
                }
                if unsigned < 0 {
                    f |= CARRY;
                }
                if operation == 7 {
                    // CP: A unchanged, X and Y from the operand.
                    (a, (f & !(FLAG_X | FLAG_Y)) | (v & (FLAG_X | FLAG_Y)))
                } else {
                    (r, f)
                }
            }
            4 => (a & v, sz53(a & v) | parity(a & v) | HALF_CARRY),
            5 => (a ^ v, sz53(a ^ v) | parity(a ^ v)),
            _ => (a | v, sz53(a | v) | parity(a | v)),
        }
    }

    /// DAA by the tables of "The Undocumented Z80 Documented" (S. Young), section 4.7.
    fn reference_daa(a: u8, f: u8) -> (u8, u8) {
        let (high, low) = (a >> 4, a & 15);
        let (c, h, n) = (f & CARRY != 0, f & HALF_CARRY != 0, f & SUBTRACT != 0);
        // The table's rows: C, H, the high nibble, the low nibble.
        let diff = match (c, h, high, low) {
            (false, false, 0..=9, 0..=9) => 0x00,
            (false, true, 0..=9, 0..=9) => 0x06,
            (false, _, 0..=8, 10..) => 0x06,
            (false, false, 10.., 0..=9) => 0x60,
            (true, false, _, 0..=9) => 0x60,
            (true, true, _, 0..=9) => 0x66,
            (true, _, _, 10..) => 0x66,
            (false, _, 9.., 10..) => 0x66,
            (false, true, 10.., 0..=9) => 0x66,
        };
        let carry = c || (high >= 9 && low >= 10) || (high >= 10 && low <= 9);
        let half = if n { h && low <= 5 } else { low >= 10 };
        let r = if n {
            a.wrapping_sub(diff)
        } else {
            a.wrapping_add(diff)
        };
        let mut flags = sz53(r) | parity(r) | (f & SUBTRACT);
        if carry {
            flags |= CARRY;
        }
        if half {
            flags |= HALF_CARRY;
        }
        (r, flags)
    }

    /// The CB shifts: the result and the flags.
    fn reference_shift(operation: u8, v: u8, carry_in: bool) -> (u8, u8) {
        let c = u8::from(carry_in);
        let (r, carry) = match operation {
            0 => (v.rotate_left(1), v & 0x80 != 0),
            1 => (v.rotate_right(1), v & 1 != 0),
            2 => ((v << 1) | c, v & 0x80 != 0),
            3 => ((v >> 1) | (c << 7), v & 1 != 0),
            4 => (v << 1, v & 0x80 != 0),
            5 => ((v >> 1) | (v & 0x80), v & 1 != 0),
            6 => ((v << 1) | 1, v & 0x80 != 0),
            _ => (v >> 1, v & 1 != 0),
        };
        (r, sz53(r) | parity(r) | u8::from(carry))
    }

    /// A step with AF and BC set, the instruction at `pc`: the new A and F.
    fn alu_step(cpu: &mut Cpu, bus: &mut TestBus, pc: u16, af: u16, bc: u16) -> (u8, u8) {
        cpu.set_pc(pc);
        cpu.set_af(af);
        cpu.set_bc(bc);
        cpu.step(bus);
        (cpu.a(), cpu.f())
    }

    // ---- power-on, registers ----

    #[test]
    fn power_on_and_reset() {
        let cpu = Cpu::new();
        assert_eq!((cpu.pc(), cpu.sp(), cpu.af()), (0, 0, 0x0040));
        assert_eq!((cpu.bc(), cpu.de(), cpu.hl()), (0, 0, 0));
        assert_eq!((cpu.ix(), cpu.iy()), (0xffff, 0xffff));
        assert_eq!((cpu.i(), cpu.r(), cpu.im(), cpu.wz()), (0, 0, 0, 0));
        assert!(!cpu.iff1() && !cpu.iff2() && !cpu.halted());
        assert_eq!(cpu, Cpu::default());

        // IM 2; EI; LD A,0x80; LD I,A; LD R,A; LD BC,0x1234; HALT
        let (mut cpu, mut bus) = machine(&[
            0xed, 0x5e, 0xfb, 0x3e, 0x80, 0xed, 0x47, 0xed, 0x4f, 0x01, 0x34, 0x12, 0x76,
        ]);
        run(&mut cpu, &mut bus, 9);
        assert!(cpu.halted() && cpu.iff1());
        assert_eq!((cpu.im(), cpu.i(), cpu.pc()), (2, 0x80, 13));
        cpu.set_nmi(true);
        cpu.reset();
        assert_eq!(
            (cpu.pc(), cpu.i(), cpu.r(), cpu.im(), cpu.wz()),
            (0, 0, 0, 0, 0)
        );
        assert!(!cpu.iff1() && !cpu.iff2() && !cpu.halted());
        assert_eq!((cpu.a(), cpu.bc(), cpu.sp()), (0x80, 0x1234, 0xf000));
        // The pending NMI is gone; the line stays high, so no new edge either.
        bus.load(0, &[0x00]);
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc(), 1);
    }

    #[test]
    fn register_pairs_and_loads() {
        // LD BC,0x0102; LD DE,0x0304; LD HL,0x0506; LD SP,0x0708; LD A,0x09
        let (mut cpu, mut bus) = machine(&[
            0x01, 0x02, 0x01, 0x11, 0x04, 0x03, 0x21, 0x06, 0x05, 0x31, 0x08, 0x07, 0x3e, 0x09,
        ]);
        run(&mut cpu, &mut bus, 5);
        assert_eq!(
            (cpu.bc(), cpu.de(), cpu.hl(), cpu.sp(), cpu.a()),
            (0x0102, 0x0304, 0x0506, 0x0708, 0x09)
        );
        assert_eq!(
            (cpu.b(), cpu.c(), cpu.d(), cpu.e(), cpu.h(), cpu.l()),
            (1, 2, 3, 4, 5, 6)
        );
        // LD B,A; LD C,B; LD D,C; LD E,D; LD H,E; LD L,H; LD A,L
        bus.load(14, &[0x47, 0x48, 0x51, 0x5a, 0x63, 0x6c, 0x7d]);
        run(&mut cpu, &mut bus, 7);
        assert_eq!(
            (cpu.bc(), cpu.de(), cpu.hl(), cpu.a()),
            (0x0909, 0x0909, 0x0909, 9)
        );

        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, // LD HL,0x4000
            0x36, 0x5a, // LD (HL),0x5a
            0x7e, // LD A,(HL)
            0x01, 0x01, 0x40, // LD BC,0x4001
            0x02, // LD (BC),A
            0x11, 0x01, 0x40, // LD DE,0x4001
            0x3c, // INC A
            0x1a, // LD A,(DE)
            0x32, 0x10, 0x40, // LD (0x4010),A
            0x3a, 0x00, 0x40, // LD A,(0x4000)
            0x22, 0x20, 0x40, // LD (0x4020),HL
            0x2a, 0x00, 0x40, // LD HL,(0x4000)
            0xed, 0x73, 0x30, 0x40, // LD (0x4030),SP
            0xed, 0x5b, 0x20, 0x40, // LD DE,(0x4020)
        ]);
        run(&mut cpu, &mut bus, 14);
        assert_eq!(bus.memory[0x4000..0x4002], [0x5a, 0x5a]);
        assert_eq!(bus.memory[0x4010], 0x5a);
        assert_eq!((bus.word(0x4020), bus.word(0x4030)), (0x4000, 0xf000));
        assert_eq!((cpu.a(), cpu.hl(), cpu.de()), (0x5a, 0x5a5a, 0x4000));
        assert_eq!(cpu.pc(), 35);
    }

    // ---- arithmetic and logic against the references ----

    #[test]
    fn alu_on_registers_matches_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        for operation in 0..8u8 {
            // ADD A,B ... CP B
            bus.memory[0] = 0x80 | (operation << 3);
            for a in 0..=255u8 {
                for v in 0..=255u8 {
                    for f in [0x00, CARRY, 0xfe, 0xff] {
                        let af = u16::from_be_bytes([a, f]);
                        let got = alu_step(&mut cpu, &mut bus, 0, af, u16::from(v) << 8);
                        let want = reference_alu(operation, a, v, f & CARRY != 0);
                        assert_eq!(got, want, "op {operation} a {a:#04x} v {v:#04x} f {f:#04x}");
                    }
                }
            }
        }
    }

    #[test]
    fn alu_on_immediates_memory_and_a() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        let mut seed = 1u32;
        for operation in 0..8u8 {
            bus.memory[0] = 0xc6 | (operation << 3); // ADD A,n ...
            bus.memory[2] = 0x86 | (operation << 3); // ADD A,(HL) ...
            bus.memory[3] = 0x87 | (operation << 3); // ADD A,A ...
            for _ in 0..20_000 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let [a, v, f, _] = seed.to_be_bytes();
                let carry = f & CARRY != 0;
                let af = u16::from_be_bytes([a, f]);
                bus.memory[1] = v;
                let want = reference_alu(operation, a, v, carry);
                assert_eq!(alu_step(&mut cpu, &mut bus, 0, af, 0), want);
                cpu.set_hl(0x8000 | u16::from(v));
                bus.memory[0x8000 | usize::from(v)] = v;
                assert_eq!(alu_step(&mut cpu, &mut bus, 2, af, 0), want);
                let want = reference_alu(operation, a, a, carry);
                assert_eq!(alu_step(&mut cpu, &mut bus, 3, af, 0), want);
            }
        }
    }

    #[test]
    fn inc_and_dec_match_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.load(0, &[0x04, 0x05]); // INC B; DEC B
        for v in 0..=255u8 {
            for f in [0x00, 0xff, CARRY, 0xfe] {
                let af = u16::from_be_bytes([0, f]);
                let bc = u16::from(v) << 8;
                alu_step(&mut cpu, &mut bus, 0, af, bc);
                let r = v.wrapping_add(1);
                let mut want = sz53(r) | (f & CARRY);
                if v & 15 == 15 {
                    want |= HALF_CARRY;
                }
                if v == 0x7f {
                    want |= PARITY;
                }
                assert_eq!((cpu.b(), cpu.f()), (r, want), "INC {v:#04x} f {f:#04x}");

                alu_step(&mut cpu, &mut bus, 1, af, bc);
                let r = v.wrapping_sub(1);
                let mut want = sz53(r) | (f & CARRY) | SUBTRACT;
                if v & 15 == 0 {
                    want |= HALF_CARRY;
                }
                if v == 0x80 {
                    want |= PARITY;
                }
                assert_eq!((cpu.b(), cpu.f()), (r, want), "DEC {v:#04x} f {f:#04x}");
            }
        }
        // INC (HL) twice, DEC (HL), INC A, INC IXL, DEC IYH
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, 0x34, 0x34, 0x35, 0x3c, 0xdd, 0x2c, 0xfd, 0x25,
        ]);
        cpu.set_ix(0x12ff);
        cpu.set_iy(0x8034);
        bus.memory[0x4000] = 0xff;
        run(&mut cpu, &mut bus, 7);
        assert_eq!(bus.memory[0x4000], 0x00);
        assert_eq!((cpu.a(), cpu.ix(), cpu.iy()), (1, 0x1200, 0x7f34));
        assert_eq!(cpu.f(), sz53(0x7f) | HALF_CARRY | PARITY | SUBTRACT);
    }

    #[test]
    fn daa_matches_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.memory[0] = 0x27;
        for a in 0..=255u8 {
            for flags in 0..8u8 {
                // N, H and C in every combination, the other flags set or not.
                let f = ((flags & 1) * CARRY)
                    | ((flags >> 1 & 1) * HALF_CARRY)
                    | ((flags >> 2) * SUBTRACT);
                for junk in [0, SIGN | ZERO | FLAG_Y | FLAG_X | PARITY] {
                    let af = u16::from_be_bytes([a, f | junk]);
                    let got = alu_step(&mut cpu, &mut bus, 0, af, 0);
                    assert_eq!(got, reference_daa(a, f), "DAA {a:#04x} f {f:#04x}");
                }
            }
        }
    }

    #[test]
    fn decimal_arithmetic_with_daa() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.load(0, &[0x80, 0x27, 0x90, 0x27]); // ADD A,B; DAA; SUB B; DAA
        let bcd = |n: u32| (n / 10 * 16 + n % 10) as u8;
        for x in 0..100 {
            for y in 0..100 {
                cpu.set_pc(0);
                cpu.set_af(u16::from(bcd(x)) << 8);
                cpu.set_bc(u16::from(bcd(y)) << 8);
                run(&mut cpu, &mut bus, 2);
                assert_eq!(cpu.a(), bcd((x + y) % 100));
                assert_eq!(cpu.f() & CARRY != 0, x + y >= 100);
                cpu.set_af(u16::from(bcd(x)) << 8);
                run(&mut cpu, &mut bus, 2);
                assert_eq!(cpu.a(), bcd((x + 100 - y) % 100), "{x} - {y}");
                assert_eq!(cpu.f() & CARRY != 0, x < y);
            }
        }
    }

    #[test]
    fn accumulator_rotations_match_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.load(0, &[0x07, 0x0f, 0x17, 0x1f]); // RLCA, RRCA, RLA, RRA
        for a in 0..=255u8 {
            for f in [0x00, 0xff, CARRY, 0xfe, PARITY | ZERO] {
                let af = u16::from_be_bytes([a, f]);
                for operation in 0..4u8 {
                    let (r, flags) = reference_shift(operation, a, f & CARRY != 0);
                    let want =
                        (f & (SIGN | ZERO | PARITY)) | (r & (FLAG_X | FLAG_Y)) | (flags & CARRY);
                    let got = alu_step(&mut cpu, &mut bus, u16::from(operation), af, 0);
                    assert_eq!(got, (r, want));
                }
            }
        }
    }

    #[test]
    fn shifts_and_rotations_match_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        cpu.set_hl(0x4000);
        cpu.set_ix(0x4100);
        for operation in 0..8u8 {
            // RLC C ... SRL C; RLC (HL) ...; RLC (IX+5),E ...
            bus.load(0, &[0xcb, operation << 3 | 1]);
            bus.load(2, &[0xcb, operation << 3 | 6]);
            bus.load(4, &[0xdd, 0xcb, 0x05, operation << 3 | 3]);
            for v in 0..=255u8 {
                for f in [0x00, 0xff] {
                    let af = u16::from_be_bytes([0x11, f]);
                    let want = reference_shift(operation, v, f & CARRY != 0);
                    alu_step(&mut cpu, &mut bus, 0, af, u16::from(v));
                    assert_eq!((cpu.c(), cpu.f()), want, "op {operation} v {v:#04x}");
                    bus.memory[0x4000] = v;
                    alu_step(&mut cpu, &mut bus, 2, af, 0);
                    assert_eq!((bus.memory[0x4000], cpu.f()), want);
                    bus.memory[0x4105] = v;
                    alu_step(&mut cpu, &mut bus, 4, af, 0);
                    assert_eq!(
                        (bus.memory[0x4105], cpu.f(), cpu.e()),
                        (want.0, want.1, want.0)
                    );
                }
            }
        }
    }

    #[test]
    fn bit_res_and_set() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        for n in 0..8u8 {
            bus.load(0, &[0xcb, 0x40 | n << 3]); // BIT n,B
            bus.load(2, &[0xcb, 0x80 | n << 3 | 7]); // RES n,A
            bus.load(4, &[0xcb, 0xc0 | n << 3 | 2]); // SET n,D
            for v in 0..=255u8 {
                for f in [0x00, 0xff] {
                    let af = u16::from_be_bytes([v, f]);
                    alu_step(&mut cpu, &mut bus, 0, af, u16::from(v) << 8);
                    let set = v & (1 << n) != 0;
                    let mut want = HALF_CARRY | (f & CARRY) | (v & (FLAG_X | FLAG_Y));
                    if !set {
                        want |= ZERO | PARITY;
                    }
                    if set && n == 7 {
                        want |= SIGN;
                    }
                    assert_eq!(cpu.f(), want, "BIT {n},{v:#04x}");
                    let got = alu_step(&mut cpu, &mut bus, 2, af, 0);
                    assert_eq!(got, (v & !(1 << n), f), "RES leaves the flags");
                    cpu.set_de(u16::from(v) << 8);
                    alu_step(&mut cpu, &mut bus, 4, af, 0);
                    assert_eq!((cpu.d(), cpu.f()), (v | (1 << n), f));
                }
            }
        }
        // On (HL), on (IX+d) with a register copy, on (IY-d).
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, // LD HL,0x4000
            0xcb, 0xfe, // SET 7,(HL)
            0xcb, 0x86, // RES 0,(HL)
            0xdd, 0xcb, 0x02, 0xd0, // SET 2,(IX+2),B
            0xfd, 0xcb, 0xfe, 0xa6, // RES 4,(IY-2)
            0xfd, 0xcb, 0xfe, 0x66, // BIT 4,(IY-2)
        ]);
        cpu.set_ix(0x3ffe);
        cpu.set_iy(0x4002);
        bus.memory[0x4000] = 0x31;
        run(&mut cpu, &mut bus, 6);
        assert_eq!((bus.memory[0x4000], cpu.b()), (0xa4, 0xb4));
        assert_eq!(cpu.f() & (ZERO | PARITY), ZERO | PARITY);
        assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), 0, "from 0x4000 >> 8");
    }

    #[test]
    fn sixteen_bit_arithmetic_matches_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        // ADD HL,BC; ADC HL,BC; SBC HL,BC
        bus.load(0, &[0x09, 0xed, 0x4a, 0xed, 0x42]);
        let mut seed = 7u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            // The edges more often than by chance.
            match seed >> 28 {
                0 => 0,
                1 => 0x7fff,
                2 => 0x8000,
                3 => 0xffff,
                _ => (seed >> 8) as u16,
            }
        };
        let high = |r: i32| (r >> 8) as u8 & (FLAG_X | FLAG_Y);
        for _ in 0..100_000 {
            let (hl, bc, f) = (next(), next(), next() as u8);
            let c = i32::from(f & CARRY);

            cpu.set_hl(hl);
            alu_step(&mut cpu, &mut bus, 0, u16::from(f), bc);
            let r = i32::from(hl) + i32::from(bc);
            let mut want = (f & (SIGN | ZERO | PARITY)) | high(r);
            if (hl & 0xfff) + (bc & 0xfff) > 0xfff {
                want |= HALF_CARRY;
            }
            if r > 0xffff {
                want |= CARRY;
            }
            assert_eq!(
                (cpu.hl(), cpu.f()),
                (r as u16, want),
                "ADD {hl:#06x},{bc:#06x}"
            );
            assert_eq!(cpu.wz(), hl.wrapping_add(1));

            for (pc, subtract) in [(1, false), (3, true)] {
                cpu.set_hl(hl);
                alu_step(&mut cpu, &mut bus, pc, u16::from(f), bc);
                let (r, signed, half) = if subtract {
                    (
                        i32::from(hl) - i32::from(bc) - c,
                        i32::from(hl as i16) - i32::from(bc as i16) - c,
                        i32::from(hl & 0xfff) - i32::from(bc & 0xfff) - c < 0,
                    )
                } else {
                    (
                        i32::from(hl) + i32::from(bc) + c,
                        i32::from(hl as i16) + i32::from(bc as i16) + c,
                        i32::from(hl & 0xfff) + i32::from(bc & 0xfff) + c > 0xfff,
                    )
                };
                let mut want = high(r) | ((r >> 8) as u8 & SIGN);
                if r as u16 == 0 {
                    want |= ZERO;
                }
                if half {
                    want |= HALF_CARRY;
                }
                if !(-32768..=32767).contains(&signed) {
                    want |= PARITY;
                }
                if subtract {
                    want |= SUBTRACT;
                }
                if !(0..=0xffff).contains(&r) {
                    want |= CARRY;
                }
                assert_eq!(
                    (cpu.hl(), cpu.f()),
                    (r as u16, want),
                    "{} {hl:#06x},{bc:#06x} c {c}",
                    if subtract { "SBC" } else { "ADC" }
                );
            }
        }
        // ADD IX,IX; ADD IY,SP; then INC and DEC of the pairs leave the flags.
        let (mut cpu, mut bus) = machine(&[
            0xdd, 0x29, 0xfd, 0x39, 0x03, 0x1b, 0x23, 0x33, 0xdd, 0x23, 0xfd, 0x2b, 0x3b,
        ]);
        cpu.set_ix(0x8801);
        cpu.set_iy(0x1000);
        cpu.set_af(0x00ff);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.ix(), cpu.iy()), (0x1002, 0x0000));
        // ADD IY,SP: 0x1000 + 0xf000 carries out; bit 11 does not carry.
        assert_eq!(cpu.f(), SIGN | ZERO | PARITY | CARRY);
        let f = cpu.f();
        run(&mut cpu, &mut bus, 7);
        assert_eq!(
            (cpu.bc(), cpu.de(), cpu.hl(), cpu.sp()),
            (1, 0xffff, 1, 0xf000)
        );
        assert_eq!((cpu.ix(), cpu.iy(), cpu.f()), (0x1003, 0xffff, f));
    }

    #[test]
    fn neg_and_cpl() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.load(0, &[0xed, 0x44, 0xed, 0x7c, 0x2f]); // NEG; NEG (a mirror); CPL
        for a in 0..=255u8 {
            for f in [0x00, 0xff] {
                let af = u16::from_be_bytes([a, f]);
                let want = reference_alu(2, 0, a, false);
                assert_eq!(alu_step(&mut cpu, &mut bus, 0, af, 0), want);
                assert_eq!(alu_step(&mut cpu, &mut bus, 2, af, 0), want);
                let want = (f & (SIGN | ZERO | PARITY | CARRY))
                    | (!a & (FLAG_X | FLAG_Y))
                    | HALF_CARRY
                    | SUBTRACT;
                assert_eq!(alu_step(&mut cpu, &mut bus, 4, af, 0), (!a, want));
            }
        }
    }

    #[test]
    fn scf_and_ccf_read_q() {
        // CP 0x28 with A = 0: X and Y from the operand. SCF right after takes them from A
        // alone; after a NOP, from A ORed with F.
        let (mut cpu, mut bus) = machine(&[
            0xfe, 0x28, 0x37, // CP 0x28; SCF
            0xfe, 0x28, 0x00, 0x37, // CP 0x28; NOP; SCF
            0xfe, 0x28, 0x3f, // CP 0x28; CCF
            0xfe, 0x28, 0xdd, 0x3f, // CP 0x28; DD CCF: the prefix leaves the flags
            0x37, 0x37, // SCF; SCF: the first changed the flags
            0xf1, 0x37, // POP AF; SCF: POP AF is no change (as in MAME)
        ]);
        cpu.set_af(0x0000);
        run(&mut cpu, &mut bus, 2);
        // S kept from CP (0 − 0x28 = 0xd8).
        assert_eq!(cpu.f(), SIGN | CARRY);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.f(), SIGN | FLAG_X | FLAG_Y | CARRY);
        run(&mut cpu, &mut bus, 2);
        // CCF: H takes the old carry (CP 0x28 from 0 borrows), C its complement.
        assert_eq!(cpu.f(), SIGN | HALF_CARRY);
        // CP, then DD CCF in one step.
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc(), 14);
        assert_eq!(cpu.f(), SIGN | FLAG_X | FLAG_Y | HALF_CARRY);
        // After CCF and after SCF, which change the flags: X and Y from A (0x08) alone, not
        // ORed with F's (0x28).
        cpu.set_af(0x0828);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.f(), FLAG_X | CARRY);
        bus.load(0xf000, &[0x28, 0x00]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.f(), FLAG_X | FLAG_Y | CARRY);
    }

    // ---- clock cycles ----

    /// The main opcodes' T-states, conditions false (Zilog's tables); 0 for the prefixes.
    const MAIN_CYCLES: [u8; 256] = [
        4, 10, 7, 6, 4, 4, 7, 4, 4, 11, 7, 6, 4, 4, 7, 4, // 0x
        8, 10, 7, 6, 4, 4, 7, 4, 12, 11, 7, 6, 4, 4, 7, 4, // 1x
        7, 10, 16, 6, 4, 4, 7, 4, 7, 11, 16, 6, 4, 4, 7, 4, // 2x
        7, 10, 13, 6, 11, 11, 10, 4, 7, 11, 13, 6, 4, 4, 7, 4, // 3x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 4x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 5x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 6x
        7, 7, 7, 7, 7, 7, 4, 7, 4, 4, 4, 4, 4, 4, 7, 4, // 7x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 8x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 9x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Ax
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Bx
        5, 10, 10, 10, 10, 11, 7, 11, 5, 10, 10, 0, 10, 17, 7, 11, // Cx
        5, 10, 10, 11, 10, 11, 7, 11, 5, 4, 10, 11, 10, 0, 7, 11, // Dx
        5, 10, 10, 19, 10, 11, 7, 11, 5, 4, 10, 4, 10, 0, 7, 11, // Ex
        5, 10, 10, 4, 10, 11, 7, 11, 5, 6, 10, 4, 10, 0, 7, 11, // Fx
    ];

    /// The T-states a taken condition adds: JR cc and DJNZ 5, RET cc 6, CALL cc 7.
    fn taken_extra(op: u8) -> u32 {
        match op {
            0x10 | 0x20 | 0x28 | 0x30 | 0x38 => 5,
            _ if op & 0xc7 == 0xc0 => 6,
            _ if op & 0xc7 == 0xc4 => 7,
            _ => 0,
        }
    }

    /// Whether the condition of a conditional opcode holds with flags `f` (B = 1 for DJNZ).
    fn holds(op: u8, f: u8) -> bool {
        if op == 0x10 {
            return false;
        }
        let cc = if op & 0xe7 == 0x20 {
            (op >> 3) & 3
        } else {
            (op >> 3) & 7
        };
        let flag = [ZERO, CARRY, PARITY, SIGN][usize::from(cc >> 1)];
        (f & flag != 0) == (cc & 1 != 0)
    }

    /// The ED opcodes' T-states (the block repeats not repeating), 8 for the NOPs.
    fn ed_cycles(op: u8) -> u32 {
        const ROWS: [[u8; 16]; 4] = [
            [12, 12, 15, 20, 8, 14, 8, 9, 12, 12, 15, 20, 8, 14, 8, 9],
            [12, 12, 15, 20, 8, 14, 8, 9, 12, 12, 15, 20, 8, 14, 8, 9],
            [12, 12, 15, 20, 8, 14, 8, 18, 12, 12, 15, 20, 8, 14, 8, 18],
            [12, 12, 15, 20, 8, 14, 8, 8, 12, 12, 15, 20, 8, 14, 8, 8],
        ];
        match op {
            0x40..=0x7f => u32::from(ROWS[usize::from(op >> 4) - 4][usize::from(op & 15)]),
            0xa0..=0xa3 | 0xa8..=0xab | 0xb0..=0xb3 | 0xb8..=0xbb => 16,
            _ => 8,
        }
    }

    /// The DD- and FD-prefixed opcodes that use the index register, with their T-states; the
    /// others take 4 more than without the prefix.
    fn index_cycles(op: u8) -> Option<u32> {
        Some(match op {
            0x09 | 0x19 | 0x29 | 0x39 => 15,
            0x21 => 14,
            0x22 | 0x2a => 20,
            0x23 | 0x2b => 10,
            0x24 | 0x25 | 0x2c | 0x2d => 8,
            0x26 | 0x2e => 11,
            0x34 | 0x35 => 23,
            0x36 => 19,
            0x44 | 0x45 | 0x4c | 0x4d | 0x54 | 0x55 | 0x5c | 0x5d | 0x7c | 0x7d => 8,
            0x60..=0x65 | 0x67..=0x6d | 0x6f => 8,
            0x46 | 0x4e | 0x56 | 0x5e | 0x66 | 0x6e | 0x7e => 19,
            0x70..=0x75 | 0x77 => 19,
            0x84 | 0x85 | 0x8c | 0x8d | 0x94 | 0x95 | 0x9c | 0x9d => 8,
            0xa4 | 0xa5 | 0xac | 0xad | 0xb4 | 0xb5 | 0xbc | 0xbd => 8,
            0x86 | 0x8e | 0x96 | 0x9e | 0xa6 | 0xae | 0xb6 | 0xbe => 19,
            0xe1 => 14,
            0xe3 => 23,
            0xe5 => 15,
            0xe9 => 8,
            0xf9 => 10,
            _ => return None,
        })
    }

    /// One step of `code` at 0x1000 (BC = 0x0101, flags `f`): its clock cycles.
    fn cycles_of(code: &[u8], f: u8) -> u32 {
        cycles_with(code, f, 0x0101)
    }

    /// One step of `code` at 0x1000 with BC and the flags set: its clock cycles.
    fn cycles_with(code: &[u8], f: u8, bc: u16) -> u32 {
        let mut bus = TestBus::new();
        bus.load(0x1000, code);
        let mut cpu = Cpu::new();
        cpu.set_pc(0x1000);
        cpu.set_sp(0x8000);
        cpu.set_af(u16::from(f));
        cpu.set_bc(bc);
        cpu.set_hl(0x4000);
        let clocks = cpu.step(&mut bus);
        assert_eq!(cpu.cycles(), u64::from(clocks));
        clocks
    }

    #[test]
    fn main_opcode_cycles() {
        for op in 0..=255u8 {
            if matches!(op, 0xcb | 0xdd | 0xed | 0xfd) {
                continue;
            }
            for f in [0x00, 0xff] {
                let mut want = u32::from(MAIN_CYCLES[usize::from(op)]);
                if holds(op, f) {
                    want += taken_extra(op);
                }
                assert_eq!(cycles_of(&[op, 0, 0], f), want, "{op:#04x} f {f:#04x}");
            }
        }
        // DJNZ taken (B = 2), conditions taken.
        let (mut cpu, mut bus) = machine(&[0x10, 0x00]);
        cpu.set_bc(0x0200);
        assert_eq!(cpu.step(&mut bus), 13);
        for (op, f) in [(0x20u8, 0x00u8), (0x38, CARRY), (0xc0, 0x00), (0xfc, SIGN)] {
            assert_eq!(
                cycles_of(&[op, 0, 0], f),
                u32::from(MAIN_CYCLES[usize::from(op)]) + taken_extra(op)
            );
        }
    }

    #[test]
    fn prefixed_opcode_cycles() {
        for op in 0..=255u8 {
            let want = match op >> 6 {
                1 if op & 7 == 6 => 12,
                _ if op & 7 == 6 => 15,
                _ => 8,
            };
            assert_eq!(cycles_of(&[0xcb, op], 0), want, "CB {op:#04x}");
            // LDIR and LDDR stop with BC = 1, INIR and the like with B = 1, CPIR on a match.
            let bc = if op & 0xf7 == 0xb0 { 0x0001 } else { 0x0101 };
            assert_eq!(
                cycles_with(&[0xed, op, 0, 0], 0, bc),
                ed_cycles(op),
                "ED {op:#04x}"
            );
            // DDCB and FDCB: BIT 20, the others 23.
            let want = if op >> 6 == 1 { 20 } else { 23 };
            assert_eq!(
                cycles_of(&[0xdd, 0xcb, 0x01, op], 0),
                want,
                "DDCB {op:#04x}"
            );
            assert_eq!(
                cycles_of(&[0xfd, 0xcb, 0xff, op], 0),
                want,
                "FDCB {op:#04x}"
            );
            for prefix in [0xdd, 0xfd] {
                for f in [0x00, 0xff] {
                    let want = match op {
                        0xcb => 23,
                        0xdd | 0xfd => 4,
                        0xed => 4 + 8,
                        _ => index_cycles(op).unwrap_or_else(|| {
                            let mut base = 4 + u32::from(MAIN_CYCLES[usize::from(op)]);
                            if holds(op, f) {
                                base += taken_extra(op);
                            }
                            base
                        }),
                    };
                    assert_eq!(
                        cycles_of(&[prefix, op, 0, 0, 0], f),
                        want,
                        "{prefix:#04x} {op:#04x} f {f:#04x}"
                    );
                }
            }
        }
        // The block instructions going round again take 21.
        for op in [0xb0, 0xb1, 0xb2, 0xb3, 0xb8, 0xb9, 0xba, 0xbb] {
            let (mut cpu, mut bus) = machine(&[0xed, op]);
            cpu.set_bc(0x0505);
            cpu.set_af(0xff00);
            assert_eq!(cpu.step(&mut bus), 21, "ED {op:#04x}");
            assert_eq!(cpu.pc(), 0);
        }
    }

    // ---- index registers ----

    #[test]
    fn index_registers_and_displacements() {
        let (mut cpu, mut bus) = machine(&[
            0xdd, 0x21, 0x00, 0x40, // LD IX,0x4000
            0xfd, 0x21, 0x80, 0x40, // LD IY,0x4080
            0xdd, 0x36, 0x7f, 0x11, // LD (IX+127),0x11
            0xfd, 0x36, 0x80, 0x22, // LD (IY-128),0x22
            0xdd, 0x7e, 0x7f, // LD A,(IX+127)
            0xfd, 0x86, 0x80, // ADD A,(IY-128)
            0xdd, 0x77, 0xff, // LD (IX-1),A
            0xdd, 0x66, 0x7f, // LD H,(IX+127): H itself
            0xfd, 0x75, 0x01, // LD (IY+1),L: L itself
            0xdd, 0x34, 0x7f, // INC (IX+127)
            0xfd, 0x35, 0xff, // DEC (IY-1)
            0xdd, 0x22, 0x00, 0x50, // LD (0x5000),IX
            0xfd, 0x2a, 0x00, 0x50, // LD IY,(0x5000)
            0xdd, 0xe5, // PUSH IX
            0xfd, 0xe1, // POP IY
            0xdd, 0xf9, // LD SP,IX
            0xfd, 0xe3, // EX (SP),IY
            0xdd, 0xe9, // JP (IX)
        ]);
        cpu.set_hl(0x0077);
        run(&mut cpu, &mut bus, 9);
        assert_eq!((cpu.ix(), cpu.iy()), (0x4000, 0x4080));
        assert_eq!((bus.memory[0x407f], bus.memory[0x4000]), (0x11, 0x22));
        assert_eq!(bus.memory[0x3fff], 0x33);
        assert_eq!((cpu.a(), cpu.h(), cpu.l()), (0x33, 0x11, 0x77));
        assert_eq!(bus.memory[0x4081], 0x77);
        assert_eq!(cpu.wz(), 0x4081);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.memory[0x407f], 0x11, "+1 then −1 on the same byte");
        run(&mut cpu, &mut bus, 4);
        assert_eq!(
            (cpu.iy(), bus.word(0x5000), cpu.sp()),
            (0x4000, 0x4000, 0xf000)
        );
        bus.load(0x4000, &[0x34, 0x12]);
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.sp(), 0x4000);
        run(&mut cpu, &mut bus, 1);
        assert_eq!(
            (cpu.iy(), bus.word(0x4000), cpu.wz()),
            (0x1234, 0x4000, 0x1234)
        );
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.pc(), 0x4000);

        // The displacement wraps around the address space.
        let (mut cpu, mut bus) = machine(&[0xdd, 0x7e, 0x01, 0xfd, 0x77, 0xfe]);
        cpu.set_ix(0xffff);
        cpu.set_iy(0x0001);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.a(), bus.memory[0xffff]), (0xdd, 0xdd));
    }

    #[test]
    fn index_register_halves() {
        let (mut cpu, mut bus) = machine(&[
            0xdd, 0x26, 0x12, // LD IXH,0x12
            0xdd, 0x2e, 0x34, // LD IXL,0x34
            0xfd, 0x26, 0x56, // LD IYH,0x56
            0xfd, 0x2e, 0x78, // LD IYL,0x78
            0xdd, 0x44, // LD B,IXH
            0xfd, 0x4d, // LD C,IYL
            0xdd, 0x65, // LD IXH,IXL
            0xfd, 0x6c, // LD IYL,IYH
            0xdd, 0x7d, // LD A,IXL
            0xfd, 0x84, // ADD A,IYH
            0xdd, 0x60, // LD IXH,B
            0xdd, 0xbc, // CP IXH
            0xdd, 0x24, // INC IXH
            0xfd, 0x2d, // DEC IYL
            0xdd, 0x40, // LD B,B (the prefix changes nothing)
            0xdd, 0x6e, 0x00, // LD L,(IX+0): L itself
        ]);
        cpu.set_hl(0xaaaa);
        run(&mut cpu, &mut bus, 10);
        assert_eq!((cpu.ix(), cpu.iy()), (0x3434, 0x5656));
        assert_eq!((cpu.b(), cpu.c(), cpu.a()), (0x12, 0x78, 0x34 + 0x56));
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.ix(), 0x1234);
        assert_eq!(
            cpu.f() & (ZERO | SUBTRACT | CARRY),
            SUBTRACT,
            "0x8a above 0x12"
        );
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.ix(), cpu.iy(), cpu.hl()), (0x1334, 0x5655, 0xaaaa));
        bus.memory[0x1334] = 0x99;
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.hl(), 0xaa99);
    }

    #[test]
    fn index_prefixes_in_a_row_and_before_ed() {
        // DD FD 21: LD IY,nn (the last prefix counts); FD DD E5: PUSH IX; DD ED 44: NEG;
        // DD EB: EX DE,HL itself.
        let (mut cpu, mut bus) = machine(&[
            0xdd, 0xfd, 0x21, 0x34, 0x12, 0xfd, 0xdd, 0xe5, 0xdd, 0xed, 0x44, 0xdd, 0xeb,
        ]);
        cpu.set_ix(0x5678);
        cpu.set_af(0x0100);
        cpu.set_de(0x1111);
        cpu.set_hl(0x2222);
        assert_eq!(cpu.step(&mut bus), 4, "DD: a NOP");
        let r = cpu.r();
        assert_eq!(cpu.step(&mut bus), 14, "FD 21: LD IY,nn");
        assert_eq!(cpu.r(), r + 1, "the FD's M1 counted in the step before");
        assert_eq!((cpu.ix(), cpu.iy(), cpu.pc()), (0x5678, 0x1234, 5));
        assert_eq!(run(&mut cpu, &mut bus, 2), 4 + 15);
        assert_eq!(bus.word(0xeffe), 0x5678);
        assert_eq!(run(&mut cpu, &mut bus, 1), 12);
        assert_eq!(cpu.a(), 0xff);
        assert_eq!(run(&mut cpu, &mut bus, 1), 8);
        assert_eq!((cpu.de(), cpu.hl(), cpu.ix()), (0x2222, 0x1111, 0x5678));

        // Memory full of DD: each step a 4-state NOP, never an interrupt in between.
        let mut bus = TestBus::new();
        bus.memory.fill(0xdd);
        let mut cpu = Cpu::new();
        cpu.set_interrupts_enabled(true);
        cpu.set_im(1);
        cpu.step(&mut bus);
        cpu.set_irq(true);
        cpu.set_nmi(true);
        for _ in 0..1000 {
            assert_eq!(cpu.step(&mut bus), 4);
        }
        assert_eq!((cpu.pc(), cpu.iff1()), (1002, true));
    }

    #[test]
    fn undocumented_ed_opcodes_and_mirrors() {
        let nops = (0x00..0x40)
            .chain([0x77, 0x7f])
            .chain(0x80..0xa0)
            .chain(0xc0..=0xff);
        for op in nops.chain([0xa4, 0xa7, 0xac, 0xaf, 0xb4, 0xb7, 0xbc, 0xbf]) {
            let (mut cpu, mut bus) = machine(&[0xed, op]);
            let before = cpu.clone();
            assert_eq!(cpu.step(&mut bus), 8);
            assert_eq!(cpu.pc(), 2);
            assert_eq!(
                (cpu.af(), cpu.bc(), cpu.de(), cpu.hl(), cpu.sp()),
                (before.af(), 0, 0, 0, 0xf000)
            );
            assert!(bus.outputs.is_empty() && bus.input_ports.is_empty());
        }
        // The IM mirrors: 4e and 6e IM 0, 76 IM 1, 7e IM 2.
        for (op, mode) in [
            (0x46, 0),
            (0x4e, 0),
            (0x66, 0),
            (0x6e, 0),
            (0x56, 1),
            (0x76, 1),
            (0x5e, 2),
            (0x7e, 2),
        ] {
            let other = if mode == 2 { 0x56 } else { 0x5e };
            let (mut cpu, mut bus) = machine(&[0xed, other, 0xed, op]);
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.im(), mode, "ED {op:#04x}");
        }
        // The RETN and RETI mirrors.
        for (op, reti) in [
            (0x55, 0),
            (0x65, 0),
            (0x75, 0),
            (0x5d, 1),
            (0x6d, 1),
            (0x7d, 1),
        ] {
            let (mut cpu, mut bus) = machine(&[0xed, op]);
            bus.load(0xf000, &[0x34, 0x12]);
            assert_eq!(cpu.step(&mut bus), 14);
            assert_eq!((cpu.pc(), bus.retis), (0x1234, reti));
        }
    }

    #[test]
    fn memptr_shows_in_bit_n_hl() {
        // After each instruction, BIT 0,(HL) takes X and Y from WZ's high byte.
        let cases: [(&[u8], u16); 12] = [
            (&[0x3a, 0x34, 0x28], 0x2835),       // LD A,(nn): nn + 1
            (&[0x32, 0xff, 0x08], 0x0000),       // LD (nn),A: A, then (nn + 1) & 0xff
            (&[0x0a], 0x2001),                   // LD A,(BC): BC + 1
            (&[0x02], 0x0001),                   // LD (BC),A
            (&[0xc3, 0x07, 0x28], 0x2807),       // JP nn
            (&[0x09], 0x2801),                   // ADD HL,BC: HL + 1
            (&[0xdb, 0xff], 0x0100),             // IN A,(n): (A << 8 | n) + 1
            (&[0xed, 0x78], 0x2001),             // IN A,(C): BC + 1
            (&[0xdd, 0x7e, 0xf0], 0x07f0),       // LD A,(IX-16)
            (&[0xed, 0x6b, 0xff, 0x27], 0x2800), // LD HL,(nn): nn + 1
            (&[0xe3], 0x0000),                   // EX (SP),HL: the word read
            (&[0xed, 0x6f], 0x2801),             // RLD: HL + 1
        ];
        for (code, wz) in cases {
            let (mut cpu, mut bus) = machine(code);
            cpu.set_af(0x0000);
            cpu.set_bc(0x2000);
            cpu.set_hl(0x2800);
            cpu.set_ix(0x0800);
            cpu.step(&mut bus);
            assert_eq!(cpu.wz(), wz, "{code:02x?}");
            let pc = cpu.pc();
            bus.load(pc, &[0xcb, 0x46]);
            cpu.step(&mut bus);
            let yx = (wz >> 8) as u8 & (FLAG_X | FLAG_Y);
            assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), yx, "{code:02x?}");
        }
    }

    // ---- block instructions ----

    #[test]
    fn block_loads() {
        // LDIR: 5 bytes from 0x4000 to 0x5000.
        let (mut cpu, mut bus) = machine(&[0xed, 0xb0, 0x00]);
        bus.load(0x4000, &[1, 2, 3, 4, 5]);
        cpu.set_hl(0x4000);
        cpu.set_de(0x5000);
        cpu.set_bc(5);
        cpu.set_af(0x00ff);
        let clocks = run_until(&mut cpu, &mut bus, 2);
        assert_eq!(clocks, 4 * 21 + 16);
        assert_eq!(bus.memory[0x5000..0x5005], [1, 2, 3, 4, 5]);
        assert_eq!((cpu.hl(), cpu.de(), cpu.bc()), (0x4005, 0x5005, 0));
        // The last: A + 5 = 5 (bits 3 and 1 clear); P/V clear; S, Z, C kept.
        assert_eq!(cpu.f(), SIGN | ZERO | CARRY);

        // LDDR backwards, then one LDI with BC = 2 (P/V set).
        let (mut cpu, mut bus) = machine(&[0xed, 0xb8, 0xed, 0xa0]);
        bus.load(0x4000, &[1, 2, 3, 4]);
        cpu.set_hl(0x4003);
        cpu.set_de(0x4005);
        cpu.set_bc(4);
        cpu.set_af(0x2200);
        run_until(&mut cpu, &mut bus, 2);
        assert_eq!(bus.memory[0x4002..0x4006], [1, 2, 3, 4]);
        // The last byte moved: 1 (from 0x4000); 0x22 + 1 = 0x23: bit 1 → Y.
        assert_eq!(cpu.f(), FLAG_Y);
        cpu.set_hl(0x4005);
        cpu.set_bc(2);
        cpu.step(&mut bus);
        // 0x22 + 4 = 0x26: bit 1 → Y, bit 3 clear; BC = 1: P/V.
        assert_eq!(cpu.f(), FLAG_Y | PARITY);
        assert_eq!(cpu.bc(), 1);
    }

    #[test]
    fn block_repeat_flags_come_from_the_pc() {
        // Going round, X and Y come from the PC's high byte (0x28 here).
        let mut bus = TestBus::new();
        bus.load(0x2800, &[0xed, 0xb0]);
        let mut cpu = Cpu::new();
        cpu.set_pc(0x2800);
        cpu.set_hl(0x4000);
        cpu.set_de(0x5000);
        cpu.set_bc(3);
        cpu.set_af(0);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc(), cpu.wz()), (0x2800, 0x2801));
        assert_eq!(cpu.f(), FLAG_X | FLAG_Y | PARITY);
        // CPIR the same way.
        bus.load(0x2800, &[0xed, 0xb1]);
        cpu.set_af(0xff00);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x2800);
        assert_eq!(cpu.f() & (FLAG_X | FLAG_Y), FLAG_X | FLAG_Y);
    }

    #[test]
    fn block_compares() {
        // CPIR finds 3 in 1 2 3 4: stops with Z, BC = 2 left (P/V), HL past it.
        let (mut cpu, mut bus) = machine(&[0xed, 0xb1, 0x00]);
        bus.load(0x4000, &[1, 2, 3, 4]);
        cpu.set_hl(0x4000);
        cpu.set_bc(5);
        cpu.set_af(0x0301);
        let clocks = run_until(&mut cpu, &mut bus, 2);
        assert_eq!(clocks, 2 * 21 + 16);
        assert_eq!((cpu.hl(), cpu.bc()), (0x4003, 2));
        assert_eq!(cpu.f(), ZERO | PARITY | SUBTRACT | CARRY, "C kept");
        assert_eq!(cpu.wz(), 0x0002, "the PC + 1 of the last round, then + 1");

        // CPDR not finding: stops with BC = 0, P/V clear.
        let (mut cpu, mut bus) = machine(&[0xed, 0xb9, 0x00]);
        bus.load(0x4000, &[0x10, 0x20, 0x30]);
        cpu.set_hl(0x4002);
        cpu.set_bc(3);
        cpu.set_af(0x0800);
        run_until(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.hl(), cpu.bc()), (0x3fff, 0));
        // The last: 0x08 − 0x10 = 0xf8, no half borrow (8 − 0): n = 0xf8, bit 3 → X.
        assert_eq!(cpu.f(), SIGN | FLAG_X | SUBTRACT);

        // CPI against the documented formula.
        let mut bus = TestBus::new();
        bus.load(0, &[0xed, 0xa1]);
        let mut cpu = Cpu::new();
        for a in 0..=255u8 {
            for v in 0..=255u8 {
                bus.memory[0x4000] = v;
                cpu.set_hl(0x4000);
                alu_step(&mut cpu, &mut bus, 0, u16::from_be_bytes([a, CARRY]), 1);
                let r = a.wrapping_sub(v);
                let half = (a & 15) < (v & 15);
                let n = r.wrapping_sub(u8::from(half));
                let mut want = (sz53(r) & (SIGN | ZERO)) | SUBTRACT | CARRY | (n & FLAG_X);
                if half {
                    want |= HALF_CARRY;
                }
                if n & 2 != 0 {
                    want |= FLAG_Y;
                }
                assert_eq!(cpu.f(), want, "CPI {a:#04x} {v:#04x}");
            }
        }
    }

    /// The documented flags of INI, IND, OUTI and OUTD: `k` the byte plus C ± 1 (or L).
    fn block_io_reference(b: u8, value: u8, k: u16) -> u8 {
        let mut f = sz53(b) | parity((k as u8 & 7) ^ b);
        if value & 0x80 != 0 {
            f |= SUBTRACT;
        }
        if k > 255 {
            f |= HALF_CARRY | CARRY;
        }
        f
    }

    #[test]
    fn block_inputs_and_outputs() {
        // INIR: 3 bytes from port C = 0x10, B on the high byte counting down 3, 2, 1.
        let (mut cpu, mut bus) = machine(&[0xed, 0xb2, 0x00]);
        bus.inputs.extend([0xa1, 0x02, 0x83]);
        cpu.set_bc(0x0310);
        cpu.set_hl(0x4000);
        let clocks = run_until(&mut cpu, &mut bus, 2);
        assert_eq!(clocks, 2 * 21 + 16);
        assert_eq!(bus.input_ports, [0x0310, 0x0210, 0x0110]);
        assert_eq!(bus.memory[0x4000..0x4003], [0xa1, 0x02, 0x83]);
        assert_eq!((cpu.bc(), cpu.hl()), (0x0010, 0x4003));
        assert_eq!(cpu.f(), block_io_reference(0, 0x83, 0x11 + 0x83));

        // OTDR: 2 bytes down from 0x4001, B decremented before its output.
        let (mut cpu, mut bus) = machine(&[0xed, 0xbb, 0x00]);
        bus.load(0x4000, &[0x55, 0xf0]);
        cpu.set_bc(0x0220);
        cpu.set_hl(0x4001);
        run_until(&mut cpu, &mut bus, 2);
        assert_eq!(bus.outputs, [(0x0120, 0xf0), (0x0020, 0x55)]);
        assert_eq!(cpu.hl(), 0x3fff);
        assert_eq!(cpu.f(), block_io_reference(0, 0x55, 0xff + 0x55));
        assert_eq!(cpu.wz(), 0x001f, "BC − 1 after the last");

        // INI, IND, OUTI, OUTD once each against the formula.
        let mut bus = TestBus::new();
        bus.load(0, &[0xed, 0xa2, 0xed, 0xaa, 0xed, 0xa3, 0xed, 0xab]);
        let mut cpu = Cpu::new();
        for b in [0u8, 1, 2, 0x10, 0x80, 0xff] {
            for c in [0u8, 1, 0x7f, 0xfe, 0xff] {
                for value in [0u8, 1, 0x7f, 0x80, 0xa5, 0xff] {
                    let bc = u16::from_be_bytes([b, c]);
                    let nb = b.wrapping_sub(1);
                    for (pc, delta) in [(0u16, 1u8), (2, 0xff)] {
                        bus.inputs.push_back(value);
                        cpu.set_hl(0x4000);
                        alu_step(&mut cpu, &mut bus, pc, 0, bc);
                        let k = u16::from(c.wrapping_add(delta)) + u16::from(value);
                        assert_eq!(cpu.f(), block_io_reference(nb, value, k), "IN {b} {c}");
                    }
                    for (pc, delta) in [(4u16, 1u16), (6, 0xffff)] {
                        bus.memory[0x4000] = value;
                        cpu.set_hl(0x4000);
                        alu_step(&mut cpu, &mut bus, pc, 0, bc);
                        let l = 0x4000u16.wrapping_add(delta) as u8;
                        let k = u16::from(l) + u16::from(value);
                        assert_eq!(cpu.f(), block_io_reference(nb, value, k), "OUT {b} {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn block_io_repeat_flags() {
        // INIR and OTIR going round: X and Y from the PC's high byte; with C set, H from B's
        // low nibble crossing, P/V XORed with the parity of (B ± 1) & 7 and 1; without C, with
        // B & 7's (D. Banks's findings, as in MAME).
        let mut bus = TestBus::new();
        bus.load(0x3000, &[0xed, 0xb2, 0xed, 0xb3]);
        let mut cpu = Cpu::new();
        for b in 2..=255u8 {
            for (c, value) in [(0x00u8, 0x10u8), (0xff, 0x05), (0xf0, 0x90), (0x00, 0x80)] {
                for pc in [0x3000u16, 0x3002] {
                    bus.inputs.clear();
                    bus.inputs.push_back(value);
                    bus.memory[0x40ff] = value;
                    cpu.set_pc(pc);
                    cpu.set_hl(0x40ff);
                    cpu.set_bc(u16::from_be_bytes([b, c]));
                    cpu.set_af(0);
                    assert_eq!(cpu.step(&mut bus), 21);
                    assert_eq!(cpu.pc(), pc);
                    let nb = b - 1;
                    let k = if pc == 0x3000 {
                        u16::from(c.wrapping_add(1)) + u16::from(value)
                    } else {
                        // L after the increment: 0x00.
                        u16::from(value)
                    };
                    let base = block_io_reference(nb, value, k);
                    let mut want = (base & !(FLAG_X | FLAG_Y)) | (0x30 & (FLAG_X | FLAG_Y));
                    let mut p = base & PARITY != 0;
                    if base & CARRY != 0 {
                        want &= !HALF_CARRY;
                        if value & 0x80 != 0 {
                            p ^= parity(nb.wrapping_sub(1) & 7) != 0;
                            if nb & 0x0f == 0 {
                                want |= HALF_CARRY;
                            }
                        } else {
                            p ^= parity(nb.wrapping_add(1) & 7) != 0;
                            if nb & 0x0f == 0x0f {
                                want |= HALF_CARRY;
                            }
                        }
                    } else {
                        p ^= parity(nb & 7) != 0;
                    }
                    p = !p;
                    want = (want & !PARITY) | if p { PARITY } else { 0 };
                    assert_eq!(
                        cpu.f(),
                        want,
                        "{pc:#06x} b {b} c {c:#04x} value {value:#04x}"
                    );
                }
            }
        }
    }

    // ---- I/O ----

    #[test]
    fn io_ports_carry_a_or_b_on_the_high_byte() {
        let (mut cpu, mut bus) = machine(&[
            0x3e, 0x12, // LD A,0x12
            0xd3, 0x34, // OUT (0x34),A
            0xdb, 0x56, // IN A,(0x56)
            0x01, 0x9a, 0x78, // LD BC,0x789a
            0xed, 0x41, // OUT (C),B
            0xed, 0x71, // OUT (C),0
            0xed, 0x50, // IN D,(C)
            0xed, 0x70, // IN (C): the flags only
        ]);
        bus.inputs.extend([0xc3, 0x00, 0x81]);
        run(&mut cpu, &mut bus, 6);
        assert_eq!(
            bus.outputs,
            [(0x1234, 0x12), (0x789a, 0x78), (0x789a, 0x00)]
        );
        assert_eq!(cpu.a(), 0xc3);
        assert_eq!(cpu.wz(), 0x789b);
        cpu.set_af(0x00ff);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.input_ports, [0x1256, 0x789a, 0x789a]);
        assert_eq!(cpu.d(), 0x00);
        // IN (C) of 0x81: S, P (two ones), C kept; nothing loaded.
        assert_eq!(cpu.f(), SIGN | PARITY | CARRY);
        assert_eq!((cpu.a(), cpu.bc(), cpu.de()), (0x00, 0x789a, 0x0000));
    }

    // ---- R, I, the interrupts ----

    #[test]
    fn refresh_register_counts_m1_cycles() {
        let (mut cpu, mut bus) = machine(&[
            0x00, // NOP: 1
            0xcb, 0x00, // RLC B: 2
            0xdd, 0x21, 0, 0, // LD IX,0: 2
            0xdd, 0xcb, 0x00, 0x06, // RLC (IX+0): 2 (its opcode a plain read)
            0xed, 0xa0, // LDI: 2
            0xfd, 0xdd, 0x00, // FD (a NOP), DD NOP: 3
            0x3e, 0xff, // LD A,0xff: 1
            0xed, 0x4f, // LD R,A: R = 0xff
            0x00, 0x00, // 2 more: bit 7 stays
            0xed, 0x5f, // LD A,R
        ]);
        cpu.set_bc(5);
        run(&mut cpu, &mut bus, 5);
        assert_eq!(cpu.r(), 9);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.r(), 12);
        assert_eq!(bus.fetches, 12);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.r(), 0xff);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.r(), 0x81, "the count wraps in 7 bits");
        run(&mut cpu, &mut bus, 1);
        assert_eq!(cpu.a(), 0x83);
        // LD A,I: P/V from IFF2; S, Z, X, Y from the value; C kept.
        let (mut cpu, mut bus) = machine(&[0xfb, 0xed, 0x57, 0xf3, 0xed, 0x57]);
        cpu.set_i(0xa8);
        cpu.set_af(0x00ff);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            (cpu.a(), cpu.f()),
            (0xa8, SIGN | FLAG_Y | FLAG_X | PARITY | CARRY)
        );
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.f(), SIGN | FLAG_Y | FLAG_X | CARRY);
    }

    /// A machine for the interrupt tests: `main` at 0x0100 (SP 0xf000), the IM 1 routine at
    /// 0x0038 (INC D; EI; RETI), the NMI's at 0x0066 (INC E; RETN), RST 28h's at 0x0028
    /// (INC H; RET).
    fn interrupt_machine(main: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0x0028, &[0x24, 0xc9]);
        bus.load(0x0038, &[0x14, 0xfb, 0xed, 0x4d]);
        bus.load(0x0066, &[0x1c, 0xed, 0x45]);
        bus.load(0x0100, main);
        let mut cpu = Cpu::new();
        cpu.set_pc(0x0100);
        cpu.set_sp(0xf000);
        (cpu, bus)
    }

    #[test]
    fn interrupt_mode_1_after_the_ei_delay() {
        // IM 1; EI; NOP; NOP...
        let (mut cpu, mut bus) = interrupt_machine(&[0xed, 0x56, 0xfb, 0x00, 0x00, 0x00]);
        cpu.set_irq(true);
        run(&mut cpu, &mut bus, 2);
        assert!(cpu.iff1() && cpu.iff2());
        assert_eq!(cpu.pc(), 0x0103);
        // The instruction after EI runs first.
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc(), 0x0104);
        let r = cpu.r();
        assert_eq!(cpu.step(&mut bus), 13);
        assert_eq!(
            (cpu.pc(), cpu.sp(), bus.word(0xeffe)),
            (0x0038, 0xeffe, 0x0104)
        );
        assert_eq!(
            (cpu.iff1(), cpu.iff2(), cpu.r(), cpu.wz()),
            (false, false, r + 1, 0x0038)
        );
        assert_eq!(bus.acks, 1);
        // INC D; EI; RETI: the line still asserted, the interrupt comes again right after
        // RETI (EI's delay covers RETI).
        assert_eq!(run(&mut cpu, &mut bus, 3), 4 + 4 + 14);
        assert_eq!((cpu.pc(), cpu.d(), bus.retis), (0x0104, 1, 1));
        assert_eq!(cpu.step(&mut bus), 13);
        assert_eq!(cpu.pc(), 0x0038);
        cpu.set_irq(false);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(run(&mut cpu, &mut bus, 2), 8);
        assert_eq!((cpu.pc(), cpu.d()), (0x0106, 2));
    }

    #[test]
    fn interrupts_wait_for_ei_and_di_blocks_them() {
        // DI; NOP; EI; EI; EI; NOP: none between the EIs, the first after the last EI's next
        // instruction.
        let (mut cpu, mut bus) = interrupt_machine(&[0xf3, 0x00, 0xfb, 0xfb, 0xfb, 0x00, 0x00]);
        cpu.set_im(1);
        cpu.set_irq(true);
        run(&mut cpu, &mut bus, 5);
        assert_eq!(cpu.pc(), 0x0105);
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc(), 0x0106);
        assert_eq!(cpu.step(&mut bus), 13);
        assert_eq!(bus.word(cpu.sp()), 0x0106);
    }

    #[test]
    fn interrupt_mode_2_calls_through_the_vector_table() {
        // IM 2; LD A,0x80; LD I,A; EI; NOP
        let (mut cpu, mut bus) =
            interrupt_machine(&[0xed, 0x5e, 0x3e, 0x80, 0xed, 0x47, 0xfb, 0x00, 0x00]);
        bus.load(0x8010, &[0x00, 0x30]);
        bus.load(0x80ff, &[0x00, 0x31]);
        bus.load(0x3000, &[0xed, 0x4d]); // RETI
        bus.vectors.extend([0x10, 0xff]);
        run(&mut cpu, &mut bus, 5);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 19);
        assert_eq!(
            (cpu.pc(), bus.word(cpu.sp()), cpu.wz()),
            (0x3000, 0x0108, 0x3000)
        );
        run(&mut cpu, &mut bus, 1);
        assert_eq!((cpu.pc(), bus.retis), (0x0108, 1));
        // An odd vector works too (all 8 bits count, as on the chip).
        cpu.set_interrupts_enabled(true);
        assert_eq!(cpu.step(&mut bus), 19);
        assert_eq!(cpu.pc(), 0x3100);
    }

    #[test]
    fn interrupt_mode_0_runs_the_bus_byte() {
        // RST 28h from the bus: 13 states.
        let (mut cpu, mut bus) = interrupt_machine(&[0x00, 0x00, 0x00, 0x00]);
        cpu.set_interrupts_enabled(true);
        cpu.set_irq(true);
        bus.vectors.push_back(0xef);
        assert_eq!(cpu.step(&mut bus), 13);
        assert_eq!((cpu.pc(), bus.word(cpu.sp())), (0x0028, 0x0100));
        cpu.set_irq(false);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.pc(), cpu.h()), (0x0100, 1));

        // CALL nn, its address from two more acknowledges.
        cpu.set_interrupts_enabled(true);
        cpu.set_irq(true);
        bus.vectors.extend([0xcd, 0x34, 0x12]);
        let acks = bus.acks;
        assert_eq!(cpu.step(&mut bus), 19);
        assert_eq!(
            (cpu.pc(), bus.word(cpu.sp()), bus.acks - acks),
            (0x1234, 0x0100, 3)
        );
        // JP nn.
        cpu.set_interrupts_enabled(true);
        bus.vectors.extend([0xc3, 0x00, 0x20]);
        let sp = cpu.sp();
        assert_eq!(cpu.step(&mut bus), 12);
        assert_eq!((cpu.pc(), cpu.sp()), (0x2000, sp));
        // Nothing on the bus: RST 38h.
        cpu.set_interrupts_enabled(true);
        assert_eq!(cpu.step(&mut bus), 13);
        assert_eq!(cpu.pc(), 0x0038);
        // EI from the bus: enabled again, but the next instruction first.
        cpu.set_pc(0x0100);
        cpu.set_interrupts_enabled(true);
        bus.vectors.push_back(0xfb);
        assert_eq!(cpu.step(&mut bus), 6);
        assert!(cpu.iff1());
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc(), 0x0101);
    }

    #[test]
    fn nmi_on_the_rising_edge_and_retn() {
        // EI; NOP...: the NMI keeps IFF1 in IFF2, RETN restores it.
        let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x00, 0x00, 0x00, 0x00, 0x00]);
        cpu.step(&mut bus);
        cpu.set_nmi(true);
        // Unlike INT, the NMI does not wait for EI's delay.
        assert_eq!(cpu.step(&mut bus), 11);
        assert_eq!((cpu.pc(), cpu.iff1(), cpu.iff2()), (0x0066, false, true));
        assert_eq!(bus.word(cpu.sp()), 0x0101);
        assert_eq!(bus.acks, 0, "no acknowledge cycle");
        assert_eq!(run(&mut cpu, &mut bus, 2), 4 + 14);
        assert_eq!((cpu.pc(), cpu.e(), cpu.iff1()), (0x0101, 1, true));
        // The line still high: no new NMI.
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x0104);
        // Low then high: a new one, even with interrupts disabled.
        cpu.set_nmi(false);
        cpu.set_interrupts_enabled(false);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(&mut bus), 11);
        assert_eq!(cpu.pc(), 0x0066);
        // The NMI before a pending INT.
        cpu.set_nmi(false);
        run(&mut cpu, &mut bus, 2);
        cpu.set_interrupts_enabled(true);
        cpu.set_im(1);
        cpu.set_irq(true);
        cpu.set_nmi(true);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x0066);
        assert_eq!(bus.acks, 0);
    }

    #[test]
    fn halt_until_an_interrupt() {
        // EI; HALT; INC A
        let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x76, 0x3c]);
        cpu.set_im(1);
        run(&mut cpu, &mut bus, 2);
        assert!(cpu.halted());
        assert_eq!(cpu.pc(), 0x0102, "on the next instruction");
        let r = cpu.r();
        let fetches = bus.fetches;
        for _ in 0..10 {
            assert_eq!(cpu.step(&mut bus), 4);
        }
        assert_eq!(
            (cpu.pc(), cpu.r(), bus.fetches - fetches),
            (0x0102, r + 10, 10)
        );
        assert_eq!(cpu.a(), 0, "the next instruction does not run");
        cpu.hold_irq();
        assert_eq!(cpu.step(&mut bus), 13);
        assert!(!cpu.halted());
        assert_eq!(bus.word(cpu.sp()), 0x0102);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x0102);
        assert_eq!(cpu.step(&mut bus), 4, "the line dropped at the acknowledge");
        assert_eq!(cpu.a(), 1);

        // An NMI ends HALT too, interrupts disabled.
        let (mut cpu, mut bus) = interrupt_machine(&[0x76, 0x00]);
        run(&mut cpu, &mut bus, 5);
        cpu.set_nmi(true);
        cpu.step(&mut bus);
        assert_eq!(
            (cpu.pc(), bus.word(cpu.sp()), cpu.halted()),
            (0x0066, 0x0101, false)
        );
    }

    #[test]
    fn calls_returns_and_the_stack() {
        let (mut cpu, mut bus) = machine(&[
            0xcd, 0x00, 0x10, // CALL 0x1000
            0xc4, 0x00, 0x11, // CALL NZ,0x1100 (Z set: not taken)
            0xd7, // RST 10h
            0x76,
        ]);
        // PUSH BC; PUSH AF; POP HL; POP DE; RET
        bus.load(0x1000, &[0xc5, 0xf5, 0xe1, 0xd1, 0xc9]);
        bus.load(0x0010, &[0xaf, 0xc8, 0x76]); // XOR A; RET Z
        cpu.set_bc(0xbeef);
        cpu.set_af(0x1234);
        run(&mut cpu, &mut bus, 6);
        assert_eq!(
            (cpu.hl(), cpu.de(), cpu.pc(), cpu.sp()),
            (0x1234, 0xbeef, 3, 0xf000)
        );
        cpu.set_af(0x0040);
        run(&mut cpu, &mut bus, 4);
        assert_eq!((cpu.pc(), cpu.sp()), (7, 0xf000));
        // JR backwards and DJNZ: LD B,5; loop: INC A; DJNZ loop; JR $
        let (mut cpu, mut bus) = machine(&[0x06, 0x05, 0x3c, 0x10, 0xfd, 0x18, 0xfe]);
        let clocks = run_until(&mut cpu, &mut bus, 5);
        assert_eq!(clocks, 7 + 5 * 4 + 4 * 13 + 8);
        assert_eq!(cpu.a(), 5);
        assert_eq!(cpu.step(&mut bus), 12);
        assert_eq!(cpu.pc(), 5);
    }

    #[test]
    fn exchanges() {
        // EX AF,AF'; EXX; EX DE,HL; EX (SP),HL; EX AF,AF'; EXX
        let (mut cpu, mut bus) = machine(&[0x08, 0xd9, 0xeb, 0xe3, 0x08, 0xd9]);
        cpu.set_af(0x1122);
        cpu.set_bc(0x3344);
        cpu.set_de(0x5566);
        cpu.set_hl(0x7788);
        bus.load(0xf000, &[0xcd, 0xab]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.af(), cpu.bc(), cpu.de(), cpu.hl()), (0, 0, 0, 0));
        assert_eq!(
            (cpu.af_alt(), cpu.bc_alt(), cpu.de_alt(), cpu.hl_alt()),
            (0x1122, 0x3344, 0x5566, 0x7788)
        );
        cpu.set_de(0x0102);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            (cpu.de(), cpu.hl(), bus.word(0xf000), cpu.wz()),
            (0, 0xabcd, 0x0102, 0xabcd)
        );
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            (cpu.af(), cpu.bc(), cpu.de(), cpu.hl()),
            (0x1122, 0x3344, 0x5566, 0x7788)
        );
    }

    #[test]
    fn rld_and_rrd() {
        let (mut cpu, mut bus) = machine(&[0xed, 0x6f, 0xed, 0x67, 0xed, 0x67]);
        cpu.set_hl(0x4000);
        cpu.set_af(0x1201);
        bus.memory[0x4000] = 0x34;
        run(&mut cpu, &mut bus, 1);
        assert_eq!((cpu.a(), bus.memory[0x4000]), (0x13, 0x42));
        assert_eq!(cpu.f(), CARRY, "S, Z, P of A; C kept");
        run(&mut cpu, &mut bus, 2);
        // RRD back to 0x12 / 0x34, then to 0x14 / 0x23.
        assert_eq!((cpu.a(), bus.memory[0x4000]), (0x14, 0x23));
        assert_eq!(cpu.f(), PARITY | CARRY);
    }

    // ---- programs ----

    #[test]
    fn program_bcd_counter() {
        // Counts 0 to 99 in BCD in A, storing each count from 0x4000: LD HL,0x4000; XOR A;
        // loop: LD (HL),A; INC HL; ADD A,1; DAA; JR NC,loop; HALT
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
        ]);
        run_until(&mut cpu, &mut bus, 0x0b);
        cpu.step(&mut bus);
        for n in 0..100usize {
            assert_eq!(bus.memory[0x4000 + n], (n / 10 * 16 + n % 10) as u8);
        }
        assert_eq!((cpu.a(), cpu.hl()), (0x00, 0x4064));
        assert!(cpu.halted());
    }

    #[test]
    fn program_multiply() {
        // HL = DE × A (8 × 16 → 16 bits), shift and add:
        // LD HL,0; LD B,8; loop: ADD HL,HL; RLA; JR NC,skip; ADD HL,DE; skip: DJNZ loop; HALT
        let code = [
            0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x76,
        ];
        for (a, de) in [
            (0u8, 0u16),
            (1, 1),
            (13, 17),
            (255, 255),
            (200, 300),
            (7, 9000),
        ] {
            let (mut cpu, mut bus) = machine(&code);
            cpu.set_af(u16::from(a) << 8);
            cpu.set_de(de);
            run_until(&mut cpu, &mut bus, 0x0c);
            assert_eq!(cpu.hl(), u16::from(a).wrapping_mul(de), "{a} × {de}");
        }
    }

    #[test]
    fn program_block_copy_and_compare() {
        // LDIR 256 bytes, then count the differences in IXL:
        // LD HL,0x4000; LD DE,0x5000; LD BC,0x100; LDIR;
        // LD HL,0x5000; LD DE,0x4000; LD B,0; LD IXL,0;
        // loop: LD A,(DE); CP (HL); JR Z,same; INC IXL; same: INC HL; INC DE; DJNZ loop; HALT
        let code = [
            0x21, 0x00, 0x40, 0x11, 0x00, 0x50, 0x01, 0x00, 0x01, 0xed, 0xb0, // copy
            0x21, 0x00, 0x50, 0x11, 0x00, 0x40, 0x06, 0x00, 0xdd, 0x2e, 0x00, // set up
            0x1a, 0xbe, 0x28, 0x02, 0xdd, 0x2c, 0x23, 0x13, 0x10, 0xf6, 0x76, // compare
        ];
        let (mut cpu, mut bus) = machine(&code);
        for i in 0..256 {
            bus.memory[0x4000 + i] = (i * 7) as u8;
        }
        run_until(&mut cpu, &mut bus, 0x20);
        assert_eq!(bus.memory[0x4000..0x4100], bus.memory[0x5000..0x5100]);
        assert_eq!(cpu.ix() & 0xff, 0);

        // Three bytes changed after the copy.
        let (mut cpu, mut bus) = machine(&code);
        run_until(&mut cpu, &mut bus, 0x0b);
        bus.memory[0x5010] ^= 1;
        bus.memory[0x5080] ^= 0x80;
        bus.memory[0x50ff] = !bus.memory[0x50ff];
        run_until(&mut cpu, &mut bus, 0x20);
        assert_eq!(cpu.ix() & 0xff, 3);
    }

    #[test]
    fn snapshots_by_clone() {
        let code = [
            0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
        ];
        let (mut cpu, mut bus) = machine(&code);
        cpu.set_im(1);
        cpu.set_interrupts_enabled(true);
        run(&mut cpu, &mut bus, 100);
        let snapshot = cpu.clone();
        let memory = bus.memory.clone();
        assert_eq!(snapshot, cpu);
        run(&mut cpu, &mut bus, 500);
        let end = cpu.clone();
        let mut again = snapshot.clone();
        let mut bus2 = TestBus::new();
        bus2.memory = memory;
        run(&mut again, &mut bus2, 500);
        assert_eq!(again, end);
        assert_eq!(bus2.memory, bus.memory);
        assert_ne!(snapshot, end);
    }

    // ---- the CP/M exercisers, on request ----

    /// Runs a CP/M program (`.COM`) with BDOS functions 2 and 9 on the console: its output and
    /// the instructions run.
    fn run_cpm(program: &[u8]) -> (String, u64) {
        let mut bus = TestBus::new();
        bus.load(0x0100, program);
        bus.memory[0x0000] = 0x76; // HALT on exit
        bus.memory[0x0005] = 0xc9; // BDOS: RET
        bus.memory[0x0006] = 0x00; // the TPA's top, for the exercisers' stack
        bus.memory[0x0007] = 0xf0;
        let mut cpu = Cpu::new();
        cpu.set_pc(0x0100);
        cpu.set_sp(0xf000);
        let mut output = String::new();
        let mut instructions = 0;
        while !cpu.halted() {
            if cpu.pc() == 0x0005 {
                match cpu.c() {
                    2 => output.push(char::from(cpu.e())),
                    9 => {
                        let mut address = cpu.de();
                        while bus.memory[usize::from(address)] != b'$' {
                            output.push(char::from(bus.memory[usize::from(address)]));
                            address = address.wrapping_add(1);
                        }
                    }
                    _ => {}
                }
            }
            cpu.step(&mut bus);
            instructions += 1;
        }
        (output, instructions)
    }

    /// `ZEXDOC=…/zexdoc.com ZEXALL=…/zexall.com cargo test --release -p femtochess-retro
    /// --lib cpu::z80 -- --ignored --nocapture`: Frank Cringle's exercisers (GPL: never in
    /// the repository).
    #[test]
    #[ignore = "needs the CP/M exercisers (#271)"]
    fn measure_zexdoc_and_zexall() {
        for name in ["ZEXDOC", "ZEXALL"] {
            let Ok(path) = std::env::var(name) else {
                println!("{name} not set");
                continue;
            };
            let program = std::fs::read(&path).expect("the exerciser's file");
            let start = std::time::Instant::now();
            let (output, instructions) = run_cpm(&program);
            println!("{output}");
            println!(
                "{name}: {instructions} instructions in {:?}",
                start.elapsed()
            );
            assert!(!output.contains("ERROR"), "{name} failed");
            assert!(output.contains("Tests complete"));
        }
    }

    /// Instructions per second on this machine (`--ignored --nocapture`, in release).
    #[test]
    #[ignore = "a measure, read by hand"]
    fn measure_speed() {
        // The multiply loop, over and over: LD HL,0; LD B,8; loop: ADD HL,HL; RLA;
        // JR NC,skip; ADD HL,DE; skip: DJNZ loop; INC A; JR start
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x3c, 0x18,
            0xf1,
        ]);
        cpu.set_de(0x1234);
        let steps = 50_000_000u64;
        let start = std::time::Instant::now();
        for _ in 0..steps {
            cpu.step(&mut bus);
        }
        let seconds = start.elapsed().as_secs_f64();
        println!(
            "Z80: {:.1} M instructions/s, {:.0} MHz of Z80 clock",
            steps as f64 / seconds / 1e6,
            cpu.cycles() as f64 / seconds / 1e6
        );
    }
}
