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

// Timer control and status register (TCSR) bits.
const OLVL: u8 = 0x01;
const IEDG: u8 = 0x02;
const TOF: u8 = 0x20;
const OCF: u8 = 0x40;
const ICF: u8 = 0x80;
// TCSR2 bits (X and Y parts).
const OE1: u8 = 0x01;
const OE2: u8 = 0x02;
const OLVL2: u8 = 0x04;
const EOCI2: u8 = 0x08;
const OCF2: u8 = 0x20;
// TCSR3 bits (X and Y parts): compare match flag and interrupt enable, timer 2 enable.
const CMF: u8 = 0x80;
const ECMI: u8 = 0x40;
const T2E: u8 = 0x10;
// Serial TRCSR bits.
const RDRF: u8 = 0x80;
const ORFE: u8 = 0x40;
const TDRE: u8 = 0x20;
const RIE: u8 = 0x10;
const TIE: u8 = 0x04;
const TE: u8 = 0x02;
const RE: u8 = 0x08;
const WU: u8 = 0x01;
// Port 3 control and status register (V parts).
const P3_LATCH: u8 = 0x08;
const IS3_ENABLE: u8 = 0x40;
const IS3_FLAG: u8 = 0x80;

/// The chips, by their MAME devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// 4 KB of mask ROM, 128 bytes of RAM, ports 1 to 4.
    Hd6301V1,
    /// The HD6301V1 without ROM.
    Hd6303R,
    /// 4 KB of mask ROM, 192 bytes of RAM, ports 1 to 7, a second output compare, timer 2.
    Hd6301X0,
    /// The HD6301X0 without ROM: ports 1, 3, 4 and 7 make the external bus.
    Hd6303X,
    /// 16 KB of mask ROM, 256 bytes of RAM, the X parts' peripherals and more port control.
    Hd6301Y0,
    /// The HD6301Y0 without ROM: ports 1, 3, 4 and 7 make the external bus.
    Hd6303Y,
}

impl Variant {
    /// Where the mask ROM starts (it ends at $FFFF), if the part has one: the machine maps it.
    pub fn rom_base(self) -> Option<u16> {
        match self {
            Variant::Hd6301V1 | Variant::Hd6301X0 => Some(0xf000),
            Variant::Hd6301Y0 => Some(0xc000),
            Variant::Hd6303R | Variant::Hd6303X | Variant::Hd6303Y => None,
        }
    }

    /// The internal RAM: its first address and its size.
    pub fn ram(self) -> (u16, usize) {
        match self.family() {
            Family::V => (0x80, 128),
            Family::X => (0x40, 192),
            Family::Y => (0x40, 256),
        }
    }

    fn family(self) -> Family {
        match self {
            Variant::Hd6301V1 | Variant::Hd6303R => Family::V,
            Variant::Hd6301X0 | Variant::Hd6303X => Family::X,
            Variant::Hd6301Y0 | Variant::Hd6303Y => Family::Y,
        }
    }

    /// What each of the addresses $00 to $3F is.
    fn registers(self) -> [Reg; 0x40] {
        use Reg::{
            CounterHigh, CounterLow, Ddr1, Ddr1Bit, Ddr2, Ddr2TwoBits, Ddr3, Ddr3Bit, Ddr4, Ddr5,
            Ddr6, External, IcrHigh, IcrLow, Ocr1High, Ocr1Low, Ocr2High, Ocr2Low, P3csr, P6csr,
            Port1, Port2, Port3, Port4, Port5, Port6, Port7, Rcr, Rdr, Rmcr, T2cnt, Tconr, Tcsr,
            Tcsr2, Tcsr3, Tdr, Trcsr,
        };
        let mut map = [External; 0x40];
        let mut set = |entries: &[(usize, Reg)]| {
            for &(address, reg) in entries {
                map[address] = reg;
            }
        };
        match self.family() {
            Family::V => set(&[
                (0x00, Ddr1),
                (0x01, Ddr2),
                (0x02, Port1),
                (0x03, Port2),
                (0x04, Ddr3),
                (0x05, Ddr4),
                (0x06, Port3),
                (0x07, Port4),
                (0x08, Tcsr),
                (0x09, CounterHigh),
                (0x0a, CounterLow),
                (0x0b, Ocr1High),
                (0x0c, Ocr1Low),
                (0x0d, IcrHigh),
                (0x0e, IcrLow),
                (0x0f, P3csr),
                (0x10, Rmcr),
                (0x11, Trcsr),
                (0x12, Rdr),
                (0x13, Tdr),
                (0x14, Rcr),
            ]),
            Family::X | Family::Y => set(&[
                (0x01, Ddr2TwoBits),
                (0x03, Port2),
                (0x08, Tcsr),
                (0x09, CounterHigh),
                (0x0a, CounterLow),
                (0x0b, Ocr1High),
                (0x0c, Ocr1Low),
                (0x0d, IcrHigh),
                (0x0e, IcrLow),
                (0x0f, Tcsr2),
                (0x10, Rmcr),
                (0x11, Trcsr),
                (0x12, Rdr),
                (0x13, Tdr),
                (0x14, Rcr),
                (0x15, Port5),
                (0x16, Ddr6),
                (0x17, Port6),
                (0x19, Ocr2High),
                (0x1a, Ocr2Low),
                (0x1b, Tcsr3),
                (0x1c, Tconr),
                (0x1d, T2cnt),
            ]),
        }
        match self {
            Variant::Hd6301X0 => set(&[
                (0x02, Port1),
                (0x04, Ddr3Bit),
                (0x06, Port3),
                (0x07, Port4),
                (0x18, Port7),
            ]),
            Variant::Hd6301Y0 | Variant::Hd6303Y => {
                set(&[(0x01, Ddr2), (0x20, Ddr5), (0x21, P6csr)]);
                if self == Variant::Hd6301Y0 {
                    set(&[
                        (0x00, Ddr1Bit),
                        (0x02, Port1),
                        (0x04, Ddr3Bit),
                        (0x05, Ddr4),
                        (0x06, Port3),
                        (0x07, Port4),
                        (0x18, Port7),
                    ]);
                }
            }
            _ => {}
        }
        map
    }
}

/// The register layouts: MAME's HD6301V (6801), HD6301X and HD6301Y devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    V,
    X,
    Y,
}

/// An on-chip register, or an address the chip leaves to the bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reg {
    External,
    Ddr1,
    /// The Y parts' port 1 direction: one bit for the whole port.
    Ddr1Bit,
    Ddr2,
    /// The X parts' port 2 direction: bit 0 for P20, bit 1 for P21–P27.
    Ddr2TwoBits,
    Ddr3,
    /// The X and Y parts' port 3 direction: one bit for the whole port.
    Ddr3Bit,
    Ddr4,
    Ddr5,
    Ddr6,
    Port1,
    Port2,
    Port3,
    Port4,
    Port5,
    Port6,
    Port7,
    Tcsr,
    CounterHigh,
    CounterLow,
    Ocr1High,
    Ocr1Low,
    IcrHigh,
    IcrLow,
    P3csr,
    Rmcr,
    Trcsr,
    Rdr,
    Tdr,
    Rcr,
    Tcsr2,
    Ocr2High,
    Ocr2Low,
    Tcsr3,
    Tconr,
    T2cnt,
    P6csr,
}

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

/// Cycles of each opcode on the HD6301 (MAME's `cycles_63701`). The undefined opcodes count 4,
/// and their TRAP 12 more.
#[rustfmt::skip]
const CYCLES: [u8; 256] = [
    // 0  1  2  3  4  5  6  7  8  9  A  B  C  D  E  F
    4, 1, 4, 4, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 0
    1, 1, 4, 4, 4, 4, 1, 1, 2, 2, 4, 1, 4, 4, 4, 4, // 1
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, // 2
    1, 1, 3, 3, 1, 1, 4, 4, 4, 5, 1, 10, 5, 7, 9, 12, // 3
    1, 4, 4, 1, 1, 4, 1, 1, 1, 1, 1, 4, 1, 1, 4, 1, // 4
    1, 4, 4, 1, 1, 4, 1, 1, 1, 1, 1, 4, 1, 1, 4, 1, // 5
    6, 7, 7, 6, 6, 7, 6, 6, 6, 6, 6, 5, 6, 4, 3, 5, // 6
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 4, 3, 5, // 7
    2, 2, 2, 3, 2, 2, 2, 4, 2, 2, 2, 2, 3, 5, 3, 4, // 8
    3, 3, 3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 4, 5, 4, 4, // 9
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // A
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 6, 5, 5, // B
    2, 2, 2, 3, 2, 2, 2, 4, 2, 2, 2, 2, 3, 4, 3, 4, // C
    3, 3, 3, 4, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, // D
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // E
    4, 4, 4, 5, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, // F
];

/// Cycles an interrupt's entry takes, registers stacked; 4 after WAI, which stacked them.
const ENTRY: u32 = 12;
const ENTRY_AFTER_WAI: u32 = 4;

// Addressing modes, for the operand helpers.
const IMM: u8 = 0;
const DIR: u8 = 1;
const IDX: u8 = 2;
const EXT: u8 = 3;

/// Whether a branch (0x20 to 0x2F) is taken: bit `op & 0xF` of the entry of N, Z, V and C (the
/// condition codes' low four bits), a load and a shift instead of a choice among conditions.
const BRANCHES: [u16; 16] = {
    let mut table = [0; 16];
    let mut cc = 0;
    while cc < 16 {
        let (n, z, v, c) = (cc & N != 0, cc & Z != 0, cc & V != 0, cc & C != 0);
        let mut op = 0;
        while op < 16 {
            let condition = match (op >> 1) & 7 {
                0 => true,
                1 => !(c || z),
                2 => !c,
                3 => !z,
                4 => !v,
                5 => !n,
                6 => n == v,
                _ => !z && n == v,
            };
            if condition != (op & 1 != 0) {
                table[cc as usize] |= 1 << op;
            }
            op += 1;
        }
        cc += 1;
    }
    table
};

/// N and Z of an 8-bit result.
#[inline(always)]
fn nz8(r: u8) -> u8 {
    ((r & 0x80) >> 4) | if r == 0 { Z } else { 0 }
}

/// N and Z of a 16-bit result.
#[inline(always)]
fn nz16(r: u16) -> u8 {
    (((r >> 12) as u8) & N) | if r == 0 { Z } else { 0 }
}

/// N, Z, V and C of a 16-bit addition or subtraction `r` of `a` and `b` (MAME's `SET_FLAGS16`).
#[inline(always)]
fn flags16(a: u16, b: u16, r: u32) -> u8 {
    let x = u32::from(a) ^ u32::from(b) ^ r ^ (r >> 1);
    nz16(r as u16) | (((x & 0x8000) >> 14) as u8) | (((r >> 16) as u8) & C)
}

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

    /// Execute a read-only stretch of ROM between two observable events.
    /// Only private RAM may supply operands. If a back edge reproduces
    /// the complete register state, whole laps are interchangeable until
    /// the next timer, interrupt or board deadline.
    pub(crate) fn poll_rom<B: Bus>(
        &mut self,
        bus: &mut B,
        (base, rom): (u32, &[u8]),
        budget: u32,
    ) -> u32 {
        if self.pending != 0
            || self.run != Run::Running
            || self.t2cnt_written
            || base < u32::from(self.internal_end)
        {
            return 0;
        }
        let limit = self
            .timer2_due()
            .min(self.next_event.saturating_sub(self.counter))
            .saturating_sub(1)
            .min(u64::from(budget)) as u32;
        let start = (self.pc, self.a, self.cc);
        let mut used = 0;
        while used < limit {
            let at = u32::from(self.pc).wrapping_sub(base) as usize;
            let Some(&[op, arg, addr]) = rom.get(at..).and_then(|b| b.first_chunk::<3>()) else {
                break;
            };
            if self.pc > 0xfffc {
                break;
            }
            let mut next = self.pc + 2;
            let cost = u32::from(CYCLES[usize::from(op)]);
            if cost > limit - used {
                break;
            }
            match op {
                0x09 if [arg, addr] == [0x26, 0xfd] => {
                    // DEX / BNE back. Never fold the last decrement to zero.
                    let period = cost + u32::from(CYCLES[0x26]);
                    let n = ((limit - used) / period).min(u32::from(self.x.wrapping_sub(1)));
                    if n == 0 {
                        break;
                    }
                    self.x = self.x.wrapping_sub(n as u16);
                    self.cc &= !Z;
                    used += n * period;
                    break;
                }
                0x20..=0x2f => {
                    if self.branch_taken(op) {
                        next = next.wrapping_add_signed(i16::from(arg as i8));
                    }
                }
                0x7b | 0x96 | 0x9a => {
                    let a = u16::from(if op == 0x7b { addr } else { arg });
                    if !(self.ram_start..self.internal_end).contains(&a) {
                        break;
                    }
                    let data = self.ram[usize::from(a - self.ram_start)];
                    if op == 0x7b {
                        next += 1;
                        self.logic(data & arg);
                    } else {
                        self.a = self.logic(if op == 0x96 { data } else { data | self.a });
                    }
                }
                0x81 => {
                    self.sub8(self.a, arg, 0);
                }
                0x85 => {
                    self.logic(self.a & arg);
                }
                _ => break,
            }
            self.pc = next;
            used += cost;
            if (self.pc, self.a, self.cc) == start {
                used = limit - limit % used;
                break;
            }
        }
        if used != 0 {
            self.advance(bus, used);
        }
        used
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

    // ---- Time ----

    /// Lets `cycles` E cycles go by for the timers.
    #[inline(always)]
    fn advance<B: Bus>(&mut self, bus: &mut B, cycles: u32) {
        if self.family != Family::V {
            if self.t2cnt_written {
                self.t2cnt_written = false;
            } else if self.tcsr3 & T2E != 0 {
                self.timer2(bus, cycles);
            }
        }
        self.counter += u64::from(cycles);
        if self.counter >= self.next_event {
            self.timer_events(bus);
        }
    }

    /// The output compares and the overflow the counter has reached.
    fn timer_events<B: Bus>(&mut self, bus: &mut B) {
        if self.counter >= self.oc_at[0] {
            self.oc_at[0] += 0x1_0000;
            self.tcsr |= OCF;
            self.pending_tcsr |= OCF;
            let output = match self.family {
                Family::V => self.ddr[1] & 0x02 != 0,
                Family::X | Family::Y => self.tcsr2 & OE1 != 0,
            };
            if output {
                self.latch[1] = (self.latch[1] & !0x02) | ((self.tcsr & OLVL) << 1);
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.counter >= self.oc_at[1] {
            self.oc_at[1] += 0x1_0000;
            self.tcsr2 |= OCF2;
            self.pending_tcsr2 |= OCF2;
            if self.tcsr2 & OE2 != 0 {
                if self.tcsr2 & OLVL2 != 0 {
                    self.latch[1] |= 0x20;
                } else {
                    self.latch[1] &= !0x20;
                }
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.counter >= self.tof_at {
            self.tof_at += 0x1_0000;
            self.tcsr |= TOF;
            self.pending_tcsr |= TOF;
        }
        while self.counter >= self.sci.at {
            self.sci.at += self.sci.period;
            self.sci_bit_time(bus);
        }
        self.pending |= CHECK_IRQ;
        self.set_next_event();
    }

    fn set_next_event(&mut self) {
        self.next_event = self.oc_at[0]
            .min(self.oc_at[1])
            .min(self.tof_at)
            .min(self.sci.at);
    }

    /// After the counter or an output compare register changed: when each compare matches next.
    fn compares_changed(&mut self) {
        let base = self.counter & !0xffff;
        let now = self.counter as u16;
        let at = |ocr: u16| base + u64::from(ocr) + if ocr >= now { 0 } else { 0x1_0000 };
        self.oc_at[0] = at(self.ocr[0]);
        if self.family != Family::V {
            self.oc_at[1] = at(self.ocr[1]);
        }
        self.set_next_event();
    }

    fn set_counter(&mut self, value: u16) {
        let base = self.counter & !0xffff;
        let counter = base | u64::from(value);
        self.cycles_offset = self
            .cycles_offset
            .wrapping_add(self.counter.wrapping_sub(counter));
        if self.sci.at != u64::MAX {
            // The SCI's clock goes on regardless of the counter: its next bit time keeps its
            // distance from now.
            self.sci.at = (self.sci.at + counter)
                .saturating_sub(self.counter)
                .max(counter);
        }
        self.counter = counter;
        self.tof_at = base | 0xffff;
        self.compares_changed();
    }

    /// Timer 2 counts `cycles` E cycles' worth (X and Y parts).
    #[inline(always)]
    fn timer2<B: Bus>(&mut self, bus: &mut B, cycles: u32) {
        let counts = match self.tcsr3 & 3 {
            0 => cycles,
            1 => (cycles + (self.counter & 0x07) as u32) >> 3,
            2 => (cycles + (self.counter & 0x7f) as u32) >> 7,
            _ => 0, // the external clock
        };
        // Most instructions finish before the next match. A counter
        // written above TCONR wraps before it reaches the compare value.
        if counts <= u32::from(self.tconr.wrapping_sub(self.t2cnt)) {
            self.t2cnt = self.t2cnt.wrapping_add(counts as u8);
        } else {
            // Skip the ticks before the first match. In a long slice
            // this can be most of a timer period.
            let before = self.tconr.wrapping_sub(self.t2cnt);
            self.t2cnt = self.tconr;
            self.timer2_ticks(bus, counts - u32::from(before));
        }
    }

    /// Keep every match, including repeated toggles and serial clock edges.
    #[inline(never)]
    fn timer2_ticks<B: Bus>(&mut self, bus: &mut B, counts: u32) {
        for _ in 0..counts {
            self.t2cnt = self.t2cnt.wrapping_add(1);
            if self.t2cnt == self.tconr.wrapping_add(1) {
                self.t2cnt = 0;
                if self.tcsr3 & 0x08 != 0 {
                    let level = self.tcsr3 & 0x04 != 0;
                    if self.tout3 != level {
                        self.tout3 = level;
                        self.port2_written = true;
                        self.write_port2(bus);
                    }
                } else if self.tcsr3 & 0x04 != 0 {
                    self.tout3 = !self.tout3;
                    self.port2_written = true;
                    self.write_port2(bus);
                }
                if self.sci_on_timer2() {
                    self.sci.t2_matches += 1;
                    if self.sci.t2_matches >= 32 {
                        self.sci.t2_matches = 0;
                        self.sci_bit_time(bus);
                    }
                }
                self.tcsr3 |= CMF;
                self.pending |= CHECK_IRQ;
            }
        }
    }

    /// Cycles until timer 2 next matches, for a sleeping CPU's slices.
    fn timer2_due(&self) -> u64 {
        if self.family == Family::V || self.tcsr3 & T2E == 0 {
            return u64::MAX;
        }
        if self.t2cnt_written {
            return 1;
        }
        let counts = u64::from(
            self.tconr
                .wrapping_add(1)
                .wrapping_sub(self.t2cnt)
                .wrapping_sub(1),
        ) + 1;
        match self.tcsr3 & 3 {
            0 => counts,
            1 => 8 * counts - (self.counter & 0x07),
            2 => 128 * counts - (self.counter & 0x7f),
            _ => u64::MAX,
        }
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

    fn read_internal<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        if address >= self.ram_start {
            return self.ram[usize::from(address - self.ram_start)];
        }
        if address >= 0x40 {
            return bus.read(address);
        }
        self.commit_time(bus);
        // Reading may clear flags: they are looked at again.
        self.pending |= CHECK_IRQ;
        match self.map[usize::from(address)] {
            Reg::External => bus.read(address),
            Reg::Ddr1
            | Reg::Ddr1Bit
            | Reg::Ddr2
            | Reg::Ddr2TwoBits
            | Reg::Ddr3
            | Reg::Ddr3Bit
            | Reg::Ddr4
            | Reg::Ddr5
            | Reg::Ddr6
            | Reg::Tconr
            | Reg::Tdr => 0xff,
            Reg::Port1 => self.port_in(bus, 0),
            Reg::Port2 => self.port_in(bus, 1),
            Reg::Port3 => self.port3_read(bus),
            Reg::Port4 => self.port_in(bus, 3),
            Reg::Port5 => self.port5_read(bus),
            Reg::Port6 => {
                if self.family == Family::Y {
                    self.clear_pending_isf();
                }
                self.port_in(bus, 5)
            }
            Reg::Port7 => 0xe0 | self.latch[6],
            Reg::Tcsr => {
                self.pending_tcsr = 0;
                self.tcsr
            }
            Reg::CounterHigh => {
                if self.pending_tcsr & TOF == 0 {
                    self.tcsr &= !TOF;
                }
                (self.counter >> 8) as u8
            }
            Reg::CounterLow => self.counter as u8,
            Reg::Ocr1High => (self.ocr[0] >> 8) as u8,
            Reg::Ocr1Low => self.ocr[0] as u8,
            Reg::IcrHigh => {
                if self.pending_tcsr & ICF == 0 {
                    self.tcsr &= !ICF;
                }
                (self.icr >> 8) as u8
            }
            Reg::IcrLow => self.icr as u8,
            Reg::P3csr => {
                if self.p3csr & IS3_FLAG != 0 {
                    self.pending_isf_clear = true;
                }
                self.p3csr
            }
            Reg::Rmcr => self.rmcr,
            Reg::Trcsr => {
                self.tdre_read |= self.trcsr & TDRE != 0;
                self.orfe_read |= self.trcsr & ORFE != 0;
                self.rdrf_read |= self.trcsr & RDRF != 0;
                self.trcsr
            }
            Reg::Rdr => {
                if self.orfe_read {
                    self.orfe_read = false;
                    self.trcsr &= !ORFE;
                }
                if self.rdrf_read {
                    self.rdrf_read = false;
                    self.trcsr &= !RDRF;
                }
                self.rdr
            }
            Reg::Rcr => match self.family {
                Family::V => self.ram_ctrl | 0x3f,
                Family::X => self.ram_ctrl | 0x30,
                Family::Y => self.ram_ctrl,
            },
            Reg::Tcsr2 => {
                self.pending_tcsr &= !(ICF | OCF);
                self.pending_tcsr2 = 0;
                self.tcsr2 | (self.tcsr & (ICF | OCF)) | 0x10
            }
            Reg::Ocr2High => (self.ocr[1] >> 8) as u8,
            Reg::Ocr2Low => self.ocr[1] as u8,
            Reg::Tcsr3 => self.tcsr3,
            Reg::T2cnt => self.t2cnt,
            Reg::P6csr => {
                self.pending_isf_clear = true;
                self.p6csr | 7
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn write_internal<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        if address >= self.ram_start {
            self.ram[usize::from(address - self.ram_start)] = value;
            return;
        }
        if address >= 0x40 {
            bus.write(address, value);
            return;
        }
        self.commit_time(bus);
        // A write can change the next deadline or freeze timer 2 for
        // this instruction. Account for it individually.
        self.deadline = 0;
        // The enables and flags may change.
        self.pending |= CHECK_IRQ;
        match self.map[usize::from(address)] {
            Reg::External => bus.write(address, value),
            Reg::Ddr1 => self.set_ddr(bus, 0, value),
            Reg::Ddr1Bit => self.set_ddr(bus, 0, if value & 1 != 0 { 0xff } else { 0 }),
            Reg::Ddr2 => self.set_ddr2(bus, value),
            Reg::Ddr2TwoBits => {
                let ddr = (if value & 2 != 0 { 0xfe } else { 0 }) | (value & 1);
                self.set_ddr2(bus, ddr);
            }
            Reg::Ddr3 => self.set_ddr(bus, 2, value),
            Reg::Ddr3Bit => self.set_ddr(bus, 2, if value & 1 != 0 { 0xff } else { 0 }),
            Reg::Ddr4 => self.set_ddr(bus, 3, value),
            Reg::Ddr5 => self.set_ddr(bus, 4, value),
            Reg::Ddr6 => self.set_ddr(bus, 5, value),
            Reg::Port1 => self.port_out(bus, 0, value),
            Reg::Port2 => {
                self.latch[1] = value;
                self.port2_written = true;
                self.write_port2(bus);
            }
            Reg::Port3 => {
                if self.family == Family::V && self.pending_isf_clear {
                    self.p3csr &= !IS3_FLAG;
                    self.pending_isf_clear = false;
                }
                self.port_out(bus, 2, value);
            }
            Reg::Port4 => self.port_out(bus, 3, value),
            Reg::Port5 => {
                if self.family == Family::Y {
                    self.port_out(bus, 4, value);
                }
            }
            Reg::Port6 => {
                if self.family == Family::Y {
                    self.clear_pending_isf();
                }
                self.port_out(bus, 5, value);
            }
            Reg::Port7 => {
                self.latch[6] = value & 0x1f;
                bus.port_write(7, value & 0x1f);
            }
            Reg::Tcsr => {
                self.tcsr = (value & 0x1f) | (self.tcsr & 0xe0);
                self.pending_tcsr &= self.tcsr;
            }
            Reg::CounterHigh => {
                self.counter_latch = value;
                self.set_counter(0xfff8);
            }
            Reg::CounterLow => {
                self.set_counter(u16::from_be_bytes([self.counter_latch, value]));
            }
            Reg::Ocr1High | Reg::Ocr1Low => {
                if self.pending_tcsr & OCF == 0 {
                    self.tcsr &= !OCF;
                }
                self.set_ocr(0, address == 0x0b, value);
            }
            Reg::Ocr2High | Reg::Ocr2Low => {
                if self.pending_tcsr2 & OCF2 == 0 {
                    self.tcsr2 &= !OCF2;
                }
                self.set_ocr(1, address == 0x19, value);
            }
            Reg::P3csr => self.p3csr = (self.p3csr & IS3_FLAG) | (value & !IS3_FLAG),
            Reg::Rmcr => {
                if value != self.rmcr {
                    self.rmcr = value;
                    self.set_sci_clock();
                }
            }
            Reg::Trcsr => {
                if self.sci.pins {
                    if value & TE != 0 && self.trcsr & TE == 0 {
                        self.sci.tx_ready = false;
                        self.sci.tx_bits = 0;
                        self.sci.tx = true;
                    }
                    if value & RE != 0 && self.trcsr & RE == 0 {
                        self.sci.rx_bits = 0;
                    }
                }
                self.trcsr = (self.trcsr & 0xe0) | (value & 0x1f);
                // A byte written while the transmitter was off is sent once it is on (at once,
                // unless the bits go through the pins: then the transmitter takes it).
                if self.trcsr & TE != 0 && !self.sci.pins {
                    self.trcsr |= TDRE;
                }
            }
            Reg::Tdr => {
                if self.tdre_read {
                    self.tdre_read = false;
                    self.trcsr &= !TDRE;
                }
                self.tdr = value;
                // Sent at once, unless the bits go through the pins.
                if self.trcsr & TE != 0 && !self.sci.pins {
                    self.trcsr |= TDRE;
                }
            }
            Reg::Rcr => {
                self.ram_ctrl = value;
                if self.family == Family::Y && value & 0x20 == 0 {
                    // Software standby.
                    self.pending |= STANDBY;
                }
            }
            Reg::Tcsr2 => {
                self.tcsr2 = (value & (OE1 | OE2 | OLVL2 | EOCI2)) | (self.tcsr2 & OCF2);
                self.pending_tcsr2 &= self.tcsr2;
            }
            Reg::Tcsr3 => self.write_tcsr3(bus, value),
            Reg::Tconr => self.tconr = value,
            Reg::T2cnt => {
                self.t2cnt = value;
                self.t2cnt_written = true;
            }
            Reg::P6csr => self.p6csr = (self.p6csr & 0x80) | (value & 0x7f),
            Reg::IcrHigh | Reg::IcrLow | Reg::Rdr => {}
        }
    }

    fn set_ocr(&mut self, which: usize, high: bool, value: u8) {
        let [h, l] = self.ocr[which].to_be_bytes();
        let ocr = if high {
            u16::from_be_bytes([value, l])
        } else {
            u16::from_be_bytes([h, value])
        };
        if ocr != self.ocr[which] {
            self.ocr[which] = ocr;
            self.compares_changed();
        }
    }

    fn write_tcsr3<B: Bus>(&mut self, bus: &mut B, value: u8) {
        let was_enabled = self.tcsr3 & 0x0c != 0;
        // Bit 5 does not exist, bit 7 can only be cleared.
        self.tcsr3 = value & (0x5f | (self.tcsr3 & CMF));
        if self.tout3 && value & T2E == 0 {
            self.tout3 = false;
            self.write_port2(bus);
        } else if was_enabled != (value & 0x0c != 0) {
            self.port2_written = true;
            self.write_port2(bus);
        }
    }

    // ---- Serial, through the pins ----

    /// Whether RMCR selects an internal clock (E or timer 2) rather than an external one.
    fn sci_internal(&self) -> bool {
        match self.family {
            Family::V => matches!((self.rmcr >> 2) & 3, 1 | 2),
            Family::X | Family::Y => matches!((self.rmcr >> 2) & 7, 1 | 2 | 4 | 5 | 6),
        }
    }

    /// Whether the SCI's bit times come from timer 2's matches (X and Y parts).
    #[inline]
    fn sci_on_timer2(&self) -> bool {
        self.sci.pins && self.family != Family::V && self.rmcr & 0x20 != 0 && self.sci_internal()
    }

    /// After RMCR changed: the internal clock's bit times, one period from now.
    fn set_sci_clock(&mut self) {
        const SPEEDS: [u64; 4] = [16, 128, 1024, 4096];
        let on_e = self.sci.pins
            && self.sci_internal()
            && (self.family == Family::V || self.rmcr & 0x20 == 0);
        if on_e {
            self.sci.period = SPEEDS[usize::from(self.rmcr & 3)];
            self.sci.at = self.counter + self.sci.period;
        } else {
            self.sci.period = 0;
            self.sci.at = u64::MAX;
        }
        self.set_next_event();
    }

    /// A bit time: the transmitter's next bit, the receiver's sample (MAME's `serial_transmit`
    /// and `serial_receive`).
    fn sci_bit_time<B: Bus>(&mut self, bus: &mut B) {
        if self.trcsr & TE != 0 {
            let sci = &mut self.sci;
            let mut send = true;
            if sci.tx_ready {
                match sci.tx_bits {
                    0 if self.trcsr & TDRE != 0 => send = false,
                    0 => {
                        sci.shift = self.tdr;
                        self.trcsr |= TDRE;
                        self.pending |= CHECK_IRQ;
                        sci.tx = false;
                        sci.tx_bits = 1;
                    }
                    9 => {
                        sci.tx = true;
                        sci.tx_bits = 0;
                    }
                    _ => {
                        sci.tx = sci.shift & 1 != 0;
                        sci.shift >>= 1;
                        sci.tx_bits += 1;
                    }
                }
            } else {
                // Ten idle bits after TE is set.
                sci.tx = true;
                sci.tx_bits += 1;
                if sci.tx_bits == 10 {
                    sci.tx_ready = true;
                    sci.tx_bits = 0;
                }
            }
            if send {
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.trcsr & RE == 0 {
            return;
        }
        let rx = bus.port_read(2) & 0x08 != 0;
        let sci = &mut self.sci;
        if self.trcsr & WU != 0 {
            // Asleep until ten bits of 1.
            sci.rx_bits = if rx { sci.rx_bits + 1 } else { 0 };
            if sci.rx_bits == 10 {
                self.trcsr &= !WU;
                sci.rx_bits = 0;
            }
            return;
        }
        match sci.rx_bits {
            0 => {
                if !rx {
                    sci.rx_bits = 1;
                }
            }
            9 => {
                if rx {
                    if self.trcsr & RDRF != 0 {
                        self.trcsr |= ORFE;
                    } else if self.trcsr & ORFE == 0 {
                        self.rdr = sci.rx_shift;
                        self.trcsr |= RDRF;
                    }
                } else {
                    // A framing error.
                    if self.trcsr & ORFE == 0 {
                        self.rdr = sci.rx_shift;
                    }
                    self.trcsr = (self.trcsr | ORFE) & !RDRF;
                }
                sci.rx_bits = 0;
                self.pending |= CHECK_IRQ;
            }
            _ => {
                sci.rx_shift = (sci.rx_shift >> 1) | (u8::from(rx) << 7);
                sci.rx_bits += 1;
            }
        }
    }

    // ---- Ports ----

    /// What reading port `i` (0 for port 1) gives: input pins from the bus, outputs latched.
    fn port_in<B: Bus>(&mut self, bus: &mut B, i: usize) -> u8 {
        let ddr = self.ddr[i] & !self.input_override[i];
        if ddr == 0xff {
            self.latch[i]
        } else {
            (bus.port_read(i as u8 + 1) & !ddr) | (self.latch[i] & ddr)
        }
    }

    fn port_out<B: Bus>(&mut self, bus: &mut B, i: usize, value: u8) {
        self.latch[i] = value;
        bus.port_write(i as u8 + 1, (value & self.ddr[i]) | !self.ddr[i]);
    }

    fn set_ddr<B: Bus>(&mut self, bus: &mut B, i: usize, ddr: u8) {
        if self.ddr[i] != ddr {
            self.ddr[i] = ddr;
            bus.port_write(i as u8 + 1, (self.latch[i] & ddr) | !ddr);
        }
    }

    fn set_ddr2<B: Bus>(&mut self, bus: &mut B, ddr: u8) {
        if self.ddr[1] != ddr {
            self.ddr[1] = ddr;
            self.write_port2(bus);
        }
    }

    /// Port 2's pins, once it has been written: the timer outputs and the serial output may
    /// take some.
    fn write_port2<B: Bus>(&mut self, bus: &mut B) {
        if !self.port2_written {
            return;
        }
        let data = match self.family {
            Family::V => {
                let ddr = self.ddr[1] & 0x1f;
                let mut data = self.latch[1];
                if ddr != 0x1f && ddr != 0 {
                    data = (data & ddr) | !ddr;
                }
                if self.trcsr & TE != 0 {
                    // The serial output: idle high, or the bit being sent.
                    data = (data & !0x10) | (u8::from(self.sci.tx) << 4);
                }
                data & 0x1f
            }
            Family::X | Family::Y => {
                let mut ddr = self.ddr[1];
                if self.tcsr2 & OE1 != 0 {
                    ddr |= 0x02;
                }
                if self.tcsr2 & OE2 != 0 {
                    ddr |= 0x20;
                }
                let mut data = (self.latch[1] & ddr) | !ddr;
                if self.trcsr & TE != 0 {
                    data = (data & !0x10) | (u8::from(self.sci.tx) << 4);
                }
                if self.tcsr3 & 0x0c != 0 {
                    data = (data & !0x40) | (u8::from(self.tout3) << 6);
                }
                data
            }
        };
        bus.port_write(2, data);
    }

    fn port3_read<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if self.family != Family::V {
            return self.port_in(bus, 2);
        }
        if self.pending_isf_clear {
            self.p3csr &= !IS3_FLAG;
            self.pending_isf_clear = false;
        }
        let ddr = self.ddr[2] & !self.input_override[2];
        let data = if self.p3csr & P3_LATCH != 0 || ddr == 0xff {
            self.latch[2]
        } else {
            (bus.port_read(3) & !ddr) | (self.latch[2] & ddr)
        };
        self.port3_latched = false;
        data
    }

    /// Port 5: the X parts' inputs, IRQ1 and IRQ2 reading low on P50 and P51 while active; the
    /// Y parts' port, with its direction.
    fn port5_read<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let ddr = self.ddr[4] & !self.input_override[4];
        if self.family == Family::Y && ddr == 0xff {
            return self.latch[4];
        }
        let mut data = bus.port_read(5);
        if self.irq1 {
            data &= !0x01;
        }
        if self.irq2 {
            data &= !0x02;
        }
        if self.family != Family::Y {
            return data;
        }
        if self.is3 {
            data |= 0x10;
        }
        (data & !ddr) | (self.latch[4] & ddr)
    }

    /// The Y parts' IS flag clears on reading or writing port 6 after reading its control
    /// register.
    fn clear_pending_isf(&mut self) {
        if self.pending_isf_clear {
            self.p6csr &= 0x7f;
            self.pending_isf_clear = false;
        }
    }

    // ---- Instructions ----

    #[inline(always)]
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = self.read(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    #[inline(always)]
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let high = self.fetch(bus);
        let low = self.fetch(bus);
        u16::from_be_bytes([high, low])
    }

    /// The effective address of a direct, indexed or extended operand.
    #[inline(always)]
    fn ea<const M: u8>(&mut self, bus: &mut impl Bus) -> u16 {
        match M {
            DIR => u16::from(self.fetch(bus)),
            IDX => {
                let offset = self.fetch(bus);
                self.x.wrapping_add(u16::from(offset))
            }
            _ => self.fetch16(bus),
        }
    }

    /// Gives an 8-bit operand to `f`.
    #[inline(always)]
    fn op8<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u8)) {
        let m = if M == IMM {
            self.fetch(bus)
        } else {
            let ea = self.ea::<M>(bus);
            self.read_operand::<M, _>(bus, ea)
        };
        f(self, m);
    }

    /// Gives a 16-bit operand to `f`.
    #[inline(always)]
    fn op16<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u16)) {
        let m = if M == IMM {
            self.fetch16(bus)
        } else {
            let ea = self.ea::<M>(bus);
            self.read16_operand::<M, _>(bus, ea)
        };
        f(self, m);
    }

    /// Stores an 8-bit register: N, Z, V cleared.
    #[inline(always)]
    fn store8<const M: u8>(&mut self, bus: &mut impl Bus, value: u8) {
        self.cc = (self.cc & !(N | Z | V)) | nz8(value);
        let ea = self.ea::<M>(bus);
        self.write_operand::<M, _>(bus, ea, value);
    }

    /// Stores a 16-bit register: N, Z, V cleared.
    #[inline(always)]
    fn store16<const M: u8>(&mut self, bus: &mut impl Bus, value: u16) {
        self.cc = (self.cc & !(N | Z | V)) | nz16(value);
        let ea = self.ea::<M>(bus);
        self.write16_operand::<M, _>(bus, ea, value);
    }

    /// Reads, changes and writes back a memory operand.
    #[inline(always)]
    fn modify<const M: u8>(&mut self, bus: &mut impl Bus, f: impl FnOnce(&mut Self, u8) -> u8) {
        let ea = self.ea::<M>(bus);
        let m = self.read_operand::<M, _>(bus, ea);
        let r = f(self, m);
        self.write_operand::<M, _>(bus, ea, r);
    }

    /// AIM, OIM, EIM (and TIM, which does not write): an immediate mask and a memory operand.
    #[inline(always)]
    fn immediate_modify<const M: u8>(
        &mut self,
        bus: &mut impl Bus,
        f: impl FnOnce(u8, u8) -> u8,
        write: bool,
    ) {
        let mask = self.fetch(bus);
        let ea = self.ea::<M>(bus);
        let r = f(self.read_operand::<M, _>(bus, ea), mask);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r);
        if write {
            self.write_operand::<M, _>(bus, ea, r);
        }
    }

    #[inline(always)]
    fn clear<const M: u8>(&mut self, bus: &mut impl Bus) {
        let ea = self.ea::<M>(bus);
        self.read_operand::<M, _>(bus, ea);
        self.write_operand::<M, _>(bus, ea, 0);
        self.cc = (self.cc & !NZVC) | Z;
    }

    #[inline(always)]
    fn jsr<const M: u8>(&mut self, bus: &mut impl Bus) {
        let ea = self.ea::<M>(bus);
        self.push16(bus, self.pc);
        self.pc = ea;
    }

    fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        self.write_ram(bus, self.sp, value);
        self.sp = self.sp.wrapping_sub(1);
    }

    fn push16<B: Bus>(&mut self, bus: &mut B, value: u16) {
        self.push(bus, value as u8);
        self.push(bus, (value >> 8) as u8);
    }

    fn pull<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.sp = self.sp.wrapping_add(1);
        self.read_ram(bus, self.sp)
    }

    fn pull16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let high = self.pull(bus);
        let low = self.pull(bus);
        u16::from_be_bytes([high, low])
    }

    fn d(&self) -> u16 {
        u16::from_be_bytes([self.a, self.b])
    }

    fn set_d(&mut self, d: u16) {
        [self.a, self.b] = d.to_be_bytes();
    }

    fn add8(&mut self, a: u8, b: u8, carry: u8) -> u8 {
        let r = u16::from(a) + u16::from(b) + u16::from(carry);
        let x = u16::from(a) ^ u16::from(b) ^ r;
        self.cc = (self.cc & !(H | NZVC))
            | (((x & 0x10) << 1) as u8)
            | nz8(r as u8)
            | ((((x ^ (r >> 1)) & 0x80) >> 6) as u8)
            | (((r >> 8) as u8) & C);
        r as u8
    }

    fn sub8(&mut self, a: u8, b: u8, borrow: u8) -> u8 {
        let r = u16::from(a)
            .wrapping_sub(u16::from(b))
            .wrapping_sub(u16::from(borrow));
        let x = u16::from(a) ^ u16::from(b) ^ r;
        self.cc = (self.cc & !NZVC)
            | nz8(r as u8)
            | ((((x ^ (r >> 1)) & 0x80) >> 6) as u8)
            | (((r >> 8) as u8) & C);
        r as u8
    }

    fn add16(&mut self, a: u16, b: u16) -> u16 {
        let r = u32::from(a) + u32::from(b);
        self.cc = (self.cc & !NZVC) | flags16(a, b, r);
        r as u16
    }

    fn sub16(&mut self, a: u16, b: u16) -> u16 {
        let r = u32::from(a).wrapping_sub(u32::from(b));
        self.cc = (self.cc & !NZVC) | flags16(a, b, r);
        r as u16
    }

    fn addd(&mut self, m: u16) {
        let r = self.add16(self.d(), m);
        self.set_d(r);
    }

    fn subd(&mut self, m: u16) {
        let r = self.sub16(self.d(), m);
        self.set_d(r);
    }

    fn ldd(&mut self, m: u16) {
        let r = self.load16(m);
        self.set_d(r);
    }

    /// Sets N and Z, clears V: loads and logical operations.
    fn logic(&mut self, r: u8) -> u8 {
        self.cc = (self.cc & !(N | Z | V)) | nz8(r);
        r
    }

    fn load16(&mut self, r: u16) -> u16 {
        self.cc = (self.cc & !(N | Z | V)) | nz16(r);
        r
    }

    /// N, Z, C from a shift's result and carry; V = N xor C.
    fn shifted(&mut self, r: u8, carry: u8) -> u8 {
        let n = r >> 7;
        self.cc = (self.cc & !NZVC) | nz8(r) | carry | if n == carry { 0 } else { V };
        r
    }

    fn neg(&mut self, m: u8) -> u8 {
        self.sub8(0, m, 0)
    }

    fn com(&mut self, m: u8) -> u8 {
        let r = !m;
        self.cc = (self.cc & !NZVC) | nz8(r) | C;
        r
    }

    fn lsr(&mut self, m: u8) -> u8 {
        self.shifted(m >> 1, m & 1)
    }

    fn ror(&mut self, m: u8) -> u8 {
        self.shifted((m >> 1) | ((self.cc & C) << 7), m & 1)
    }

    fn asr(&mut self, m: u8) -> u8 {
        self.shifted((m >> 1) | (m & 0x80), m & 1)
    }

    fn asl(&mut self, m: u8) -> u8 {
        self.shifted(m << 1, m >> 7)
    }

    fn rol(&mut self, m: u8) -> u8 {
        self.shifted((m << 1) | (self.cc & C), m >> 7)
    }

    fn dec(&mut self, m: u8) -> u8 {
        let r = m.wrapping_sub(1);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r) | if r == 0x7f { V } else { 0 };
        r
    }

    fn inc(&mut self, m: u8) -> u8 {
        let r = m.wrapping_add(1);
        self.cc = (self.cc & !(N | Z | V)) | nz8(r) | if r == 0x80 { V } else { 0 };
        r
    }

    fn tst(&mut self, m: u8) {
        self.cc = (self.cc & !NZVC) | nz8(m);
    }

    fn daa(&mut self) {
        let (msn, lsn) = (self.a & 0xf0, self.a & 0x0f);
        let mut correction = 0u16;
        if lsn > 0x09 || self.cc & H != 0 {
            correction |= 0x06;
        }
        if (msn > 0x80 && lsn > 0x09) || msn > 0x90 || self.cc & C != 0 {
            correction |= 0x60;
        }
        let r = correction + u16::from(self.a);
        // The carry stays set if it was.
        self.cc = (self.cc & !(N | Z | V)) | nz8(r as u8) | (((r >> 8) as u8) & C);
        self.a = r as u8;
    }

    #[inline(always)]
    fn branch_taken(&self, op: u8) -> bool {
        BRANCHES[usize::from(self.cc & NZVC)] >> (op & 0xf) & 1 != 0
    }

    /// The TRAP of an undefined opcode: the stacked address is the opcode's.
    fn trap<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.pc = self.pc.wrapping_sub(1);
        self.push_all(bus);
        self.cc |= I;
        self.pc = self.read16(bus, VECTOR_TRAP);
        ENTRY
    }

    /// Runs the instruction at PC; returns its cycles. The opcodes are matched by exact values,
    /// not ranges: values compile to one jump table, ranges to chains of comparisons.
    #[inline(always)]
    #[expect(clippy::manual_range_patterns, reason = "each opcode by its name")]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.fetch(bus);
        let mut cycles = u32::from(CYCLES[usize::from(op)]);
        match op {
            0x01 => {}
            0x04 => {
                let d = self.d();
                let r = d >> 1;
                self.set_d(r);
                let c = (d & 1) as u8;
                self.cc = (self.cc & !NZVC) | nz16(r) | if c != 0 { V | C } else { 0 };
            }
            0x05 => {
                let d = self.d();
                let r = u32::from(d) << 1;
                self.set_d(r as u16);
                self.cc = (self.cc & !NZVC) | flags16(d, d, r);
            }
            0x06 => {
                self.cc = self.a | 0xc0;
                self.pending |= INHIBIT;
            }
            0x07 => self.a = self.cc,
            0x08 => {
                self.x = self.x.wrapping_add(1);
                self.cc = (self.cc & !Z) | if self.x == 0 { Z } else { 0 };
            }
            0x09 => {
                self.x = self.x.wrapping_sub(1);
                self.cc = (self.cc & !Z) | if self.x == 0 { Z } else { 0 };
            }
            0x0a => self.cc &= !V,
            0x0b => self.cc |= V,
            0x0c => self.cc &= !C,
            0x0d => self.cc |= C,
            0x0e => {
                // An interrupt waits for the next instruction.
                if self.cc & I != 0 {
                    self.pending |= INHIBIT;
                }
                self.cc &= !I;
            }
            0x0f => self.cc |= I,
            0x10 => self.a = self.sub8(self.a, self.b, 0),
            0x11 => {
                self.sub8(self.a, self.b, 0);
            }
            0x12 | 0x13 => {
                // Undocumented: X += the byte above the stack.
                let m = self.read(bus, self.sp.wrapping_add(1));
                self.x = self.x.wrapping_add(u16::from(m));
            }
            0x16 => self.b = self.logic(self.a),
            0x17 => self.a = self.logic(self.b),
            0x18 => {
                let d = self.d();
                self.set_d(self.x);
                self.x = d;
            }
            0x19 => self.daa(),
            0x1a => self.run = Run::Sleeping,
            0x1b => self.a = self.add8(self.a, self.b, 0),
            0x20 | 0x21 | 0x22 | 0x23 | 0x24 | 0x25 | 0x26 | 0x27 | 0x28 | 0x29 | 0x2a | 0x2b
            | 0x2c | 0x2d | 0x2e | 0x2f => {
                let offset = self.fetch(bus) as i8;
                if self.branch_taken(op) {
                    self.pc = self.pc.wrapping_add(offset as u16);
                }
            }
            0x30 => self.x = self.sp.wrapping_add(1),
            0x31 => self.sp = self.sp.wrapping_add(1),
            0x32 => self.a = self.pull(bus),
            0x33 => self.b = self.pull(bus),
            0x34 => self.sp = self.sp.wrapping_sub(1),
            0x35 => self.sp = self.x.wrapping_sub(1),
            0x36 => self.push(bus, self.a),
            0x37 => self.push(bus, self.b),
            0x38 => self.x = self.pull16(bus),
            0x39 => self.pc = self.pull16(bus),
            0x3a => self.x = self.x.wrapping_add(u16::from(self.b)),
            0x3b => {
                self.cc = self.pull(bus) | 0xc0;
                self.b = self.pull(bus);
                self.a = self.pull(bus);
                self.x = self.pull16(bus);
                self.pc = self.pull16(bus);
            }
            0x3c => self.push16(bus, self.x),
            0x3d => {
                let r = u16::from(self.a) * u16::from(self.b);
                self.set_d(r);
                self.cc = (self.cc & !C) | if r & 0x80 != 0 { C } else { 0 };
            }
            0x3e => {
                self.push_all(bus);
                self.run = Run::Waiting;
            }
            0x3f => {
                self.push_all(bus);
                self.cc |= I;
                self.pc = self.read16(bus, VECTOR_SWI);
            }
            0x40 => self.a = self.neg(self.a),
            0x43 => self.a = self.com(self.a),
            0x44 => self.a = self.lsr(self.a),
            0x46 => self.a = self.ror(self.a),
            0x47 => self.a = self.asr(self.a),
            0x48 => self.a = self.asl(self.a),
            0x49 => self.a = self.rol(self.a),
            0x4a => self.a = self.dec(self.a),
            0x4c => self.a = self.inc(self.a),
            0x4d => self.tst(self.a),
            0x4f => {
                self.a = 0;
                self.cc = (self.cc & !NZVC) | Z;
            }
            0x50 => self.b = self.neg(self.b),
            0x53 => self.b = self.com(self.b),
            0x54 => self.b = self.lsr(self.b),
            0x56 => self.b = self.ror(self.b),
            0x57 => self.b = self.asr(self.b),
            0x58 => self.b = self.asl(self.b),
            0x59 => self.b = self.rol(self.b),
            0x5a => self.b = self.dec(self.b),
            0x5c => self.b = self.inc(self.b),
            0x5d => self.tst(self.b),
            0x5f => {
                self.b = 0;
                self.cc = (self.cc & !NZVC) | Z;
            }
            0x60 => self.modify::<IDX>(bus, Self::neg),
            0x61 => self.immediate_modify::<IDX>(bus, |m, i| m & i, true),
            0x62 => self.immediate_modify::<IDX>(bus, |m, i| m | i, true),
            0x63 => self.modify::<IDX>(bus, Self::com),
            0x64 => self.modify::<IDX>(bus, Self::lsr),
            0x65 => self.immediate_modify::<IDX>(bus, |m, i| m ^ i, true),
            0x66 => self.modify::<IDX>(bus, Self::ror),
            0x67 => self.modify::<IDX>(bus, Self::asr),
            0x68 => self.modify::<IDX>(bus, Self::asl),
            0x69 => self.modify::<IDX>(bus, Self::rol),
            0x6a => self.modify::<IDX>(bus, Self::dec),
            0x6b => self.immediate_modify::<IDX>(bus, |m, i| m & i, false),
            0x6c => self.modify::<IDX>(bus, Self::inc),
            0x6d => self.op8::<IDX>(bus, Self::tst),
            0x6e => self.pc = self.ea::<IDX>(bus),
            0x6f => self.clear::<IDX>(bus),
            0x70 => self.modify::<EXT>(bus, Self::neg),
            0x71 => self.immediate_modify::<DIR>(bus, |m, i| m & i, true),
            0x72 => self.immediate_modify::<DIR>(bus, |m, i| m | i, true),
            0x73 => self.modify::<EXT>(bus, Self::com),
            0x74 => self.modify::<EXT>(bus, Self::lsr),
            0x75 => self.immediate_modify::<DIR>(bus, |m, i| m ^ i, true),
            0x76 => self.modify::<EXT>(bus, Self::ror),
            0x77 => self.modify::<EXT>(bus, Self::asr),
            0x78 => self.modify::<EXT>(bus, Self::asl),
            0x79 => self.modify::<EXT>(bus, Self::rol),
            0x7a => self.modify::<EXT>(bus, Self::dec),
            0x7b => self.immediate_modify::<DIR>(bus, |m, i| m & i, false),
            0x7c => self.modify::<EXT>(bus, Self::inc),
            0x7d => self.op8::<EXT>(bus, Self::tst),
            0x7e => self.pc = self.ea::<EXT>(bus),
            0x7f => self.clear::<EXT>(bus),

            // SUBA, CMPA, SBCA, SUBD, ANDA, BITA, LDAA, STAA, EORA, ADCA, ORAA, ADDA, CPX,
            // BSR/JSR, LDS, STS.
            0x80 => self.op8::<IMM>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0x90 => self.op8::<DIR>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0xa0 => self.op8::<IDX>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0xb0 => self.op8::<EXT>(bus, |s, m| s.a = s.sub8(s.a, m, 0)),
            0x81 => self.op8::<IMM>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0x91 => self.op8::<DIR>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0xa1 => self.op8::<IDX>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0xb1 => self.op8::<EXT>(bus, |s, m| _ = s.sub8(s.a, m, 0)),
            0x82 => self.op8::<IMM>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0x92 => self.op8::<DIR>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0xa2 => self.op8::<IDX>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0xb2 => self.op8::<EXT>(bus, |s, m| s.a = s.sub8(s.a, m, s.cc & C)),
            0x83 => self.op16::<IMM>(bus, Self::subd),
            0x93 => self.op16::<DIR>(bus, Self::subd),
            0xa3 => self.op16::<IDX>(bus, Self::subd),
            0xb3 => self.op16::<EXT>(bus, Self::subd),
            0x84 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a & m)),
            0x94 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a & m)),
            0xa4 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a & m)),
            0xb4 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a & m)),
            0x85 => self.op8::<IMM>(bus, |s, m| _ = s.logic(s.a & m)),
            0x95 => self.op8::<DIR>(bus, |s, m| _ = s.logic(s.a & m)),
            0xa5 => self.op8::<IDX>(bus, |s, m| _ = s.logic(s.a & m)),
            0xb5 => self.op8::<EXT>(bus, |s, m| _ = s.logic(s.a & m)),
            0x86 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(m)),
            0x96 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(m)),
            0xa6 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(m)),
            0xb6 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(m)),
            0x97 => self.store8::<DIR>(bus, self.a),
            0xa7 => self.store8::<IDX>(bus, self.a),
            0xb7 => self.store8::<EXT>(bus, self.a),
            0x88 => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0x98 => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0xa8 => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0xb8 => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a ^ m)),
            0x89 => self.op8::<IMM>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0x99 => self.op8::<DIR>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0xa9 => self.op8::<IDX>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0xb9 => self.op8::<EXT>(bus, |s, m| s.a = s.add8(s.a, m, s.cc & C)),
            0x8a => self.op8::<IMM>(bus, |s, m| s.a = s.logic(s.a | m)),
            0x9a => self.op8::<DIR>(bus, |s, m| s.a = s.logic(s.a | m)),
            0xaa => self.op8::<IDX>(bus, |s, m| s.a = s.logic(s.a | m)),
            0xba => self.op8::<EXT>(bus, |s, m| s.a = s.logic(s.a | m)),
            0x8b => self.op8::<IMM>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0x9b => self.op8::<DIR>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0xab => self.op8::<IDX>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0xbb => self.op8::<EXT>(bus, |s, m| s.a = s.add8(s.a, m, 0)),
            0x8c => self.op16::<IMM>(bus, |s, m| _ = s.sub16(s.x, m)),
            0x9c => self.op16::<DIR>(bus, |s, m| _ = s.sub16(s.x, m)),
            0xac => self.op16::<IDX>(bus, |s, m| _ = s.sub16(s.x, m)),
            0xbc => self.op16::<EXT>(bus, |s, m| _ = s.sub16(s.x, m)),
            0x8d => {
                let offset = self.fetch(bus) as i8;
                self.push16(bus, self.pc);
                self.pc = self.pc.wrapping_add(offset as u16);
            }
            0x9d => self.jsr::<DIR>(bus),
            0xad => self.jsr::<IDX>(bus),
            0xbd => self.jsr::<EXT>(bus),
            0x8e => self.op16::<IMM>(bus, |s, m| s.sp = s.load16(m)),
            0x9e => self.op16::<DIR>(bus, |s, m| s.sp = s.load16(m)),
            0xae => self.op16::<IDX>(bus, |s, m| s.sp = s.load16(m)),
            0xbe => self.op16::<EXT>(bus, |s, m| s.sp = s.load16(m)),
            0x9f => self.store16::<DIR>(bus, self.sp),
            0xaf => self.store16::<IDX>(bus, self.sp),
            0xbf => self.store16::<EXT>(bus, self.sp),

            // SUBB, CMPB, SBCB, ADDD, ANDB, BITB, LDAB, STAB, EORB, ADCB, ORAB, ADDB, LDD, STD,
            // LDX, STX.
            0xc0 => self.op8::<IMM>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xd0 => self.op8::<DIR>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xe0 => self.op8::<IDX>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xf0 => self.op8::<EXT>(bus, |s, m| s.b = s.sub8(s.b, m, 0)),
            0xc1 => self.op8::<IMM>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xd1 => self.op8::<DIR>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xe1 => self.op8::<IDX>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xf1 => self.op8::<EXT>(bus, |s, m| _ = s.sub8(s.b, m, 0)),
            0xc2 => self.op8::<IMM>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xd2 => self.op8::<DIR>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xe2 => self.op8::<IDX>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xf2 => self.op8::<EXT>(bus, |s, m| s.b = s.sub8(s.b, m, s.cc & C)),
            0xc3 => self.op16::<IMM>(bus, Self::addd),
            0xd3 => self.op16::<DIR>(bus, Self::addd),
            0xe3 => self.op16::<IDX>(bus, Self::addd),
            0xf3 => self.op16::<EXT>(bus, Self::addd),
            0xc4 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xd4 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xe4 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xf4 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b & m)),
            0xc5 => self.op8::<IMM>(bus, |s, m| _ = s.logic(s.b & m)),
            0xd5 => self.op8::<DIR>(bus, |s, m| _ = s.logic(s.b & m)),
            0xe5 => self.op8::<IDX>(bus, |s, m| _ = s.logic(s.b & m)),
            0xf5 => self.op8::<EXT>(bus, |s, m| _ = s.logic(s.b & m)),
            0xc6 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(m)),
            0xd6 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(m)),
            0xe6 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(m)),
            0xf6 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(m)),
            0xd7 => self.store8::<DIR>(bus, self.b),
            0xe7 => self.store8::<IDX>(bus, self.b),
            0xf7 => self.store8::<EXT>(bus, self.b),
            0xc8 => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xd8 => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xe8 => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xf8 => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b ^ m)),
            0xc9 => self.op8::<IMM>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xd9 => self.op8::<DIR>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xe9 => self.op8::<IDX>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xf9 => self.op8::<EXT>(bus, |s, m| s.b = s.add8(s.b, m, s.cc & C)),
            0xca => self.op8::<IMM>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xda => self.op8::<DIR>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xea => self.op8::<IDX>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xfa => self.op8::<EXT>(bus, |s, m| s.b = s.logic(s.b | m)),
            0xcb => self.op8::<IMM>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xdb => self.op8::<DIR>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xeb => self.op8::<IDX>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xfb => self.op8::<EXT>(bus, |s, m| s.b = s.add8(s.b, m, 0)),
            0xcc => self.op16::<IMM>(bus, Self::ldd),
            0xdc => self.op16::<DIR>(bus, Self::ldd),
            0xec => self.op16::<IDX>(bus, Self::ldd),
            0xfc => self.op16::<EXT>(bus, Self::ldd),
            0xdd => self.store16::<DIR>(bus, self.d()),
            0xed => self.store16::<IDX>(bus, self.d()),
            0xfd => self.store16::<EXT>(bus, self.d()),
            0xce => self.op16::<IMM>(bus, |s, m| s.x = s.load16(m)),
            0xde => self.op16::<DIR>(bus, |s, m| s.x = s.load16(m)),
            0xee => self.op16::<IDX>(bus, |s, m| s.x = s.load16(m)),
            0xfe => self.op16::<EXT>(bus, |s, m| s.x = s.load16(m)),
            0xdf => self.store16::<DIR>(bus, self.x),
            0xef => self.store16::<IDX>(bus, self.x),
            0xff => self.store16::<EXT>(bus, self.x),

            // Undefined: 0x00, 0x02, 0x03, 0x14, 0x15, 0x1c–0x1f, 0x41, 0x42, 0x45, 0x4b, 0x4e,
            // 0x51, 0x52, 0x55, 0x5b, 0x5e, and the immediate stores 0x87, 0x8f, 0xc7, 0xcd,
            // 0xcf.
            _ => cycles += self.trap(bus),
        }
        cycles
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    const START: u16 = 0x1000;
    /// The stack, in external memory.
    const STACK: u16 = 0x0fff;
    /// Where the interrupt handlers go.
    const HANDLER: u16 = 0x1800;

    const ALL: [Variant; 6] = [
        Variant::Hd6301V1,
        Variant::Hd6303R,
        Variant::Hd6301X0,
        Variant::Hd6303X,
        Variant::Hd6301Y0,
        Variant::Hd6303Y,
    ];

    /// 64 KB of memory and the port pins.
    #[derive(Clone, Debug)]
    struct TestBus {
        mem: Vec<u8>,
        /// What the pins of each port read, by port number.
        pins: [u8; 8],
        outputs: Vec<(u8, u8)>,
        port_reads: Vec<u8>,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                mem: vec![0; 0x1_0000],
                pins: [0xff; 8],
                outputs: Vec::new(),
                port_reads: Vec::new(),
            }
        }

        fn load(&mut self, address: u16, bytes: &[u8]) {
            let at = usize::from(address);
            self.mem[at..at + bytes.len()].copy_from_slice(bytes);
        }

        fn set_vector(&mut self, vector: u16, address: u16) {
            self.load(vector, &address.to_be_bytes());
        }

        fn byte(&self, address: u16) -> u8 {
            self.mem[usize::from(address)]
        }

        fn word(&self, address: u16) -> u16 {
            u16::from_be_bytes([self.byte(address), self.byte(address.wrapping_add(1))])
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.mem[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.mem[usize::from(address)] = value;
        }

        fn port_read(&mut self, port: u8) -> u8 {
            self.port_reads.push(port);
            self.pins[usize::from(port)]
        }

        fn port_write(&mut self, port: u8, value: u8) {
            self.outputs.push((port, value));
        }
    }

    /// A chip reset into `code` at START, its stack in external memory.
    fn machine(variant: Variant, code: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(START, code);
        bus.set_vector(VECTOR_RESET, START);
        let mut cpu = Cpu::new(variant);
        cpu.reset(&mut bus);
        cpu.sp = STACK;
        (cpu, bus)
    }

    /// `code` followed by `BRA *`, and the address of that end.
    fn ended(code: &[u8]) -> (Vec<u8>, u16) {
        let mut program = code.to_vec();
        program.extend([0x20, 0xfe]);
        (program, START + code.len() as u16)
    }

    #[test]
    fn slices_match_steps_across_timer_events_and_register_accesses() {
        for code in [
            &[0x01, 0x20, 0xfd][..], // NOP, BRA
            &[0x01, 0x96, 0x09, 0x96, 0x0a, 0x97, 0x1d, 0x20, 0xf7],
            &[0x01, 0x96, 0x1d, 0x97, 0x0a, 0x20, 0xf9],
            &[0x0e, 0x01, 0x1a, 0x20, 0xfc], // CLI, NOP, SLP, BRA
        ] {
            let (mut original, mut bus) = machine(Variant::Hd6303Y, code);
            bus.set_vector(VECTOR_CMI, HANDLER);
            bus.load(HANDLER, &[0x86, T2E, 0x97, 0x1b, 0x3b]);
            original.tconr = 8;
            original.tcsr3 = T2E | ECMI | 4;
            original.t2cnt = 0xff;
            original.oc_at[0] = 45;
            original.set_next_event();
            original.rmcr = 0x20; // clock the serial pins from timer 2
            original.trcsr |= TE | RE;
            original.set_serial_pins(true);
            original.sci.t2_matches = 29;
            for budget in 1..=256 {
                let mut slow = original.clone();
                let mut fast = original.clone();
                let mut reference = bus.clone();
                let mut actual = bus.clone();
                let mut used = 0;
                let mut steps = Vec::new();
                while used < budget {
                    steps.push(used);
                    used += slow.step(&mut reference);
                }
                let mut marks = Vec::new();
                fast.run_slice(&mut actual, 0, budget, |_, now| marks.push(now));
                assert_eq!(marks, steps);
                assert_eq!(actual.outputs, reference.outputs);
                assert_eq!(actual.port_reads, reference.port_reads);
                assert_eq!(actual.mem, reference.mem);
                assert_eq!(fast.serial_clock(), slow.serial_clock());
                assert_eq!(fast.elapsed, 0);
                assert_eq!(
                    (fast.pc, fast.cc, fast.a, fast.sp),
                    (slow.pc, slow.cc, slow.a, slow.sp)
                );
                assert_eq!(fast.cycles(), slow.cycles());
                assert_eq!(
                    (fast.counter, fast.tcsr, fast.pending),
                    (slow.counter, slow.tcsr, slow.pending)
                );
                assert_eq!(
                    (fast.t2cnt, fast.tcsr3, fast.tout3),
                    (slow.t2cnt, slow.tcsr3, slow.tout3)
                );
            }
        }
    }

    #[test]
    fn rom_polling_matches_single_steps_at_every_deadline() {
        for code in [
            &[0x96, 0x6a, 0x9a, 0x6e, 0x2a, 0xfa, 0][..],
            &[0x7b, 0x04, 0xa1, 0x27, 0xfb, 0],
            &[0x09, 0x26, 0xfd],
            &[0x96, 0x08, 0x27, 0xfc, 0], // peripheral, must fall back
        ] {
            let (mut original, mut bus) = machine(Variant::Hd6303Y, code);
            original.x = 8;
            original.pending &= !CHECK_IRQ;
            original.ram.fill(0);
            let mut covered = 0;
            for deadline in 1..=192 {
                let mut fast = original.clone();
                let mut slow = original.clone();
                let mut elapsed = fast.poll_rom(&mut bus, (u32::from(START), code), deadline);
                covered += elapsed;
                assert!(elapsed <= deadline);
                if code[1] == 8 {
                    assert_eq!(elapsed, 0);
                    continue;
                }
                while elapsed < deadline {
                    elapsed += fast.step(&mut bus);
                }
                let mut wall = 0;
                while wall < deadline {
                    wall += slow.step(&mut bus);
                }
                assert_eq!(
                    (elapsed, fast.pc, fast.a, fast.x, fast.cc, fast.counter),
                    (wall, slow.pc, slow.a, slow.x, slow.cc, slow.counter)
                );
            }
            if code[1] != 8 {
                assert!(covered > 0);
            }
            original.next_event = original.counter + 1;
            assert_eq!(
                original.poll_rom(&mut bus, (u32::from(START), code), 192),
                0
            );
        }
    }

    /// Steps until PC is `address`; returns the cycles it took.
    fn run_to(cpu: &mut Cpu, bus: &mut TestBus, address: u16) -> u64 {
        let start = cpu.cycles();
        for _ in 0..1_000_000 {
            if cpu.pc == address && !cpu.waiting() {
                return cpu.cycles() - start;
            }
            cpu.step(bus);
        }
        panic!("never reached {address:04x}, at {:04x}", cpu.pc);
    }

    /// Runs `code` to its end on a new chip; returns the chip, the bus and the cycles.
    fn run(variant: Variant, code: &[u8]) -> (Cpu, TestBus, u64) {
        let (program, end) = ended(code);
        let (mut cpu, mut bus) = machine(variant, &program);
        let cycles = run_to(&mut cpu, &mut bus, end);
        (cpu, bus, cycles)
    }

    /// Steps until the chip has run `cycles` since it was made.
    fn run_until(cpu: &mut Cpu, bus: &mut TestBus, cycles: u64) {
        while cpu.cycles() < cycles {
            cpu.step(bus);
        }
    }

    /// Runs the single instruction `code` from START; returns its cycles.
    fn one(cpu: &mut Cpu, bus: &mut TestBus, code: &[u8]) -> u32 {
        bus.load(START, code);
        cpu.pc = START;
        cpu.step(bus)
    }

    fn nz(r: u8) -> u8 {
        (if r & 0x80 != 0 { N } else { 0 }) | (if r == 0 { Z } else { 0 })
    }

    fn nz16_reference(r: u16) -> u8 {
        (if r & 0x8000 != 0 { N } else { 0 }) | (if r == 0 { Z } else { 0 })
    }

    /// An 8-bit addition: its result and H, N, Z, V, C.
    fn add_reference(a: u8, m: u8, carry: u8) -> (u8, u8) {
        let sum = u16::from(a) + u16::from(m) + u16::from(carry);
        let signed = i16::from(a as i8) + i16::from(m as i8) + i16::from(carry);
        let r = sum as u8;
        let mut flags = nz(r);
        if (a & 0x0f) + (m & 0x0f) + carry > 0x0f {
            flags |= H;
        }
        if !(-128..=127).contains(&signed) {
            flags |= V;
        }
        if sum > 0xff {
            flags |= C;
        }
        (r, flags)
    }

    /// An 8-bit subtraction: its result and N, Z, V, C.
    fn sub_reference(a: u8, m: u8, borrow: u8) -> (u8, u8) {
        let signed = i16::from(a as i8) - i16::from(m as i8) - i16::from(borrow);
        let r = a.wrapping_sub(m).wrapping_sub(borrow);
        let mut flags = nz(r);
        if !(-128..=127).contains(&signed) {
            flags |= V;
        }
        if u16::from(a) < u16::from(m) + u16::from(borrow) {
            flags |= C;
        }
        (r, flags)
    }

    /// The accumulator and memory operations by their low nibble (NEG, COM, LSR, ROR, ASR, ASL,
    /// ROL, DEC, INC, TST, CLR): the result and the condition codes from `cc`.
    fn unary_reference(low: u8, m: u8, cc: u8) -> (u8, u8) {
        let c = cc & C;
        let kept = cc & (0xc0 | H | I);
        let shifted = |r: u8, carry: u8| {
            let n = r >> 7;
            kept | nz(r) | carry | if n == carry { 0 } else { V }
        };
        match low {
            0x0 => {
                let r = 0u8.wrapping_sub(m);
                let v = if m == 0x80 { V } else { 0 };
                (r, kept | nz(r) | v | if m != 0 { C } else { 0 })
            }
            0x3 => (!m, kept | nz(!m) | C),
            0x4 => (m >> 1, shifted(m >> 1, m & 1)),
            0x6 => {
                let r = (m >> 1) | (c << 7);
                (r, shifted(r, m & 1))
            }
            0x7 => {
                let r = ((m as i8) >> 1) as u8;
                (r, shifted(r, m & 1))
            }
            0x8 => (m << 1, shifted(m << 1, m >> 7)),
            0x9 => {
                let r = (m << 1) | c;
                (r, shifted(r, m >> 7))
            }
            0xa => {
                let r = m.wrapping_sub(1);
                (r, kept | c | nz(r) | if m == 0x80 { V } else { 0 })
            }
            0xc => {
                let r = m.wrapping_add(1);
                (r, kept | c | nz(r) | if m == 0x7f { V } else { 0 })
            }
            0xd => (m, kept | nz(m)),
            _ => (0, kept | Z),
        }
    }

    /// An operation of a register or memory byte with an operand.
    type Combine = fn(u8, u8) -> u8;

    /// A small linear congruential generator for sampled operands.
    struct Lcg(u32);

    impl Lcg {
        fn word(&mut self) -> u16 {
            self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (self.0 >> 16) as u16
        }
    }

    // ---- Reset ----

    #[test]
    fn reset_starts_at_its_vector_with_interrupts_masked() {
        let mut bus = TestBus::new();
        bus.set_vector(VECTOR_RESET, 0x1234);
        for variant in ALL {
            let mut cpu = Cpu::new(variant);
            cpu.reset(&mut bus);
            assert_eq!((cpu.pc, cpu.cc), (0x1234, 0xd0), "{variant:?}");
            assert!(!cpu.waiting() && !cpu.standby());
        }
    }

    #[test]
    fn reset_sets_the_registers_of_each_layout() {
        // LDAA $14 (RAM control), LDAB $11 (serial status).
        let code = [0x96, 0x14, 0xd6, 0x11];
        for (variant, rcr) in [
            (Variant::Hd6301V1, 0x7f),
            (Variant::Hd6301X0, 0x7c),
            (Variant::Hd6303Y, 0x78),
        ] {
            let (cpu, _, _) = run(variant, &code);
            assert_eq!((cpu.a, cpu.b), (rcr, TDRE), "{variant:?}");
        }
        let (cpu, _, _) = run(Variant::Hd6301V1, &[0x96, 0x08]);
        assert_eq!(cpu.a, 0, "TCSR");
        assert_eq!(Variant::Hd6301V1.rom_base(), Some(0xf000));
        assert_eq!(Variant::Hd6301Y0.rom_base(), Some(0xc000));
        assert_eq!(Variant::Hd6303Y.rom_base(), None);
    }

    // ---- Arithmetic and logic ----

    #[derive(Clone, Copy, PartialEq)]
    enum Alu {
        Add,
        Adc,
        Sub,
        Sbc,
        Cmp,
    }

    #[test]
    fn eight_bit_arithmetic_matches_a_reference_for_all_operands() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let ops = [
            (0x8b, false, Alu::Add),
            (0x89, false, Alu::Adc),
            (0x80, false, Alu::Sub),
            (0x82, false, Alu::Sbc),
            (0x81, false, Alu::Cmp),
            (0xcb, true, Alu::Add),
            (0xc9, true, Alu::Adc),
            (0xc0, true, Alu::Sub),
            (0xc2, true, Alu::Sbc),
            (0xc1, true, Alu::Cmp),
        ];
        let other = 0x5a;
        for (op, on_b, alu) in ops {
            for r in 0..=255u8 {
                for m in 0..=255u8 {
                    for carry in 0..=1u8 {
                        if on_b {
                            (cpu.a, cpu.b) = (other, r);
                        } else {
                            (cpu.a, cpu.b) = (r, other);
                        }
                        // H is set before: subtractions keep it.
                        cpu.cc = 0xc0 | I | H | carry;
                        assert_eq!(one(&mut cpu, &mut bus, &[op, m]), 2);
                        let (result, flags) = match alu {
                            Alu::Add => add_reference(r, m, 0),
                            Alu::Adc => add_reference(r, m, carry),
                            Alu::Sub | Alu::Cmp => sub_reference(r, m, 0),
                            Alu::Sbc => sub_reference(r, m, carry),
                        };
                        let result = if alu == Alu::Cmp { r } else { result };
                        let kept = match alu {
                            Alu::Add | Alu::Adc => 0xc0 | I,
                            _ => 0xc0 | I | H,
                        };
                        let (acc, unchanged) = if on_b { (cpu.b, cpu.a) } else { (cpu.a, cpu.b) };
                        assert_eq!(
                            (acc, unchanged, cpu.cc),
                            (result, other, kept | flags),
                            "{op:02x} {r:02x} {m:02x} carry {carry}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn aba_sba_cba_work_on_the_accumulators() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        for a in 0..=255u8 {
            for b in (0..=255u8).step_by(3) {
                (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I | C);
                assert_eq!(one(&mut cpu, &mut bus, &[0x1b]), 1);
                let (r, flags) = add_reference(a, b, 0);
                assert_eq!(
                    (cpu.a, cpu.cc),
                    (r, 0xc0 | I | flags),
                    "ABA {a:02x} {b:02x}"
                );
                (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I | H | C);
                one(&mut cpu, &mut bus, &[0x10]);
                let (r, flags) = sub_reference(a, b, 0);
                assert_eq!(
                    (cpu.a, cpu.cc),
                    (r, 0xc0 | I | H | flags),
                    "SBA {a:02x} {b:02x}"
                );
                (cpu.a, cpu.b, cpu.cc) = (a, b, 0xc0 | I);
                one(&mut cpu, &mut bus, &[0x11]);
                assert_eq!(
                    (cpu.a, cpu.cc),
                    (a, 0xc0 | I | flags),
                    "CBA {a:02x} {b:02x}"
                );
            }
        }
    }

    #[test]
    fn logical_operations_set_n_and_z_clear_v_and_keep_c() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let ops: [(u8, Combine, bool); 5] = [
            (0x84, |r, m| r & m, true),
            (0x8a, |r, m| r | m, true),
            (0x88, |r, m| r ^ m, true),
            (0x85, |r, m| r & m, false),
            (0x86, |_, m| m, true),
        ];
        for (op, f, stores) in ops {
            for (offset, on_b) in [(0x00, false), (0x40, true)] {
                for r in 0..=255u8 {
                    for m in 0..=255u8 {
                        (cpu.a, cpu.b) = if on_b { (0x5a, r) } else { (r, 0x5a) };
                        cpu.cc = 0xc0 | I | H | V | C;
                        assert_eq!(one(&mut cpu, &mut bus, &[op + offset, m]), 2);
                        let result = f(r, m);
                        let acc = if on_b { cpu.b } else { cpu.a };
                        let expected = if stores { result } else { r };
                        assert_eq!((acc, cpu.cc), (expected, 0xc0 | I | H | C | nz(result)));
                    }
                }
            }
        }
    }

    #[test]
    fn daa_adjusts_bcd_sums() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let bcd = |n: u32| ((n / 10) << 4 | (n % 10)) as u8;
        for a in 0..100u32 {
            for b in 0..100u32 {
                for carry in 0..=1u32 {
                    cpu.a = bcd(a);
                    cpu.cc = 0xc0 | I | V | carry as u8;
                    bus.load(START, &[0x89, bcd(b), 0x19]);
                    cpu.pc = START;
                    cpu.step(&mut bus);
                    assert_eq!(cpu.step(&mut bus), 2);
                    let sum = a + b + carry;
                    let expected = bcd(sum % 100);
                    let c = if sum >= 100 { C } else { 0 };
                    let kept = cpu.cc & H;
                    assert_eq!(
                        (cpu.a, cpu.cc),
                        (expected, 0xc0 | I | kept | nz(expected) | c),
                        "{a} + {b} + {carry}"
                    );
                }
            }
        }
    }

    #[test]
    fn daa_keeps_a_carry_and_clears_v() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        // 0x05 with C: 0x65, C stays.
        (cpu.a, cpu.cc) = (0x05, 0xc0 | V | C);
        one(&mut cpu, &mut bus, &[0x19]);
        assert_eq!((cpu.a, cpu.cc), (0x65, 0xc0 | C));
        // 0x9a: both nibbles corrected, 0x00 with C.
        (cpu.a, cpu.cc) = (0x9a, 0xc0);
        one(&mut cpu, &mut bus, &[0x19]);
        assert_eq!((cpu.a, cpu.cc), (0x00, 0xc0 | Z | C));
    }

    #[test]
    fn one_operand_operations_match_a_reference_in_every_mode() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let lows = [0x0, 0x3, 0x4, 0x6, 0x7, 0x8, 0x9, 0xa, 0xc, 0xd, 0xf];
        for low in lows {
            for m in 0..=255u8 {
                for before in [
                    0xc0 | I,
                    0xc0 | I | C,
                    0xc0 | I | H | V,
                    0xc0 | V | C | N | Z,
                ] {
                    let (result, cc) = unary_reference(low, m, before);
                    // A and B.
                    (cpu.a, cpu.b, cpu.cc) = (m, 0x77, before);
                    assert_eq!(one(&mut cpu, &mut bus, &[0x40 | low]), 1);
                    assert_eq!(
                        (cpu.a, cpu.b, cpu.cc),
                        (result, 0x77, cc),
                        "{low:x}A {m:02x}"
                    );
                    (cpu.a, cpu.b, cpu.cc) = (0x77, m, before);
                    assert_eq!(one(&mut cpu, &mut bus, &[0x50 | low]), 1);
                    assert_eq!(
                        (cpu.a, cpu.b, cpu.cc),
                        (0x77, result, cc),
                        "{low:x}B {m:02x}"
                    );
                    // Indexed and extended.
                    let memory_cycles = match low {
                        0xd => 4,
                        0xf => 5,
                        _ => 6,
                    };
                    let stored = if low == 0xd { m } else { result };
                    bus.mem[0x2005] = m;
                    (cpu.x, cpu.cc) = (0x2000, before);
                    assert_eq!(one(&mut cpu, &mut bus, &[0x60 | low, 0x05]), memory_cycles);
                    assert_eq!(
                        (bus.byte(0x2005), cpu.cc),
                        (stored, cc),
                        "{low:x} 5,X {m:02x}"
                    );
                    bus.mem[0x3456] = m;
                    cpu.cc = before;
                    assert_eq!(
                        one(&mut cpu, &mut bus, &[0x70 | low, 0x34, 0x56]),
                        memory_cycles
                    );
                    assert_eq!(
                        (bus.byte(0x3456), cpu.cc),
                        (stored, cc),
                        "{low:x} ext {m:02x}"
                    );
                }
            }
        }
    }

    #[test]
    fn sixteen_bit_arithmetic_matches_a_reference() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let mut lcg = Lcg(0x1234_5678);
        let edges = [
            0x0000, 0x0001, 0x007f, 0x0080, 0x00ff, 0x7fff, 0x8000, 0x8001, 0xffff,
        ];
        let mut pairs: Vec<(u16, u16)> = edges
            .iter()
            .flat_map(|&d| edges.iter().map(move |&m| (d, m)))
            .collect();
        pairs.extend((0..50_000).map(|_| (lcg.word(), lcg.word())));
        for (d, m) in pairs {
            let [high, low] = m.to_be_bytes();
            // ADDD
            cpu.set_d(d);
            cpu.cc = 0xc0 | I | H;
            assert_eq!(one(&mut cpu, &mut bus, &[0xc3, high, low]), 3);
            let r = d.wrapping_add(m);
            let signed = i32::from(d as i16) + i32::from(m as i16);
            let v = if i16::try_from(signed).is_err() { V } else { 0 };
            let c = if u32::from(d) + u32::from(m) > 0xffff {
                C
            } else {
                0
            };
            assert_eq!(
                (cpu.d(), cpu.cc),
                (r, 0xc0 | I | H | nz16_reference(r) | v | c)
            );
            // SUBD and CPX
            let r = d.wrapping_sub(m);
            let signed = i32::from(d as i16) - i32::from(m as i16);
            let v = if i16::try_from(signed).is_err() { V } else { 0 };
            let c = if d < m { C } else { 0 };
            let flags = 0xc0 | I | H | nz16_reference(r) | v | c;
            cpu.set_d(d);
            cpu.cc = 0xc0 | I | H;
            assert_eq!(one(&mut cpu, &mut bus, &[0x83, high, low]), 3);
            assert_eq!((cpu.d(), cpu.cc), (r, flags), "SUBD {d:04x} {m:04x}");
            cpu.x = d;
            cpu.cc = 0xc0 | I | H;
            assert_eq!(one(&mut cpu, &mut bus, &[0x8c, high, low]), 3);
            assert_eq!((cpu.x, cpu.cc), (d, flags), "CPX {d:04x} {m:04x}");
        }
    }

    #[test]
    fn d_shifts_and_mul_match_a_reference() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        for d in 0..=0xffffu16 {
            cpu.set_d(d);
            cpu.cc = 0xc0 | H;
            assert_eq!(one(&mut cpu, &mut bus, &[0x04]), 1);
            let r = d >> 1;
            let c = (d & 1) as u8;
            let flags = nz16_reference(r) | c | if c != 0 { V } else { 0 };
            assert_eq!((cpu.d(), cpu.cc), (r, 0xc0 | H | flags), "LSRD {d:04x}");
            cpu.set_d(d);
            cpu.cc = 0xc0 | H;
            one(&mut cpu, &mut bus, &[0x05]);
            let r = d << 1;
            let (n, c) = ((r >> 15) as u8, (d >> 15) as u8);
            let flags = nz16_reference(r) | c | if n == c { 0 } else { V };
            assert_eq!((cpu.d(), cpu.cc), (r, 0xc0 | H | flags), "ASLD {d:04x}");
            // MUL: A × B in D, C = bit 7 of the product, the other flags kept.
            let [a, b] = d.to_be_bytes();
            cpu.set_d(d);
            cpu.cc = 0xc0 | N | Z | V;
            assert_eq!(one(&mut cpu, &mut bus, &[0x3d]), 7);
            let product = u16::from(a) * u16::from(b);
            let c = if product & 0x80 != 0 { C } else { 0 };
            assert_eq!(
                (cpu.d(), cpu.cc),
                (product, 0xc0 | N | Z | V | c),
                "MUL {a} {b}"
            );
        }
    }

    #[test]
    fn abx_xgdx_and_the_index_and_stack_moves() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        (cpu.x, cpu.b, cpu.cc) = (0xfff0, 0x20, 0xc0);
        assert_eq!(one(&mut cpu, &mut bus, &[0x3a]), 1);
        assert_eq!(
            (cpu.x, cpu.cc),
            (0x0010, 0xc0),
            "ABX wraps, B unsigned, no flag"
        );
        (cpu.a, cpu.b, cpu.x) = (0x12, 0x34, 0xabcd);
        assert_eq!(one(&mut cpu, &mut bus, &[0x18]), 2);
        assert_eq!((cpu.d(), cpu.x, cpu.cc), (0xabcd, 0x1234, 0xc0), "XGDX");
        cpu.x = 0xffff;
        one(&mut cpu, &mut bus, &[0x08]);
        assert_eq!((cpu.x, cpu.cc & Z), (0, Z), "INX to zero");
        one(&mut cpu, &mut bus, &[0x09]);
        assert_eq!((cpu.x, cpu.cc & Z), (0xffff, 0), "DEX");
        cpu.cc = 0xc0 | N | V | C;
        cpu.x = 1;
        one(&mut cpu, &mut bus, &[0x09]);
        assert_eq!(cpu.cc, 0xc0 | N | Z | V | C, "DEX changes Z only");
        // The undocumented 0x12 and 0x13 add the byte above the stack to X.
        (cpu.sp, cpu.x) = (0x0eff, 0x1000);
        bus.mem[0x0f00] = 0x34;
        assert_eq!(one(&mut cpu, &mut bus, &[0x12]), 4);
        assert_eq!(cpu.x, 0x1034);
        one(&mut cpu, &mut bus, &[0x13]);
        assert_eq!(cpu.x, 0x1068);
    }

    #[test]
    fn transfers_and_flag_instructions() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        (cpu.a, cpu.b, cpu.cc) = (0x80, 0x00, 0xc0 | V | C);
        one(&mut cpu, &mut bus, &[0x16]);
        assert_eq!((cpu.b, cpu.cc), (0x80, 0xc0 | N | C), "TAB");
        cpu.b = 0;
        one(&mut cpu, &mut bus, &[0x17]);
        assert_eq!((cpu.a, cpu.cc), (0, 0xc0 | Z | C), "TBA");
        for (op, before, after) in [
            (0x0a, 0xff, !V),
            (0x0b, 0xc0, 0xc0 | V),
            (0x0c, 0xff, !C),
            (0x0d, 0xc0, 0xc0 | C),
            (0x0e, 0xff, !I),
            (0x0f, 0xc0, 0xc0 | I),
        ] {
            cpu.cc = before;
            one(&mut cpu, &mut bus, &[op]);
            assert_eq!(cpu.cc, after, "{op:02x}");
        }
        cpu.cc = 0xc0 | I;
        cpu.a = 0x0b;
        one(&mut cpu, &mut bus, &[0x06]);
        assert_eq!(cpu.cc, 0xcb, "TAP, bits 7 and 6 stay set");
        one(&mut cpu, &mut bus, &[0x07]);
        assert_eq!(cpu.a, 0xcb, "TPA");
    }

    // ---- Addressing modes ----

    #[test]
    fn every_addressing_mode_reads_the_same_operand() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let ops8 = [
            0x80, 0x81, 0x82, 0x84, 0x85, 0x86, 0x88, 0x89, 0x8a, 0x8b, 0xc0, 0xc1, 0xc2, 0xc4,
            0xc5, 0xc6, 0xc8, 0xc9, 0xca, 0xcb,
        ];
        let mut lcg = Lcg(99);
        for op in ops8 {
            for _ in 0..200 {
                let (a, b, m) = (lcg.word() as u8, lcg.word() as u8, lcg.word() as u8);
                let cc = 0xc0 | (lcg.word() as u8 & 0x3f);
                let mut results = Vec::new();
                for (mode, code, cycles) in [
                    (0, vec![op, m], 2),
                    (1, vec![op + 0x10, 0x90], 3),
                    (2, vec![op + 0x20, 0x10], 4),
                    (3, vec![op + 0x30, 0x34, 0x56], 4),
                ] {
                    // The direct operand is in the internal RAM, the bus has another value.
                    cpu.ram_mut()[0x10] = m;
                    bus.mem[0x90] = !m;
                    bus.mem[0x2010] = m;
                    bus.mem[0x3456] = m;
                    (cpu.a, cpu.b, cpu.x, cpu.cc) = (a, b, 0x2000, cc);
                    assert_eq!(
                        one(&mut cpu, &mut bus, &code),
                        cycles,
                        "{op:02x} mode {mode}"
                    );
                    results.push((cpu.a, cpu.b, cpu.cc));
                }
                assert!(
                    results.iter().all(|&r| r == results[0]),
                    "{op:02x}: {results:x?}"
                );
            }
        }
        // 16-bit operands: SUBD, LDS, ADDD, LDD, LDX (CPX below).
        for op in [0x83, 0x8e, 0xc3, 0xcc, 0xce] {
            for _ in 0..200 {
                let (d, m) = (lcg.word(), lcg.word());
                let [high, low] = m.to_be_bytes();
                let mut results = Vec::new();
                for (mode, code, cycles) in [
                    (0, vec![op, high, low], 3),
                    (1, vec![op + 0x10, 0x90], 4),
                    (2, vec![op + 0x20, 0x10], 5),
                    (3, vec![op + 0x30, 0x34, 0x56], 5),
                ] {
                    cpu.ram_mut()[0x10..0x12].copy_from_slice(&[high, low]);
                    bus.load(0x0090, &[!high, !low]);
                    bus.load(0x2010, &[high, low]);
                    bus.load(0x3456, &[high, low]);
                    cpu.set_d(d);
                    (cpu.x, cpu.sp, cpu.cc) = (0x2000, 0x0fff, 0xc0);
                    assert_eq!(
                        one(&mut cpu, &mut bus, &code),
                        cycles,
                        "{op:02x} mode {mode}"
                    );
                    results.push((cpu.d(), cpu.x, cpu.sp, cpu.cc));
                }
                assert!(
                    results.iter().all(|&r| r == results[0]),
                    "{op:02x}: {results:x?}"
                );
            }
        }
    }

    #[test]
    fn cpx_compares_x_in_every_mode() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        for (x, m, flags) in [
            (0x1234u16, 0x1234u16, Z),
            (0x1234, 0x1235, N | C),
            (0x8000, 0x0001, V),
        ] {
            let [high, low] = u16::to_be_bytes(m);
            cpu.ram_mut()[0x10..0x12].copy_from_slice(&[high, low]);
            bus.load(x.wrapping_add(0x10), &[high, low]);
            bus.load(0x3456, &[high, low]);
            for code in [
                vec![0x8c, high, low],
                vec![0x9c, 0x90],
                vec![0xac, 0x10],
                vec![0xbc, 0x34, 0x56],
            ] {
                (cpu.x, cpu.cc) = (x, 0xc0);
                one(&mut cpu, &mut bus, &code);
                assert_eq!((cpu.x, cpu.cc), (x, 0xc0 | flags), "{code:x?}");
            }
        }
    }

    #[test]
    fn stores_write_every_mode_and_set_n_and_z() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        // STAA, STAB (one byte), STD, STX, STS (two).
        for (op, wide) in [
            (0x97, false),
            (0xd7, false),
            (0xdd, true),
            (0xdf, true),
            (0x9f, true),
        ] {
            for (mode, cycles8, cycles16) in [(0, 3, 4), (1, 4, 5), (2, 4, 5)] {
                for value in [0x0000u16, 0x8001, 0x4080] {
                    let code = match mode {
                        0 => vec![op, 0x90],
                        1 => vec![op + 0x10, 0x10],
                        _ => vec![op + 0x20, 0x34, 0x56],
                    };
                    if op == 0xdf && mode == 1 && value < 0x100 {
                        // X would index the registers.
                        continue;
                    }
                    let [high, low] = value.to_be_bytes();
                    cpu.set_d(value);
                    (cpu.x, cpu.sp, cpu.cc) = (0x2000, value, 0xc0 | V | C);
                    if op == 0xdf {
                        cpu.x = value;
                    }
                    let (a, b) = (cpu.a, cpu.b);
                    let index_base = cpu.x;
                    let expected_cycles = if wide { cycles16 } else { cycles8 };
                    assert_eq!(one(&mut cpu, &mut bus, &code), expected_cycles);
                    let stored = match op {
                        0x97 => u16::from(a),
                        0xd7 => u16::from(b),
                        _ => value,
                    };
                    let address = match mode {
                        0 => 0x90,
                        1 => index_base.wrapping_add(0x10),
                        _ => 0x3456,
                    };
                    let read = |cpu: &Cpu, bus: &TestBus, at: u16| {
                        if (0x80..0x100).contains(&at) {
                            cpu.ram()[usize::from(at - 0x80)]
                        } else {
                            bus.byte(at)
                        }
                    };
                    let flags = if wide {
                        nz16_reference(stored)
                    } else {
                        nz(stored as u8)
                    };
                    assert_eq!(cpu.cc, 0xc0 | C | flags, "{op:02x} mode {mode} {value:04x}");
                    if wide {
                        assert_eq!(
                            [read(&cpu, &bus, address), read(&cpu, &bus, address + 1)],
                            [high, low],
                            "{op:02x} mode {mode}"
                        );
                    } else {
                        assert_eq!(read(&cpu, &bus, address), stored as u8);
                    }
                }
            }
        }
    }

    #[test]
    fn aim_oim_eim_tim_combine_an_immediate_with_memory() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        let ops: [(u8, Combine, bool); 4] = [
            (0x61, |m, i| m & i, true),
            (0x62, |m, i| m | i, true),
            (0x65, |m, i| m ^ i, true),
            (0x6b, |m, i| m & i, false),
        ];
        let mut lcg = Lcg(7);
        for (op, f, writes) in ops {
            for _ in 0..500 {
                let (m, mask) = (lcg.word() as u8, lcg.word() as u8);
                let r = f(m, mask);
                let stored = if writes { r } else { m };
                // Indexed.
                bus.mem[0x2008] = m;
                (cpu.x, cpu.cc) = (0x2000, 0xc0 | V | C);
                let cycles = if writes { 7 } else { 5 };
                assert_eq!(one(&mut cpu, &mut bus, &[op, mask, 0x08]), cycles);
                assert_eq!((bus.byte(0x2008), cpu.cc), (stored, 0xc0 | C | nz(r)));
                // Direct, in the internal RAM.
                cpu.ram_mut()[0x20] = m;
                cpu.cc = 0xc0 | V | C;
                let cycles = if writes { 6 } else { 4 };
                assert_eq!(one(&mut cpu, &mut bus, &[op + 0x10, mask, 0xa0]), cycles);
                assert_eq!((cpu.ram()[0x20], cpu.cc), (stored, 0xc0 | C | nz(r)));
            }
        }
    }

    // ---- Branches, jumps, the stack ----

    #[test]
    fn branches_follow_their_conditions() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        for op in 0x20..=0x2fu8 {
            for flags in 0..16u8 {
                let (n, z, v, c) = (
                    flags & N != 0,
                    flags & Z != 0,
                    flags & V != 0,
                    flags & C != 0,
                );
                let taken = match op {
                    0x20 => true,
                    0x21 => false,
                    0x22 => !c && !z,
                    0x23 => c || z,
                    0x24 => !c,
                    0x25 => c,
                    0x26 => !z,
                    0x27 => z,
                    0x28 => !v,
                    0x29 => v,
                    0x2a => !n,
                    0x2b => n,
                    0x2c => n == v,
                    0x2d => n != v,
                    0x2e => !z && n == v,
                    _ => z || n != v,
                };
                cpu.cc = 0xc0 | flags;
                assert_eq!(one(&mut cpu, &mut bus, &[op, 0x10]), 3);
                assert_eq!(
                    cpu.pc,
                    if taken { START + 0x12 } else { START + 2 },
                    "{op:02x}"
                );
                assert_eq!(cpu.cc, 0xc0 | flags);
                one(&mut cpu, &mut bus, &[op, 0xf0]);
                assert_eq!(
                    cpu.pc,
                    if taken { START - 14 } else { START + 2 },
                    "{op:02x} back"
                );
            }
        }
    }

    #[test]
    fn subroutines_and_jumps_in_every_mode() {
        let code = [
            0xbd, 0x20, 0x00, // JSR $2000
            0x9d, 0x50, // JSR $50 (external on the V parts)
            0xce, 0x21, 0x00, // LDX #$2100
            0xad, 0x04, // JSR 4,X
            0x8d, 0x05, // BSR +5
            0x7e, 0x10, 0x13, // JMP $1013
            0x01, 0x01, // (skipped)
            0x4c, 0x39, // INCA, RTS: the BSR's routine
            0xce, 0x10, 0x18, // LDX #$1018
            0x6e, 0x00, // JMP 0,X: the end
        ];
        let (program, end) = ended(&code);
        assert_eq!(end, 0x1018);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        for routine in [0x2000, 0x0050, 0x2104] {
            bus.load(routine, &[0x4c, 0x39]);
        }
        assert_eq!(cpu.step(&mut bus), 6);
        assert_eq!((cpu.pc, cpu.sp), (0x2000, STACK - 2));
        assert_eq!(
            bus.word(STACK - 1),
            0x1003,
            "the return address, high byte first"
        );
        run_to(&mut cpu, &mut bus, end);
        assert_eq!((cpu.a, cpu.sp), (4, STACK));
    }

    #[test]
    fn pushes_pulls_and_stack_transfers() {
        let code = [
            0x86, 0x11, // LDAA #$11
            0xc6, 0x22, // LDAB #$22
            0xce, 0x33, 0x44, // LDX #$3344
            0x36, // PSHA
            0x37, // PSHB
            0x3c, // PSHX
            0x30, // TSX
            0xff, 0x21, 0x00, // STX $2100
            0x4f, 0x5f, // CLRA, CLRB
            0xce, 0x00, 0x00, // LDX #0
            0x38, // PULX
            0xff, 0x21, 0x02, // STX $2102
            0x33, // PULB
            0x32, // PULA
            0x34, // DES
            0x34, // DES
            0x31, // INS
            0xbf, 0x21, 0x04, // STS $2104
            0xce, 0x20, 0x00, // LDX #$2000
            0x35, // TXS
        ];
        let (cpu, bus, _) = run(Variant::Hd6301V1, &code);
        assert_eq!(bus.word(0x2100), STACK - 3, "TSX: the last byte pushed");
        assert_eq!(bus.word(0x2102), 0x3344, "PULX");
        assert_eq!((cpu.a, cpu.b), (0x11, 0x22));
        assert_eq!(bus.word(0x2104), STACK - 1, "DES, DES, INS");
        assert_eq!(cpu.sp, 0x1fff, "TXS");
        assert_eq!([bus.byte(STACK), bus.byte(STACK - 1)], [0x11, 0x22]);
        assert_eq!(bus.word(STACK - 3), 0x3344);
    }

    // ---- Interrupts ----

    #[test]
    fn irq1_stacks_everything_and_rti_restores_it() {
        let (program, _) = ended(&[0x0e, 0x01, 0x01]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        bus.load(HANDLER, &[0x3b]);
        (cpu.a, cpu.b, cpu.x) = (0x11, 0x22, 0x3344);
        cpu.set_irq1(true);
        cpu.step(&mut bus); // CLI: the interrupt waits for one instruction
        cpu.step(&mut bus); // NOP
        assert_eq!(cpu.pc, START + 2);
        assert_eq!(cpu.step(&mut bus), 12);
        assert_eq!((cpu.pc, cpu.sp, cpu.cc & I), (HANDLER, STACK - 7, I));
        let stacked: Vec<u8> = (STACK - 6..=STACK).map(|a| bus.byte(a)).collect();
        assert_eq!(
            stacked,
            [0xc0, 0x22, 0x11, 0x33, 0x44, 0x10, 0x02],
            "CC B A X PC"
        );
        cpu.set_irq1(false);
        (cpu.a, cpu.b, cpu.x) = (0, 0, 0);
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!((cpu.pc, cpu.sp, cpu.cc), (START + 2, STACK, 0xc0));
        assert_eq!((cpu.a, cpu.b, cpu.x), (0x11, 0x22, 0x3344));
    }

    #[test]
    fn a_level_irq_is_taken_again_until_released_and_waits_while_masked() {
        let (program, end) = ended(&[]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        // INC $2000, RTI
        bus.load(HANDLER, &[0x7c, 0x20, 0x00, 0x3b]);
        cpu.set_irq1(true);
        for _ in 0..20 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.pc, bus.byte(0x2000)), (end, 0), "masked");
        cpu.cc &= !I;
        run_until(&mut cpu, &mut bus, 200);
        assert!(bus.byte(0x2000) > 3, "taken again and again");
        cpu.set_irq1(false);
        let count = bus.byte(0x2000);
        run_until(&mut cpu, &mut bus, 400);
        assert!(bus.byte(0x2000) <= count + 1);
    }

    #[test]
    fn nmi_is_edge_triggered_and_not_masked() {
        let (program, end) = ended(&[]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_NMI, HANDLER);
        bus.load(HANDLER, &[0x7c, 0x20, 0x00, 0x3b]);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(&mut bus), 12, "taken with I set");
        assert_eq!(cpu.pc, HANDLER);
        run_until(&mut cpu, &mut bus, 300);
        assert_eq!((bus.byte(0x2000), cpu.pc), (1, end), "once for a held line");
        cpu.set_nmi(false);
        cpu.set_nmi(true);
        run_until(&mut cpu, &mut bus, 600);
        assert_eq!(bus.byte(0x2000), 2);
    }

    #[test]
    fn swi_stacks_and_masks() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x0e, 0x3f]);
        bus.set_vector(VECTOR_SWI, HANDLER);
        cpu.step(&mut bus);
        assert_eq!(cpu.step(&mut bus), 12);
        assert_eq!((cpu.pc, cpu.sp, cpu.cc & I), (HANDLER, STACK - 7, I));
        assert_eq!(bus.word(STACK - 1), START + 2);
    }

    #[test]
    fn undefined_opcodes_trap_with_their_own_address_stacked() {
        let undefined = [
            0x00, 0x02, 0x03, 0x14, 0x15, 0x1c, 0x1d, 0x1e, 0x1f, 0x41, 0x42, 0x45, 0x4b, 0x4e,
            0x51, 0x52, 0x55, 0x5b, 0x5e, 0x87, 0x8f, 0xc7, 0xcd, 0xcf,
        ];
        let mut trapped = Vec::new();
        for op in 0..=255u8 {
            let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[op, 0x01, 0x01]);
            bus.set_vector(VECTOR_TRAP, 0xee00);
            bus.set_vector(VECTOR_SWI, 0x1900);
            cpu.cc = 0xc0;
            let cycles = cpu.step(&mut bus);
            if cpu.pc == 0xee00 {
                trapped.push(op);
                assert_eq!(cycles, 16);
                assert_eq!((cpu.sp, cpu.cc & I), (STACK - 7, I));
                assert_eq!(bus.word(STACK - 1), START, "{op:02x}");
            }
        }
        assert_eq!(trapped, undefined);
    }

    #[test]
    fn wai_stacks_first_and_enters_in_four_cycles() {
        let (program, _) = ended(&[0x0e, 0x3e, 0x4c]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        bus.load(HANDLER, &[0x3b]);
        cpu.step(&mut bus);
        assert_eq!(cpu.step(&mut bus), 9);
        assert!(cpu.waiting());
        assert_eq!(cpu.sp, STACK - 7);
        for _ in 0..10 {
            assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
        }
        assert_eq!(cpu.pc, START + 2);
        cpu.set_irq1(true);
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
        cpu.set_irq1(false);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc, cpu.sp), (START + 2, STACK));
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 1);
    }

    #[test]
    fn a_masked_wai_waits_for_nmi() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x3e]);
        bus.set_vector(VECTOR_NMI, HANDLER);
        cpu.step(&mut bus);
        cpu.set_irq1(true);
        for _ in 0..10 {
            cpu.step(&mut bus);
        }
        assert!(cpu.waiting());
        cpu.set_nmi(true);
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
    }

    #[test]
    fn slp_sleeps_until_an_interrupt() {
        // CLI, SLP, INCA: the interrupt is taken, stacked as usual.
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x0e, 0x1a, 0x4c]);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        bus.load(HANDLER, &[0x3b]);
        cpu.step(&mut bus);
        assert_eq!(cpu.step(&mut bus), 4);
        assert!(cpu.waiting());
        assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
        assert_eq!(cpu.sp, STACK, "SLP stacks nothing");
        cpu.set_irq1(true);
        assert_eq!(cpu.step(&mut bus), 12);
        assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
        assert_eq!(bus.word(STACK - 1), START + 2);
        // Masked, a request ends the sleep without being taken.
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x1a, 0x4c]);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert!(cpu.waiting());
        cpu.set_irq1(true);
        assert_eq!(cpu.step(&mut bus), 1);
        assert_eq!((cpu.a, cpu.pc, cpu.sp), (1, START + 2, STACK));
    }

    #[test]
    fn cli_and_tap_let_one_instruction_run_before_an_interrupt() {
        for clear in [vec![0x0e], vec![0x4f, 0x06]] {
            let mut code = clear.clone();
            code.extend([0x4c, 0x4c]);
            let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &code);
            bus.set_vector(VECTOR_IRQ1, HANDLER);
            cpu.set_irq1(true);
            for _ in 0..=clear.len() {
                cpu.step(&mut bus);
            }
            assert_eq!(cpu.a, 1, "the instruction after {clear:x?} ran");
            cpu.step(&mut bus);
            assert_eq!(cpu.pc, HANDLER);
        }
    }

    #[test]
    fn interrupt_priorities_and_the_x_and_y_enables() {
        // V1: IRQ1 before the timer.
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x01]);
        bus.set_vector(VECTOR_IRQ1, 0x1801);
        bus.set_vector(VECTOR_OCI, 0x1802);
        cpu.tcsr = OCF | 0x08;
        cpu.set_irq1(true);
        cpu.cc = 0xc0;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x1801);
        // Y0: IRQ1 and IRQ2 wait for the RAM control register's enables.
        let code = [0x0e, 0x01, 0x01, 0x86, 0x7a, 0x97, 0x14, 0x01, 0x01];
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &code);
        bus.set_vector(VECTOR_IRQ1, 0x1801);
        bus.set_vector(VECTOR_IRQ2, 0x1802);
        cpu.set_irq2(true);
        for _ in 0..5 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.pc, START + 7, "IRQ2 enabled at last");
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x1802);
        cpu.cc &= !I;
        cpu.set_irq1(true);
        cpu.ram_ctrl |= 1;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x1801, "IRQ1 before IRQ2");
    }

    // ---- Timer ----

    #[test]
    fn the_counter_counts_e_cycles_and_reads_whole() {
        // Five NOPs, LDD $09.
        let (cpu, _, cycles) = run(
            Variant::Hd6301V1,
            &[0x01, 0x01, 0x01, 0x01, 0x01, 0xdc, 0x09],
        );
        assert_eq!((cpu.d(), cycles), (5, 9));
    }

    #[test]
    fn writing_the_counter() {
        let code = [
            0xcc, 0x12, 0x34, // LDD #$1234
            0xdd, 0x09, // STD $09: the high byte latched, then the whole word
            0xde, 0x09, // LDX $09
            0x97, 0x09, // STAA $09 alone: $FFF8
            0xdc, 0x09, // LDD $09
        ];
        let (cpu, _, _) = run(Variant::Hd6301V1, &code);
        assert_eq!(cpu.x, 0x1234 + 4);
        assert_eq!(cpu.d(), 0xfff8 + 3);
    }

    #[test]
    fn overflow_and_its_clearing_sequence() {
        let code = [
            0x97, 0x09, // STAA $09: the counter at $FFF8
            0x01, 0x01, 0x01, 0x01, // to $FFFF: TOF (and OCF, the compare being $FFFF)
            0x96, 0x09, // LDAA $09 before TCSR was read: TOF stays
            0xd6, 0x08, // LDAB $08: TCSR
            0x96, 0x09, // LDAA $09: TOF cleared
            0x96, 0x08, // LDAA $08
        ];
        let (cpu, _, _) = run(Variant::Hd6301V1, &code);
        assert_eq!((cpu.b, cpu.a), (TOF | OCF, OCF));
    }

    #[test]
    fn a_flag_set_after_tcsr_was_read_is_not_cleared() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        cpu.tcsr = TOF;
        cpu.pending_tcsr = 0;
        // TCSR read, then the flag set again, then the counter read: it stays.
        one(&mut cpu, &mut bus, &[0x96, 0x08]);
        cpu.tcsr |= TOF;
        cpu.pending_tcsr |= TOF;
        one(&mut cpu, &mut bus, &[0x96, 0x09]);
        assert_eq!(cpu.tcsr & TOF, TOF);
    }

    #[test]
    fn output_compare_sets_ocf_and_its_clearing_sequence() {
        let code = [
            0xcc, 0x00, 0x40, // LDD #$0040
            0xdd, 0x0b, // STD $0B
            0x96, 0x08, // loop: LDAA $08
            0x84, 0x40, // ANDA #$40
            0x27, 0xfa, // BEQ loop
            0xde, 0x09, // LDX $09: when it was seen
            0x97, 0x0c, // STAA $0C: OCF cleared (TCSR was read)
            0xd6, 0x08, // LDAB $08
        ];
        let (cpu, _, _) = run(Variant::Hd6301V1, &code);
        assert_eq!((cpu.a, cpu.b), (OCF, 0));
        assert!((0x40..0x60).contains(&cpu.x), "{:04x}", cpu.x);
        // Without reading TCSR, a compare write does not clear it.
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        cpu.tcsr = OCF;
        cpu.pending_tcsr = OCF;
        one(&mut cpu, &mut bus, &[0x97, 0x0c]);
        assert_eq!(cpu.tcsr, OCF);
    }

    #[test]
    fn output_compare_interrupts_periodically() {
        let code = [
            0xcc, 0x01, 0x00, // LDD #$0100
            0xdd, 0x0b, // STD $0B
            0x86, 0x08, // LDAA #EOCI
            0x97, 0x08, // STAA $08
            0x0e, // CLI
        ];
        let (program, _) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_OCI, HANDLER);
        let handler = [
            0x7c, 0x20, 0x00, // INC $2000
            0x96, 0x08, // LDAA $08
            0xdc, 0x0b, // LDD $0B
            0xc3, 0x01, 0x00, // ADDD #$0100
            0xdd, 0x0b, // STD $0B
            0x3b, // RTI
        ];
        bus.load(HANDLER, &handler);
        run_until(&mut cpu, &mut bus, 0xb40);
        assert_eq!(bus.byte(0x2000), 11, "at $100, $200 … $B00");
    }

    #[test]
    fn a_waiting_cpu_wakes_at_the_compare() {
        let code = [
            0xcc, 0x00, 0x30, // LDD #$0030: 3
            0xdd, 0x0b, // STD $0B: 7
            0x86, 0x08, // LDAA #EOCI: 9
            0x97, 0x08, // STAA $08: 12
            0x0e, // CLI: 13
            0x3e, // WAI: 22
        ];
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &code);
        bus.set_vector(VECTOR_OCI, HANDLER);
        run_to(&mut cpu, &mut bus, HANDLER);
        assert_eq!(cpu.cycles(), 0x30 + 4);
    }

    #[test]
    fn the_compare_drives_p21_when_it_is_an_output() {
        let code = [
            0x86, 0x02, 0x97, 0x01, // DDR2: P21 an output
            0x86, 0x01, 0x97, 0x08, // TCSR: OLVL
            0xcc, 0x00, 0x20, 0xdd, 0x0b, // compare at $20
        ];
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&code).0);
        run_until(&mut cpu, &mut bus, 0x18);
        assert!(
            bus.outputs.iter().all(|&(port, _)| port != 2),
            "port 2 not written yet"
        );
        run_until(&mut cpu, &mut bus, 0x28);
        assert_eq!(bus.outputs.last(), Some(&(2, 0x1f)));
        assert_eq!(cpu.port_latch(2) & 0x02, 0x02);
    }

    #[test]
    fn input_capture_on_the_selected_edge() {
        let (program, _) = ended(&[0x01; 10]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        for _ in 0..10 {
            cpu.step(&mut bus);
        }
        cpu.set_tin(true);
        assert_eq!(cpu.tcsr & ICF, 0, "a rising edge, the falling one selected");
        cpu.set_tin(false);
        assert_eq!(cpu.tcsr & ICF, ICF);
        // LDAA $08, LDX $0D: the capture, ICF cleared; LDAB $08.
        bus.load(
            START,
            &[0x96, 0x08, 0xde, 0x0d, 0xd6, 0x08, 0x86, IEDG, 0x97, 0x08],
        );
        cpu.pc = START;
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.a, cpu.x, cpu.b), (ICF, 10, 0));
        // The rising edge selected.
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        let now = cpu.counter as u16;
        cpu.set_tin(true);
        assert_eq!((cpu.tcsr & ICF, cpu.icr), (ICF, now));
    }

    #[test]
    fn capture_and_overflow_interrupts() {
        // EICI | ETOI, CLI, NOP.
        let (program, end) = ended(&[0x86, 0x14, 0x97, 0x08, 0x0e, 0x01]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.set_vector(VECTOR_ICI, 0x1801);
        bus.set_vector(VECTOR_TOI, 0x1802);
        run_to(&mut cpu, &mut bus, end);
        cpu.set_tin(true);
        cpu.set_tin(false);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x1801);
        cpu.cc &= !I;
        cpu.tcsr &= !ICF;
        cpu.pc = end;
        run_until(&mut cpu, &mut bus, 0x1_0004);
        assert_eq!(cpu.pc, 0x1802, "the overflow at $FFFF");
    }

    #[test]
    fn the_second_compare_of_the_y_parts() {
        let code = [
            0xcc, 0x00, 0x40, 0xdd, 0x19, // OCR2 = $0040
            0x86, 0x08, 0x97, 0x0f, // TCSR2: EOCI2
            0x0e, // CLI
        ];
        let (program, _) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
        bus.set_vector(VECTOR_OCI, HANDLER);
        let handler = [
            0x96, 0x0f, // LDAA $0F: TCSR2
            0x97, 0x50, // STAA $50 (internal RAM)
            0xc6, 0x80, 0xd7, 0x1a, // OCR2 low = $80: OCF2 cleared
            0x7c, 0x20, 0x00, // INC $2000
            0x3b,
        ];
        bus.load(HANDLER, &handler);
        run_until(&mut cpu, &mut bus, 0x100);
        assert_eq!(bus.byte(0x2000), 2, "at $40 and $80");
        assert_eq!(cpu.ram()[0x10], OCF2 | 0x10 | EOCI2);
        assert_eq!(cpu.tcsr & OCF, 0, "the first compare is apart");
    }

    #[test]
    fn the_compares_drive_p21_and_p25_on_the_y_parts() {
        let code = [
            0x86, 0x01, 0x97, 0x08, // TCSR: OLVL
            0x86, 0x07, 0x97, 0x0f, // TCSR2: OE1, OE2, OLVL2
            0xcc, 0x00, 0x30, 0xdd, 0x0b, // OCR1 = $30
            0xcc, 0x00, 0x60, 0xdd, 0x19, // OCR2 = $60
        ];
        let (mut cpu, mut bus) = machine(Variant::Hd6303Y, &ended(&code).0);
        run_until(&mut cpu, &mut bus, 0x38);
        assert_eq!(
            bus.outputs.last(),
            Some(&(2, 0xdf)),
            "P21 high, P25 still low"
        );
        run_until(&mut cpu, &mut bus, 0x68);
        assert_eq!(bus.outputs.last(), Some(&(2, 0xff)));
    }

    #[test]
    fn timer_2_counts_to_its_constant() {
        let code = [
            0x86, 0x09, 0x97, 0x1c, // TCONR = 9
            0x86, 0x10, 0x97, 0x1b, // TCSR3: T2E, the E clock: counts this store's 3 cycles
            0x01, 0x01, 0x01, 0x01, 0x01, 0x01, // 9
        ];
        let (mut cpu, mut bus, _) = run(Variant::Hd6301X0, &code);
        assert_eq!((cpu.t2cnt, cpu.tcsr3), (9, T2E));
        one(&mut cpu, &mut bus, &[0x01]);
        assert_eq!((cpu.t2cnt, cpu.tcsr3), (0, T2E | CMF));
        // LDAA $1B; ANDA #$7F; STAA $1B: CMF cleared by writing 0.
        bus.load(START, &[0x96, 0x1b, 0x84, 0x7f, 0x97, 0x1b]);
        cpu.pc = START;
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.a, T2E);
        assert_eq!(cpu.tcsr3 & CMF, 0);
        // A write to the counter stops it for the next instruction.
        one(&mut cpu, &mut bus, &[0x97, 0x1d]);
        assert_eq!(cpu.t2cnt, 0x10);
        one(&mut cpu, &mut bus, &[0x01]);
        assert_eq!(cpu.t2cnt, 0x11);
    }

    #[test]
    fn timer_2_fast_count_matches_individual_ticks_across_wrap_and_compare() {
        let (mut original, mut bus) = machine(Variant::Hd6303Y, &[]);
        original.pending &= !CHECK_IRQ;
        original.counter = 127;
        for limit in [0, 1, 74, 254, 255] {
            original.tconr = limit;
            for start in 0..=255 {
                original.t2cnt = start;
                let until = u32::from(limit.wrapping_sub(start)) + 1;
                for (clock, divider) in [(0, 1), (1, 8), (2, 128), (3, 0)] {
                    original.tcsr3 = T2E | 4 | clock; // toggle on every match
                    for cycles in [1, 3, until - 1, until, until + 1, 256] {
                        let mut fast = original.clone();
                        let mut reference = original.clone();
                        fast.advance(&mut bus, cycles);
                        let ticks = if divider == 0 {
                            0
                        } else {
                            cycles.div_ceil(divider)
                        };
                        reference.timer2_ticks(&mut bus, ticks);
                        assert_eq!(fast.t2cnt, reference.t2cnt);
                        assert_eq!(fast.tcsr3, reference.tcsr3);
                        assert_eq!(fast.tout3, reference.tout3);
                        assert_eq!(fast.pending, reference.pending);
                    }
                }
            }
        }
    }

    #[test]
    fn timer_2_prescaler_follows_the_counter() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[]);
        one(&mut cpu, &mut bus, &[0x86, 0x11]);
        one(&mut cpu, &mut bus, &[0x97, 0x1b]); // T2E, E/8
        let first = cpu.t2cnt;
        for _ in 0..64 {
            one(&mut cpu, &mut bus, &[0x01]);
        }
        assert_eq!(cpu.t2cnt, first + 8);
    }

    #[test]
    fn timer_2_interrupts_and_toggles_its_output() {
        let code = [
            0x86, 199, 0x97, 0x1c, // TCONR = 199
            0x86, 0x54, 0x97, 0x1b, // TCSR3: ECMI, T2E, toggle the output
            0x0e, // CLI
        ];
        let (program, _) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
        bus.set_vector(VECTOR_CMI, HANDLER);
        let handler = [
            0x96, 0x1b, 0x84, 0x7f, 0x97, 0x1b, // CMF cleared
            0x7c, 0x20, 0x00, // INC $2000
            0x3b,
        ];
        bus.load(HANDLER, &handler);
        run_until(&mut cpu, &mut bus, 2050);
        assert_eq!(bus.byte(0x2000), 10, "every 200 cycles from 207");
        let p2: Vec<u8> = bus
            .outputs
            .iter()
            .filter(|o| o.0 == 2)
            .map(|o| o.1)
            .collect();
        assert_eq!(p2.len(), 11);
        assert!(p2.iter().step_by(2).all(|&v| v == 0xbf));
        assert!(p2.iter().skip(1).step_by(2).all(|&v| v == 0xff));
    }

    // ---- Ports ----

    #[test]
    fn ports_apply_their_direction() {
        let code = [
            0x86, 0x0f, 0x97, 0x00, // DDR1 = $0F
            0x86, 0xa5, 0x97, 0x02, // P1 = $A5
            0x96, 0x02, // LDAA P1
            0xb7, 0x20, 0x00, // STAA $2000
            0x86, 0x0f, 0x97, 0x00, // DDR1 again, unchanged: no output
            0x86, 0xff, 0x97, 0x04, // DDR3 = $FF
            0xd6, 0x06, // LDAB P3: the latch alone
        ];
        let (program, end) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        bus.pins[1] = 0x3c;
        run_to(&mut cpu, &mut bus, end);
        assert_eq!(bus.outputs, [(1, 0xf0), (1, 0xf5), (3, 0x00)]);
        assert_eq!((bus.byte(0x2000), cpu.b), (0x35, 0x00));
        assert_eq!(bus.port_reads, [1]);
        // A device pulling the output pins.
        cpu.set_input_override(3, 0x0f);
        bus.pins[3] = 0x0a;
        one(&mut cpu, &mut bus, &[0xd6, 0x06]);
        assert_eq!(cpu.b, 0x0a);
        assert_eq!((cpu.port_ddr(3), cpu.port_latch(1)), (0xff, 0xa5));
    }

    #[test]
    fn port_2_of_the_v_parts_has_five_pins() {
        let code = [
            0x86, 0x15, 0x97, 0x03, // P2 = $15, all inputs
            0x86, 0x03, 0x97, 0x01, // DDR2 = $03
            0x86, 0x1f, 0x97, 0x01, // DDR2 = $1F
        ];
        let (_, bus, _) = run(Variant::Hd6301V1, &code);
        assert_eq!(bus.outputs, [(2, 0x15), (2, 0x1d), (2, 0x15)]);
    }

    #[test]
    fn x_ports_have_their_narrow_directions_and_port_7() {
        let code = [
            0x86, 0x02, 0x97, 0x01, // DDR2 bit 1: P21–P27 outputs
            0x86, 0x00, 0x97, 0x03, // P2 = 0
            0x86, 0x01, 0x97, 0x04, // DDR3 bit 0: all outputs
            0x86, 0xff, 0x97, 0x18, // P7
            0x96, 0x18, // LDAA P7
            0xd6, 0x07, // LDAB P4: output only, the latch
            0x97, 0x00, // $00 and $05 are not registers on the X parts
            0x97, 0x05,
        ];
        let (program, end) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301X0, &program);
        bus.pins[4] = 0x00;
        run_to(&mut cpu, &mut bus, end);
        assert_eq!(bus.outputs, [(2, 0x01), (3, 0x00), (7, 0x1f)]);
        assert_eq!((cpu.port_ddr(2), cpu.port_ddr(3)), (0xfe, 0xff));
        assert_eq!((cpu.a, cpu.b), (0xff, 0x00));
        assert!(!bus.port_reads.contains(&4));
        assert_eq!((bus.byte(0x00), bus.byte(0x05)), (0xff, 0xff));
        // Port 5 reads IRQ1 and IRQ2 low while they are active.
        cpu.set_irq1(true);
        cpu.set_irq2(true);
        one(&mut cpu, &mut bus, &[0x96, 0x15]);
        assert_eq!(cpu.a, 0xfc);
    }

    #[test]
    fn y_ports_have_port_5_and_6_with_directions() {
        let code = [
            0x86, 0x01, 0x97, 0x00, // DDR1 bit 0: all outputs
            0x86, 0x0f, 0x97, 0x20, // DDR5 = $0F
            0x86, 0xa5, 0x97, 0x15, // P5 = $A5
            0x96, 0x15, // LDAA P5
            0xc6, 0xf0, 0xd7, 0x16, // DDR6 = $F0
            0xd6, 0x17, // LDAB P6
        ];
        let (program, end) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
        bus.pins[5] = 0x3c;
        bus.pins[6] = 0x5a;
        run_to(&mut cpu, &mut bus, end);
        assert_eq!(bus.outputs, [(1, 0x00), (5, 0xf0), (5, 0xf5), (6, 0x0f)]);
        assert_eq!((cpu.a, cpu.b), (0x35, 0x0a));
    }

    #[test]
    fn the_y_strobe_sets_port_6_flag_and_interrupts() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[]);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        one(&mut cpu, &mut bus, &[0x86, 0x40]);
        one(&mut cpu, &mut bus, &[0x97, 0x21]); // P6CSR: IS interrupt enabled
        cpu.set_is3(&mut bus, true);
        assert_eq!(cpu.p6csr & 0x80, 0, "the falling edge sets the flag");
        cpu.set_is3(&mut bus, false);
        one(&mut cpu, &mut bus, &[0x96, 0x21]);
        assert_eq!(cpu.a, 0xc7);
        // Read the control register, then port 6: cleared.
        one(&mut cpu, &mut bus, &[0x96, 0x17]);
        assert_eq!(cpu.p6csr & 0x80, 0);
        cpu.set_is3(&mut bus, true);
        cpu.set_is3(&mut bus, false);
        cpu.cc &= !I;
        one(&mut cpu, &mut bus, &[0x01]);
        assert_eq!(cpu.pc, HANDLER);
    }

    #[test]
    fn the_v_strobe_latches_port_3() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        one(&mut cpu, &mut bus, &[0x86, IS3_ENABLE | P3_LATCH]);
        one(&mut cpu, &mut bus, &[0x97, 0x0f]);
        bus.pins[3] = 0x5a;
        cpu.set_is3(&mut bus, true);
        bus.pins[3] = 0x00;
        one(&mut cpu, &mut bus, &[0x96, 0x06]);
        assert_eq!(cpu.a, 0x5a, "the latched pins");
        one(&mut cpu, &mut bus, &[0x96, 0x0f]);
        assert_eq!(cpu.a, IS3_FLAG | IS3_ENABLE | P3_LATCH);
        cpu.cc &= !I;
        one(&mut cpu, &mut bus, &[0x01]);
        assert_eq!(cpu.pc, HANDLER);
        one(&mut cpu, &mut bus, &[0x96, 0x06]);
        assert_eq!(
            cpu.p3csr & IS3_FLAG,
            0,
            "cleared by reading port 3 after the register"
        );
    }

    // ---- Memory map ----

    #[test]
    fn internal_ram_and_the_bus_on_each_layout() {
        let store = |address: u16| [0xb7, (address >> 8) as u8, address as u8];
        let cases: [(Variant, &[u16], &[u16], usize); 4] = [
            (
                Variant::Hd6301V1,
                &[0x0080, 0x00ff],
                &[0x0015, 0x007f, 0x0100],
                128,
            ),
            (
                Variant::Hd6301X0,
                &[0x0040, 0x00ff],
                &[0x001e, 0x003f, 0x0100],
                192,
            ),
            (
                Variant::Hd6301Y0,
                &[0x0040, 0x013f],
                &[0x0022, 0x003f, 0x0140],
                256,
            ),
            (
                Variant::Hd6303Y,
                &[0x0040, 0x013f],
                &[
                    0x0000, 0x0002, 0x0004, 0x0005, 0x0006, 0x0007, 0x0018, 0x0140,
                ],
                256,
            ),
        ];
        for (variant, internal, external, size) in cases {
            let mut code = vec![0x86, 0xaa];
            for &address in internal.iter().chain(external) {
                code.extend(store(address));
            }
            let (cpu, bus, _) = run(variant, &code);
            assert_eq!(cpu.ram().len(), size);
            for &address in internal {
                let index = usize::from(address - variant.ram().0);
                assert_eq!(
                    (cpu.ram()[index], bus.byte(address)),
                    (0xaa, 0),
                    "{address:04x}"
                );
            }
            for &address in external {
                assert_eq!(bus.byte(address), 0xaa, "{variant:?} {address:04x}");
            }
        }
    }

    #[test]
    fn code_runs_from_internal_ram() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&[0x9d, 0x90]).0);
        cpu.ram_mut()[0x10..0x12].copy_from_slice(&[0x4c, 0x39]);
        run_to(&mut cpu, &mut bus, START + 2);
        assert_eq!(cpu.a, 1);
    }

    // ---- Standby, serial ----

    #[test]
    fn standby_stops_the_clock_until_reset() {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&[]).0);
        cpu.set_standby(true);
        let counter = cpu.counter;
        assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
        assert_eq!((cpu.pc, cpu.counter), (START, counter));
        assert!(cpu.standby());
        cpu.set_standby(false);
        assert!(cpu.standby(), "only a reset leaves it");
        cpu.reset(&mut bus);
        assert!(!cpu.standby());
        // The Y parts' software standby: the RAM control register's bit 5 cleared.
        let (cpu, _, _) = run(Variant::Hd6301Y0, &[0x86, 0x58]);
        assert!(!cpu.standby());
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[0x86, 0x58, 0x97, 0x14, 0x4c]);
        for _ in 0..4 {
            cpu.step(&mut bus);
        }
        assert!(cpu.standby());
        assert_eq!(cpu.pc, START + 4);
    }

    #[test]
    fn serial_sends_at_once_and_interrupts_while_empty() {
        let code = [
            0x86, TE, 0x97, 0x11, // TRCSR: TE
            0x96, 0x11, // LDAA TRCSR
            0x97, 0x13, // STAA TDR: sent at once
            0xd6, 0x11, // LDAB TRCSR
        ];
        let (cpu, _, _) = run(Variant::Hd6301V1, &code);
        assert_eq!((cpu.a, cpu.b), (TDRE | TE, TDRE | TE));
        let code = [0x86, TE | TIE, 0x97, 0x11, 0x0e];
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&code).0);
        bus.set_vector(VECTOR_SCI, HANDLER);
        for _ in 0..5 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.pc, HANDLER);
    }

    #[test]
    fn serial_through_the_pins_shifts_bits_at_the_programmed_rate() {
        // E/16: ten idle bits after TE, then start, 0x55 from its lowest bit, stop.
        let code = [
            0x86,
            0x04,
            0x97,
            0x10, // RMCR: internal clock, E/16
            0x86,
            TE | RE,
            0x97,
            0x11, // TRCSR
            0xd6,
            0x11, // LDAB TRCSR: TDRE read, cleared by the write
            0x86,
            0x55,
            0x97,
            0x13, // TDR
        ];
        let (program, end) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
        cpu.set_serial_pins(true);
        run_to(&mut cpu, &mut bus, end);
        let (bit, _) = cpu.serial_clock().expect("a clock");
        assert_eq!(bit, 16);
        bus.outputs.clear();
        let start = cpu.cycles();
        run_until(&mut cpu, &mut bus, start + 16 * 30);
        let sent: Vec<u8> = bus
            .outputs
            .iter()
            .filter(|&&(port, _)| port == 2)
            .map(|&(_, value)| value >> 4 & 1)
            .collect();
        let mut frame = vec![1; 9];
        frame.extend([0, 1, 0, 1, 0, 1, 0, 1, 0, 1]);
        assert_eq!(sent, frame, "the last idle bits, the frame");
        assert_eq!(cpu.trcsr & TDRE, TDRE);
        // Received: P23 read at each bit time, 0xA5 framed.
        let mut line = vec![1, 1, 0];
        line.extend((0..8).map(|i| (0xa5u8 >> i) & 1));
        line.extend([1, 1]);
        let (_, next) = cpu.serial_clock().expect("a clock");
        for (i, &level) in line.iter().enumerate() {
            bus.pins[2] = if level == 1 { 0xff } else { 0xf7 };
            run_until(&mut cpu, &mut bus, next + 16 * i as u64 + 8);
        }
        assert_eq!(cpu.trcsr & (RDRF | ORFE), RDRF);
        assert_eq!(cpu.rdr, 0xa5);
        // Without the pins, a byte is sent at once and nothing is read.
        let (_, bus, _) = run(Variant::Hd6301V1, &code);
        assert!(bus.port_reads.is_empty());
    }

    // ---- Cycles, programs ----

    #[test]
    fn cycles_of_representative_instructions() {
        let cases: &[(&[u8], u32)] = &[
            (&[0x01], 1),
            (&[0x86, 0], 2),
            (&[0x96, 0x90], 3),
            (&[0xa6, 0], 4),
            (&[0xb6, 0x20, 0], 4),
            (&[0x97, 0x90], 3),
            (&[0xa7, 0], 4),
            (&[0xb7, 0x20, 0], 4),
            (&[0xcc, 0, 0], 3),
            (&[0xdc, 0x90], 4),
            (&[0xec, 0], 5),
            (&[0xfc, 0x20, 0], 5),
            (&[0xdd, 0x90], 4),
            (&[0xed, 0], 5),
            (&[0xfd, 0x20, 0], 5),
            (&[0xc3, 0, 0], 3),
            (&[0xd3, 0x90], 4),
            (&[0x83, 0, 0], 3),
            (&[0x8c, 0, 0], 3),
            (&[0x8e, 0, 0], 3),
            (&[0x9f, 0x90], 4),
            (&[0x8d, 0], 5),
            (&[0x9d, 0x90], 5),
            (&[0xad, 0], 5),
            (&[0xbd, 0x20, 0], 6),
            (&[0x6e, 0], 3),
            (&[0x7e, 0x20, 0], 3),
            (&[0x20, 0], 3),
            (&[0x21, 0], 3),
            (&[0x36], 4),
            (&[0x32], 3),
            (&[0x3c], 5),
            (&[0x38], 4),
            (&[0x39], 5),
            (&[0x3b], 10),
            (&[0x3f], 12),
            (&[0x3e], 9),
            (&[0x3d], 7),
            (&[0x3a], 1),
            (&[0x18], 2),
            (&[0x19], 2),
            (&[0x1a], 4),
            (&[0x08], 1),
            (&[0x30], 1),
            (&[0x35], 1),
            (&[0x04], 1),
            (&[0x05], 1),
            (&[0x1b], 1),
            (&[0x61, 0, 0], 7),
            (&[0x71, 0, 0x90], 6),
            (&[0x6b, 0, 0], 5),
            (&[0x7b, 0, 0x90], 4),
            (&[0x6c, 0], 6),
            (&[0x7c, 0x20, 0], 6),
            (&[0x6d, 0], 4),
            (&[0x7d, 0x20, 0], 4),
            (&[0x6f, 0], 5),
            (&[0x7f, 0x20, 0], 5),
            (&[0x4c], 1),
            (&[0x00], 16),
        ];
        for &(code, cycles) in cases {
            let (mut cpu, mut bus) = machine(Variant::Hd6301V1, code);
            assert_eq!(cpu.step(&mut bus), cycles, "{code:02x?}");
            assert_eq!(cpu.cycles(), u64::from(cycles));
        }
    }

    #[test]
    fn a_sorting_program() {
        let code = [
            0xc6, 0x0f, // LDAB #15: passes
            0xce, 0x20, 0x00, // outer: LDX #$2000
            0x37, // PSHB
            0xa6, 0x00, // inner: LDAA 0,X
            0xe6, 0x01, // LDAB 1,X
            0x11, // CBA
            0x23, 0x04, // BLS +4
            0xe7, 0x00, // STAB 0,X
            0xa7, 0x01, // STAA 1,X
            0x08, // INX
            0x8c, 0x20, 0x0f, // CPX #$200F
            0x26, 0xef, // BNE inner
            0x33, // PULB
            0x5a, // DECB
            0x26, 0xe7, // BNE outer
        ];
        let (program, end) = ended(&code);
        let (mut cpu, mut bus) = machine(Variant::Hd6303R, &program);
        let mut data = [
            9u8, 200, 3, 3, 0, 255, 17, 128, 127, 1, 64, 99, 42, 7, 250, 5,
        ];
        bus.load(0x2000, &data);
        run_to(&mut cpu, &mut bus, end);
        data.sort_unstable();
        assert_eq!(&bus.mem[0x2000..0x2010], &data);
        assert_eq!(cpu.sp, STACK);
    }

    #[test]
    fn a_copy_continues_the_same() {
        let (program, _) = ended(&[0x4c, 0x20, 0xfd]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
        for _ in 0..100 {
            cpu.step(&mut bus);
        }
        let mut copy = cpu.clone();
        for _ in 0..100 {
            cpu.step(&mut bus);
            copy.step(&mut bus);
        }
        assert_eq!(
            (cpu.a, cpu.pc, cpu.cycles()),
            (copy.a, copy.pc, copy.cycles())
        );
        assert!(format!("{cpu:?}").contains("Hd6301Y0"));
    }
}
