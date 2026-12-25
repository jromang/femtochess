//! The Hitachi HD6301 and HD6303 single-chip microcomputers: a Motorola 6801 core (the 6800 with
//! the D register, MUL, ABX, PSHX…) with Hitachi's additions (AIM, OIM, EIM, TIM, XGDX, SLP, the
//! TRAP on undefined opcodes, fewer cycles), and their on-chip ports, timers and RAM. Follows
//! MAME's `src/devices/cpu/m6800/` (BSD-3-Clause, copyright Aaron Giles).
//!
//! - [`Variant`]: the HD6301V1 and HD6303R have their registers at $00–$14 and 128 bytes of RAM
//!   at $80–$FF; the HD6301X0 and HD6303X theirs at $00–$1D and 192 bytes at $40–$FF; the
//!   HD6301Y0 and HD6303Y theirs at $00–$21 and 256 bytes at $40–$13F (MAME's sizes).
//! - Time is counted in E cycles, a quarter of the crystal's frequency (MAME's clock divided by
//!   4): [`Cpu::step`] runs one instruction, one interrupt's entry, or a slice of the time the
//!   CPU waits (WAI), sleeps (SLP) or stands by, and returns its cycles.
//! - The [`Bus`] answers every address the chip does not decode itself: external memory and
//!   devices, the register addresses a variant leaves outside, and the mask ROM of the parts
//!   that have one (HD6301V1 and HD6301X0 at $F000–$FFFF, HD6301Y0 at $C000–$FFFF), which the
//!   machine supplies as ordinary memory ([`Variant::rom_base`]).
//! - The I/O ports (1 to 7, by their data sheet numbers) reach the bus through
//!   [`Bus::port_read`] and [`Bus::port_write`] with their data direction registers applied as
//!   MAME applies them: an input pin reads the bus, an output pin its latch, and a write gives
//!   the latch on output pins and 1 on input pins.
//! - The 16-bit free-running counter with its output compare (two on the X and Y parts) and
//!   input capture, the X and Y parts' 8-bit timer 2, and their flags, clearing sequences and
//!   interrupts, as MAME has them; IRQ1, IRQ2, NMI, the capture input (TIN) and the strobes (IS3,
//!   IS) are levels the machine sets on the [`Cpu`].
//! - Standby: the STBY pin, and the Y parts' software standby (the RAM control register), stop
//!   the clock until [`Cpu::reset`].
//! - Interrupts are looked at before each instruction, in MAME's order of priority; CLI (when it
//!   clears the mask) and TAP let one more instruction run first, as in MAME. An entry takes 12
//!   cycles (4 after WAI, which stacked the registers), a TRAP 16. Bits 7 and 6 of the
//!   condition codes always read 1, as on the chip (MAME lets TAP and RTI clear them).
//! - The SCI has its registers and flags; it sends a written byte at once and never receives,
//!   unless [`Cpu::set_serial_pins`] has it shift its bits through P24 and P23 at the rate the
//!   program sets, as MAME does.
//!
//! Left out: the SCI's clocked synchronous mode, the port 3 handshake output (OS3/SC2), the mode
//! pins, the RAM enable bit (MAME ignores it too), the X and Y parts' halt and memory-ready
//! inputs, and the address traps.

use super::Halt;
use exec::EXT;
use peripherals::{
    CMF, ECMI, EOCI2, ICF, IEDG, IS3_ENABLE, IS3_FLAG, OCF, OCF2, ORFE, P3_LATCH, RDRF, RIE, T2E,
    TDRE, TIE, TOF,
};
pub use variant::Variant;
use variant::{Family, Reg};

mod exec;
mod idioms;
mod peripherals;
mod variant;

/// Condition code bits: half carry, interrupt mask, negative, zero, overflow, carry. Bits 7 and
/// 6 always read 1.
const H: u8 = 0x20;
const I: u8 = 0x10;
const N: u8 = 0x08;
const Z: u8 = 0x04;
const V: u8 = 0x02;
const C: u8 = 0x01;
const NZVC: u8 = N | Z | V | C;

/// The interrupt vectors, highest first.
pub const VECTOR_RESET: u16 = 0xfffe;
pub const VECTOR_NMI: u16 = 0xfffc;
pub const VECTOR_SWI: u16 = 0xfffa;
/// IRQ1, and the port 3 (V parts) or port 6 (Y parts) strobe.
pub const VECTOR_IRQ1: u16 = 0xfff8;
/// Input capture.
pub const VECTOR_ICI: u16 = 0xfff6;
/// Output compare (both of them on the X and Y parts).
pub const VECTOR_OCI: u16 = 0xfff4;
/// Counter overflow.
pub const VECTOR_TOI: u16 = 0xfff2;
/// Serial.
pub const VECTOR_SCI: u16 = 0xfff0;
/// Undefined opcode.
pub const VECTOR_TRAP: u16 = 0xffee;
/// Timer 2 compare match (X and Y parts).
pub const VECTOR_CMI: u16 = 0xffec;
/// IRQ2 (X and Y parts).
pub const VECTOR_IRQ2: u16 = 0xffea;

/// The longest slice of time a step lets go by while the CPU waits, sleeps or stands by, in
/// cycles: the machine's inputs are looked at between steps.
pub const IDLE_SLICE: u32 = 16;

/// What the machine around the chip answers.
pub trait Bus {
    /// Reads `address`, which the chip does not decode itself.
    fn read(&mut self, address: u16) -> u8;

    /// Writes `address`, which the chip does not decode itself.
    fn write(&mut self, address: u16, value: u8);

    /// The pins of `port` (1 to 7) as the machine drives them; the CPU keeps the output pins'
    /// bits from its latch. Unconnected pins read high.
    fn port_read(&mut self, port: u8) -> u8 {
        let _ = port;
        0xff
    }

    /// The CPU has written `port` (1 to 7) or its direction: `value` is MAME's output (the latch
    /// on output pins, 1 on input pins; port 2 of the V parts gives its 5 pins, port 7 its 5).
    fn port_write(&mut self, port: u8, value: u8) {
        let _ = (port, value);
    }
}

/// Whether the CPU runs, waits for an interrupt with its registers stacked (WAI), or sleeps
/// (SLP).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Run {
    Running,
    Waiting,
    Sleeping,
}

// Only clear CHECK_IRQ when irq_vector finds no request. CLI and TAP
// inhibit interrupt delivery for one instruction even when a line is high.
const CHECK_IRQ: u8 = 1;
const NMI_PENDING: u8 = 2;
const STANDBY: u8 = 4;
const INHIBIT: u8 = 8;

/// Cycles an interrupt's entry takes, registers stacked; 4 after WAI, which stacked them.
const ENTRY: u32 = 12;
const ENTRY_AFTER_WAI: u32 = 4;

/// An HD6301 or HD6303: its registers (public: A, B, X, SP, PC and the condition codes), its
/// on-chip peripherals and RAM, its time. A clone is a snapshot.
#[derive(Clone, Debug)]
pub struct Cpu {
    pub a: u8,
    pub b: u8,
    pub x: u16,
    pub sp: u16,
    pub pc: u16,
    pub cc: u8,
    variant: Variant,
    family: Family,
    map: [Reg; 0x40],
    ram_start: u16,
    /// Addresses below it are the chip's to decode.
    internal_end: u16,
    ram: [u8; 256],
    run: Run,
    /// Requests checked at instruction boundaries. Pack these into one
    /// byte so an ordinary step needs a single load to check all four.
    pending: u8,
    /// E cycles since the CPU was made, less the counter's: the two go on together but in
    /// standby and when the counter is written, so that a step adds to one only.
    cycles_offset: u64,
    nmi_line: bool,
    irq1: bool,
    irq2: bool,
    tin: bool,
    is3: bool,
    ram_ctrl: u8,
    // Ports 1 to 7, by index 0 to 6.
    ddr: [u8; 7],
    latch: [u8; 7],
    input_override: [u8; 7],
    port2_written: bool,
    p3csr: u8,
    port3_latched: bool,
    pending_isf_clear: bool,
    p6csr: u8,
    /// The free-running counter, never wrapped: the register is its low 16 bits.
    counter: u64,
    /// Elapsed cycles within run_slice. Register accesses and the end
    /// of the slice commit these before anyone can see the timers.
    elapsed: u32,
    deadline: u32,
    /// The high byte written to the counter, until the low byte (HD6301).
    counter_latch: u8,
    ocr: [u16; 2],
    /// When each output compare next matches, on the counter's unwrapped scale.
    oc_at: [u64; 2],
    tof_at: u64,
    next_event: u64,
    icr: u16,
    tcsr: u8,
    /// The flags set since TCSR was last read: those a clearing sequence does not clear.
    pending_tcsr: u8,
    tcsr2: u8,
    pending_tcsr2: u8,
    t2cnt: u8,
    tconr: u8,
    tcsr3: u8,
    tout3: bool,
    t2cnt_written: bool,
    rmcr: u8,
    trcsr: u8,
    rdr: u8,
    tdr: u8,
    tdre_read: bool,
    orfe_read: bool,
    rdrf_read: bool,
    sci: Sci,
}

/// The SCI's transfers bit by bit through its pins ([`Cpu::set_serial_pins`]), as MAME's
/// `m6801.cpp` shifts them.
#[derive(Clone, Debug)]
struct Sci {
    pins: bool,
    /// E cycles between two bit times from the internal clock (E/16 to E/4096); 0 when the SCI
    /// runs on timer 2 or an external clock.
    period: u64,
    /// The next bit time from the internal clock, on the counter's scale.
    at: u64,
    /// Timer 2's matches since the last bit time: 32 make one.
    t2_matches: u8,
    /// The transmitter has sent its ten idle bits after TE was set.
    tx_ready: bool,
    tx_bits: u8,
    shift: u8,
    /// The P24 output.
    tx: bool,
    rx_bits: u8,
    rx_shift: u8,
}

impl Sci {
    fn new() -> Sci {
        Sci {
            pins: false,
            period: 0,
            at: u64::MAX,
            t2_matches: 0,
            tx_ready: false,
            tx_bits: 0,
            shift: 0,
            tx: true,
            rx_bits: 0,
            rx_shift: 0,
        }
    }
}

impl Cpu {
    /// A chip as MAME starts it: everything zero. [`Cpu::reset`] then starts its program.
    pub fn new(variant: Variant) -> Cpu {
        let family = variant.family();
        let (ram_start, ram_size) = variant.ram();
        Cpu {
            a: 0,
            b: 0,
            x: 0,
            sp: 0,
            pc: 0,
            cc: 0xc0,
            variant,
            family,
            map: variant.registers(),
            ram_start,
            internal_end: ram_start + ram_size as u16,
            ram: [0; 256],
            run: Run::Running,
            pending: CHECK_IRQ,
            cycles_offset: 0,
            nmi_line: false,
            irq1: false,
            irq2: false,
            tin: false,
            is3: false,
            ram_ctrl: 0,
            ddr: [0; 7],
            latch: [0; 7],
            input_override: [0; 7],
            port2_written: false,
            p3csr: 0,
            port3_latched: false,
            pending_isf_clear: false,
            p6csr: 0,
            counter: 0,
            elapsed: 0,
            deadline: 0,
            counter_latch: 0,
            ocr: [0; 2],
            oc_at: [u64::MAX; 2],
            tof_at: u64::MAX,
            next_event: u64::MAX,
            icr: 0,
            tcsr: 0,
            pending_tcsr: 0,
            tcsr2: 0,
            pending_tcsr2: 0,
            t2cnt: 0,
            tconr: 0,
            tcsr3: 0,
            tout3: false,
            t2cnt_written: false,
            rmcr: 0,
            trcsr: 0,
            rdr: 0,
            tdr: 0,
            tdre_read: false,
            orfe_read: false,
            rdrf_read: false,
            sci: Sci::new(),
        }
    }

    pub fn variant(&self) -> Variant {
        self.variant
    }

    /// The reset: the program starts at the reset vector, interrupts masked, the ports inputs,
    /// the timers at their initial values, standby left. The RAM and the port latches stay.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        self.cc = 0xc0 | I;
        self.pc = self.read16(bus, VECTOR_RESET);
        self.run = Run::Running;
        self.pending = CHECK_IRQ;
        self.nmi_line = false;
        self.ddr = [0; 7];
        self.p3csr = 0;
        self.port3_latched = false;
        self.pending_isf_clear = false;
        self.port2_written = false;
        self.tcsr = 0;
        self.pending_tcsr = 0;
        self.cycles_offset = self.cycles_offset.wrapping_add(self.counter);
        self.counter = 0;
        self.counter_latch = 0;
        self.ocr = [0xffff; 2];
        self.oc_at = [0xffff, u64::MAX];
        self.tof_at = 0xffff;
        self.trcsr = TDRE;
        self.rmcr = 0;
        self.tdre_read = false;
        self.orfe_read = false;
        self.rdrf_read = false;
        self.sci = Sci {
            pins: self.sci.pins,
            ..Sci::new()
        };
        match self.family {
            Family::V => self.ram_ctrl |= 0x40,
            Family::X | Family::Y => {
                self.ram_ctrl =
                    (self.ram_ctrl & 0x80) | if self.family == Family::X { 0x7c } else { 0x78 };
                self.oc_at[1] = 0xffff;
                self.tcsr2 = 0;
                self.pending_tcsr2 = 0;
                self.t2cnt = 0;
                self.tconr = 0xff;
                self.tcsr3 = 0;
                self.tout3 = false;
                self.t2cnt_written = false;
                self.p6csr = 7;
            }
        }
        if self.variant == Variant::Hd6301X0 {
            // Port 4 is output only.
            self.ddr[3] = 0xff;
        }
        self.next_event = self.oc_at[0].min(self.oc_at[1]).min(self.tof_at);
    }

    /// E cycles since the CPU was made, the time of standby included.
    pub fn cycles(&self) -> u64 {
        self.counter.wrapping_add(self.cycles_offset)
    }

    /// Whether the clock is stopped by standby, until a reset.
    pub fn standby(&self) -> bool {
        self.pending & STANDBY != 0
    }

    /// Whether the CPU waits for an interrupt, after WAI or SLP.
    pub fn waiting(&self) -> bool {
        self.run != Run::Running
    }

    /// The internal RAM, from its first address ([`Variant::ram`]).
    pub fn ram(&self) -> &[u8] {
        &self.ram[..self.variant.ram().1]
    }

    pub fn ram_mut(&mut self) -> &mut [u8] {
        let size = self.variant.ram().1;
        &mut self.ram[..size]
    }

    /// The output latch of `port` (1 to 7).
    pub fn port_latch(&self, port: u8) -> u8 {
        self.latch[usize::from(port.clamp(1, 7) - 1)]
    }

    /// The data direction of `port` (1 to 7): a set bit is an output.
    pub fn port_ddr(&self, port: u8) -> u8 {
        self.ddr[usize::from(port.clamp(1, 7) - 1)]
    }

    /// Makes the `mask` pins of `port` (1 to 6) read the bus even when they are outputs, as a
    /// device that pulls them (MAME's `in_pN_override_mask`).
    pub fn set_input_override(&mut self, port: u8, mask: u8) {
        self.input_override[usize::from(port.clamp(1, 7) - 1)] = mask;
    }

    /// The IRQ1 input, active when `true` (the X and Y parts take it only once their RAM control
    /// register enables it).
    pub fn set_irq1(&mut self, level: bool) {
        self.irq1 = level;
        self.pending |= CHECK_IRQ;
    }

    /// The IRQ2 input of the X and Y parts, active when `true`, enabled by the RAM control
    /// register.
    pub fn set_irq2(&mut self, level: bool) {
        self.irq2 = level;
        self.pending |= CHECK_IRQ;
    }

    /// The NMI input, active when `true`: its rising edge requests the interrupt.
    pub fn set_nmi(&mut self, level: bool) {
        if level && !self.nmi_line {
            self.pending |= NMI_PENDING;
        }
        self.nmi_line = level;
    }

    /// The input capture pin (TIN, P20): the edge TCSR selects latches the counter.
    pub fn set_tin(&mut self, level: bool) {
        if level == self.tin {
            return;
        }
        self.tin = level;
        let active = if self.tcsr & IEDG != 0 { level } else { !level };
        if active {
            self.tcsr |= ICF;
            self.pending_tcsr |= ICF;
            self.icr = self.counter as u16;
            self.pending |= CHECK_IRQ;
        }
    }

    /// The strobe input: on the V parts IS3, whose rising edge latches port 3 when its control
    /// register asks; on the Y parts IS (P54), whose falling edge sets port 6's flag.
    pub fn set_is3<B: Bus>(&mut self, bus: &mut B, level: bool) {
        match self.family {
            Family::V if level && !self.is3 => {
                if !self.port3_latched && self.p3csr & P3_LATCH != 0 {
                    let ddr = self.ddr[2] & !self.input_override[2];
                    self.latch[2] = (bus.port_read(3) & !ddr) | (self.latch[2] & ddr);
                    self.port3_latched = true;
                    self.p3csr |= IS3_FLAG;
                }
            }
            Family::Y if !level && self.is3 => {
                self.p6csr |= 0x80;
                self.pending_isf_clear = false;
            }
            _ => {}
        }
        self.is3 = level;
        self.pending |= CHECK_IRQ;
    }

    /// Makes the SCI shift its bits through its pins, as MAME does: P24 sends them and P23 is
    /// read at each bit time, at the rate RMCR programs (E/16 to E/4096, or on the X and Y parts
    /// one bit every 32 matches of timer 2), one start bit, eight data bits, one stop bit.
    /// Without it, a byte written is sent at once and nothing is received.
    pub fn set_serial_pins(&mut self, on: bool) {
        self.sci.pins = on;
        self.set_sci_clock();
    }

    /// The SCI's bit time in E cycles and when its next bit time falls ([`Cpu::cycles`]), while
    /// its pins are in use and its clock is internal (E or timer 2).
    pub fn serial_clock(&self) -> Option<(u64, u64)> {
        if !self.sci.pins {
            return None;
        }
        if self.sci.period != 0 {
            let next = self.cycles() + self.sci.at.saturating_sub(self.counter);
            return Some((self.sci.period, next));
        }
        if !self.sci_on_timer2() || self.tcsr3 & T2E == 0 {
            return None;
        }
        let prescale = match self.tcsr3 & 3 {
            0 => 1,
            1 => 8,
            2 => 128,
            _ => return None,
        };
        let match_period = (u64::from(self.tconr) + 1) * prescale;
        let left = u64::from(31 - self.sci.t2_matches.min(31));
        let next = self.cycles() + self.timer2_due() + left * match_period;
        Some((32 * match_period, next))
    }

    /// The STBY pin: active, it stops the clock until a reset.
    pub fn set_standby(&mut self, level: bool) {
        if level {
            self.pending |= STANDBY;
        }
    }

    /// Runs one instruction, or takes one interrupt, or lets the time go by while the CPU
    /// waits, sleeps or stands by (at most [`IDLE_SLICE`] cycles, up to the next timer event).
    /// Returns the E cycles it took. Always inlined: in the machine's loop, the step saves and
    /// restores no host registers; each call site is a copy of the core (about 31 KB on RV32),
    /// so a machine calls it from its loop only.
    #[inline(always)]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        // One test in the usual case: running, nothing to look at before the instruction.
        if (self.pending != 0 || self.run != Run::Running)
            && let Some(cycles) = self.before_instruction(bus)
        {
            return cycles;
        }
        let cycles = self.execute(bus);
        self.advance(bus, cycles);
        cycles
    }

    /// Run to a board deadline. Ordinary ROM instructions only need to
    /// test the next timer boundary. Finish the instruction crossing it
    /// before servicing an interrupt, just as in step().
    pub(crate) fn run_slice<B: Bus>(
        &mut self,
        bus: &mut B,
        mut used: u32,
        budget: u32,
        mut mark: impl FnMut(&mut B, u32),
    ) {
        self.deadline = self.timer_deadline();
        while used < budget {
            mark(bus, used);
            if (self.pending != 0 || self.run != Run::Running)
                && let Some(cycles) = self.before_instruction(bus)
            {
                used += cycles;
                self.deadline = self.timer_deadline();
                continue;
            }
            let cycles = self.execute(bus);
            used += cycles;
            self.elapsed += cycles;
            if self.elapsed >= self.deadline {
                self.commit_time(bus);
                self.deadline = self.timer_deadline();
            }
        }
        self.commit_time(bus);
    }

    fn timer_deadline(&self) -> u32 {
        self.timer2_due()
            .min(self.next_event.saturating_sub(self.counter))
            .min(u64::from(u32::MAX)) as u32
    }

    #[inline(never)]
    fn commit_time<B: Bus>(&mut self, bus: &mut B) {
        if self.elapsed != 0 {
            let cycles = std::mem::take(&mut self.elapsed);
            self.advance(bus, cycles);
            self.deadline = 0;
        }
    }

    /// Standby, the inhibition after CLI and TAP, the interrupts, WAI and SLP: the cycles of the
    /// step if one of them takes it, `None` if the instruction runs.
    fn before_instruction<B: Bus>(&mut self, bus: &mut B) -> Option<u32> {
        if self.pending & STANDBY != 0 {
            self.commit_time(bus);
            self.cycles_offset = self.cycles_offset.wrapping_add(u64::from(IDLE_SLICE));
            return Some(IDLE_SLICE);
        }
        if self.pending & INHIBIT != 0 {
            self.pending &= !INHIBIT;
        } else {
            if self.pending & NMI_PENDING != 0 {
                self.pending &= !NMI_PENDING;
                return Some(self.interrupt(bus, VECTOR_NMI));
            }
            // Any request ends SLP, masked or not.
            if (self.cc & I == 0 || self.run == Run::Sleeping) && self.pending & CHECK_IRQ != 0 {
                match self.irq_vector() {
                    None => self.pending &= !CHECK_IRQ,
                    Some(vector) => {
                        if self.run == Run::Sleeping {
                            self.run = Run::Running;
                        }
                        if self.cc & I == 0 {
                            return Some(self.interrupt(bus, vector));
                        }
                    }
                }
            }
        }
        if self.run != Run::Running {
            self.commit_time(bus);
            let slice = u64::from(IDLE_SLICE)
                .min(self.next_event.saturating_sub(self.counter))
                .min(self.timer2_due())
                .max(1) as u32;
            self.advance(bus, slice);
            return Some(slice);
        }
        None
    }

    // ---- Interrupts ----

    /// The vector of the maskable request with the highest priority, masked or not.
    fn irq_vector(&self) -> Option<u16> {
        let irq1 = match self.family {
            Family::V => self.irq1 || self.p3csr & (IS3_ENABLE | IS3_FLAG) == IS3_ENABLE | IS3_FLAG,
            Family::X => self.irq1 && self.ram_ctrl & 1 != 0,
            Family::Y => (self.irq1 && self.ram_ctrl & 1 != 0) || self.p6csr & 0xc0 == 0xc0,
        };
        if irq1 {
            return Some(VECTOR_IRQ1);
        }
        // Each flag with its enable, three bits lower.
        let timer = self.tcsr & (self.tcsr << 3) & (ICF | OCF | TOF);
        if timer & ICF != 0 {
            return Some(VECTOR_ICI);
        }
        if timer & OCF != 0 || (self.tcsr2 & (OCF2 | EOCI2) == OCF2 | EOCI2) {
            return Some(VECTOR_OCI);
        }
        if timer & TOF != 0 {
            return Some(VECTOR_TOI);
        }
        if self.family != Family::V {
            if self.tcsr3 & (CMF | ECMI) == CMF | ECMI {
                return Some(VECTOR_CMI);
            }
            if self.irq2 && self.ram_ctrl & 2 != 0 {
                return Some(VECTOR_IRQ2);
            }
        }
        let sci = (self.trcsr & RIE != 0 && self.trcsr & (RDRF | ORFE) != 0)
            || self.trcsr & (TIE | TDRE) == TIE | TDRE;
        sci.then_some(VECTOR_SCI)
    }

    /// Takes the interrupt at `vector`: stacks the registers (unless WAI did), masks the
    /// interrupts, jumps.
    fn interrupt<B: Bus>(&mut self, bus: &mut B, vector: u16) -> u32 {
        self.commit_time(bus);
        let cycles = if self.run == Run::Waiting {
            ENTRY_AFTER_WAI
        } else {
            self.push_all(bus);
            ENTRY
        };
        self.run = Run::Running;
        self.cc |= I;
        self.pc = self.read16(bus, vector);
        self.advance(bus, cycles);
        cycles
    }

    fn push_all<B: Bus>(&mut self, bus: &mut B) {
        self.push16(bus, self.pc);
        self.push16(bus, self.x);
        self.push(bus, self.a);
        self.push(bus, self.b);
        self.push(bus, self.cc);
    }

    // ---- Memory ----

    /// A read: the chip's registers and RAM out of line (instructions and extended operands are
    /// seldom there).
    #[inline(always)]
    fn read<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        if address < self.internal_end {
            self.read_internal(bus, address)
        } else {
            bus.read(address)
impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

        }
    }

    #[inline(always)]
    fn write<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        if address < self.internal_end {
            self.write_internal(bus, address, value);
        } else {
            bus.write(address, value);
        }
    }

    /// A read where the internal RAM is likely (direct and indexed operands, the stack): the RAM
    /// inline, the registers out of line. The RAM's offset fits a byte (256 bytes at most): no
    /// bounds check.
    #[inline(always)]
    fn read_ram<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        if address >= self.internal_end {
            bus.read(address)
        } else if address >= self.ram_start {
            self.ram[usize::from((address - self.ram_start) as u8)]
        } else {
            self.read_internal(bus, address)
        }
    }

    #[inline(always)]
    fn write_ram<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        if address >= self.internal_end {
            bus.write(address, value);
        } else if address >= self.ram_start {
            self.ram[usize::from((address - self.ram_start) as u8)] = value;
        } else {
            self.write_internal(bus, address, value);
        }
    }

    /// An operand's read in addressing mode `M`.
    #[inline(always)]
    fn read_operand<const M: u8, B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        if M == EXT {
            self.read(bus, address)
        } else {
            self.read_ram(bus, address)
        }
    }

    #[inline(always)]
    fn write_operand<const M: u8, B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        if M == EXT {
            self.write(bus, address, value);
        } else {
            self.write_ram(bus, address, value);
        }
    }

    #[inline(always)]
    fn read16<B: Bus>(&mut self, bus: &mut B, address: u16) -> u16 {
        let high = self.read(bus, address);
        let low = self.read(bus, address.wrapping_add(1));
        u16::from_be_bytes([high, low])
    }

    #[inline(always)]
    fn read16_operand<const M: u8, B: Bus>(&mut self, bus: &mut B, address: u16) -> u16 {
        let high = self.read_operand::<M, B>(bus, address);
        let low = self.read_operand::<M, B>(bus, address.wrapping_add(1));
        u16::from_be_bytes([high, low])
    }

    #[inline(always)]
    fn write16_operand<const M: u8, B: Bus>(&mut self, bus: &mut B, address: u16, value: u16) {
        let [high, low] = value.to_be_bytes();
        self.write_operand::<M, B>(bus, address, high);
        self.write_operand::<M, B>(bus, address.wrapping_add(1), low);
    }
}

#[cfg(test)]
mod tests;
