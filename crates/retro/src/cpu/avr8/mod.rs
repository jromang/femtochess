//! The Atmel ATmega88, an 8-bit AVR microcontroller: the CPU of Elektor's AVR-Max chess
//! computers (2009). Follows MAME's `src/devices/cpu/avr8/` (`avr8.cpp`, `avr8ops.hxx`;
//! BSD-3-Clause, copyright Ryan Holtz, Sandro Ronco, Felipe Sanches).
//!
//! - [`Cpu`]: the 32 registers, the status register (SREG), the stack pointer, the program
//!   counter (a word address in the 8 KB of flash, 4096 words), the I/O registers and the 1 KB
//!   of SRAM, in one data space: registers at `$00`–`$1F`, I/O at `$20`–`$FF`, SRAM at
//!   `$100`–`$4FF`. A clone is a snapshot.
//! - Every instruction of the AVR instruction set the ATmega88 has, with MAME's cycle counts
//!   (`ST X` takes one cycle, as in MAME; a skip takes one more cycle, two over a two-word
//!   instruction; a branch taken one more). The flags are the data sheet's, which MAME's are
//!   too but for LSR and ROR (MAME takes N from the operand's bit 7, the chip from the
//!   result's) and FMUL's carry (bit 15 of the product before the shift).
//! - The ports B, C and D reach the [`Bus`]: reading PINx reads its pins, writing PORTx or DDRx
//!   gives it `PORTx | !DDRx` (an input pin is not driven low), as MAME's callbacks do.
//! - Timer/counter 2 as MAME has it: its prescaler (1, 8, 32, 64, 128, 256 or 1024 cycles, MAME's
//!   counting of them included), the counter, the normal mode's overflow flag and interrupt;
//!   the overflow flag clears itself at the next count when the interrupt is not taken, as in
//!   MAME. The other waveform modes count without setting flags (MAME's default).
//! - Interrupts: taken before an instruction when one is pending, enabled and SREG's I is set,
//!   the lowest vector first; the entry takes no cycles (as in MAME) and wakes the CPU from
//!   SLEEP, which lasts while SMCR's SE bit is set until an interrupt. As in MAME, an interrupt
//!   can follow SEI at once.
//!
//! Time is counted in clock cycles: [`Cpu::step`] runs one instruction (after an interrupt's
//! entry, if one is due), or lets time go by while the CPU sleeps (at most [`IDLE_SLICE`]
//! cycles, up to the timer's next event), and returns its cycles. The timer is brought up to
//! date only when it is due or its registers are read or written, never per instruction.
//!
//! Left out, as the AVR-Max programs need none of them: timers 0 and 1, the EEPROM, the
//! watchdog, the external and pin-change interrupts, SPI, TWI, the USART and the ADC (their
//! registers read back what is written); the opcodes the ATmega88 lacks or MAME leaves out
//! (SPM, BREAK, EIJMP, EICALL, ELPM without RAMPZ…) do nothing.

use std::sync::Arc;

/// Words of flash: 8 KB.
pub const FLASH_WORDS: usize = 0x1000;
/// The program counter's mask: a word address in the flash.
const PC_MASK: u32 = FLASH_WORDS as u32 - 1;
/// The data space: registers, I/O and SRAM, `$000`–`$4FF`.
const DATA_SIZE: usize = 0x500;
/// The longest slice of time a step lets go by while the CPU sleeps, in cycles.
pub const IDLE_SLICE: u32 = 256;

// SREG bits.
pub const C: u8 = 0x01;
pub const Z: u8 = 0x02;
pub const N: u8 = 0x04;
pub const V: u8 = 0x08;
pub const S: u8 = 0x10;
pub const H: u8 = 0x20;
pub const T: u8 = 0x40;
pub const I: u8 = 0x80;

// I/O registers, by their data space addresses.
const PINB: u16 = 0x23;
const DDRB: u16 = 0x24;
const PORTB: u16 = 0x25;
const PINC: u16 = 0x26;
const DDRC: u16 = 0x27;
const PORTC: u16 = 0x28;
const PIND: u16 = 0x29;
const DDRD: u16 = 0x2a;
const PORTD: u16 = 0x2b;
const TIFR2: u16 = 0x37;
const GTCCR: u16 = 0x43;
const SMCR: u16 = 0x53;
const MCUSR: u16 = 0x54;
const RAMPZ: u16 = 0x5b;
const SPL: u16 = 0x5d;
const SPH: u16 = 0x5e;
const SREG: u16 = 0x5f;
const TIMSK2: u16 = 0x70;
const TCCR2A: u16 = 0xb0;
const TCCR2B: u16 = 0xb1;
const TCNT2: u16 = 0xb2;

// TIFR2 and TIMSK2 bits: overflow, compare A, compare B.
const TOV2: u8 = 0x01;
const OCF2A: u8 = 0x02;
const OCF2B: u8 = 0x04;
// GTCCR: the asynchronous prescaler's reset.
const PSRASY: u8 = 0x02;

/// The interrupt vectors of timer 2 (words: one a vector on the ATmega88).
const VECTOR_T2COMPA: u16 = 7;
const VECTOR_T2COMPB: u16 = 8;
const VECTOR_T2OVF: u16 = 9;

/// MAME's prescaler divisor of a stopped timer: its count never passes it.
const STOPPED: u16 = 0xffff;
/// Timer 2's divisors by clock select, and their logarithms.
const T2_PRESCALE: [u16; 8] = [STOPPED, 1, 8, 32, 64, 128, 256, 1024];
const T2_SHIFT: [u8; 8] = [0, 0, 3, 5, 6, 7, 8, 10];
/// An event far away: looked at again when it comes.
const FAR: i32 = 1 << 30;
/// [`Cpu`]'s attention bit: the CPU sleeps.
const SLEEPING: u8 = 0x80;

/// The ATmega88's ports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    B,
    C,
    D,
}

/// The chip's surroundings: what its ports read and drive. Unconnected pins read 0.
pub trait Bus {
    /// The pins of `port` (PINx).
    fn pins(&mut self, _port: Port) -> u8 {
        0
    }

    /// `port`'s output after PORTx or DDRx is written: `PORTx | !DDRx`.
    fn output(&mut self, _port: Port, _value: u8) {}
}

/// Timer/counter 2, brought up to date lazily: its counter, flags and controls live in the
/// I/O registers; MAME's prescaler count here.
#[derive(Clone, Debug)]
struct Timer2 {
    /// Cycles until the next event: the count that overflows the counter, or the count that
    /// clears an overflow flag nobody took. Steps count it down.
    event: i32,
    /// `event` at the last update: the cycles since are `synced - event`.
    synced: i32,
    /// MAME's prescaler count: a count comes when it passes the divisor.
    count: u16,
    prescale: u16,
    shift: u8,
    /// The waveform generation mode, 0 to 7.
    mode: u8,
}

// The flash is immutable. Decode once, keeping the raw word for LPM,
// two-word operands and skips. The extra byte holds Rr or K.
#[derive(Clone, Copy)]
enum Op {
    Nop,
    Movw,
    Muls,
    Fractional,
    Cpc,
    Sbc,
    Add,
    Cpse,
    Cp,
    Sub,
    Adc,
    And,
    Eor,
    Or,
    Mov,
    Cpi,
    Sbci,
    Subi,
    Ori,
    Andi,
    Ldd,
    Std,
    Load,
    Store,
    Unary,
    Adiw,
    Sbiw,
    Cbi,
    Sbic,
    Sbi,
    Sbis,
    Mul,
    In,
    Out,
    Rjmp,
    Rcall,
    Ldi,
    Brbs,
    Brbc,
    Bld,
    Bst,
    Sbrc,
    Sbrs,
}
#[derive(Clone, Copy)]
struct Decoded {
    op: u16,
    kind: Op,
    arg: u8,
}
fn decode(op: u16) -> Decoded {
    let kind = match op >> 8 {
        0x00 => Op::Nop,
        0x01 => Op::Movw,
        0x02 => Op::Muls,
        0x03 => Op::Fractional,
        0x04..=0x07 => Op::Cpc,
        0x08..=0x0b => Op::Sbc,
        0x0c..=0x0f => Op::Add,
        0x10..=0x13 => Op::Cpse,
        0x14..=0x17 => Op::Cp,
        0x18..=0x1b => Op::Sub,
        0x1c..=0x1f => Op::Adc,
        0x20..=0x23 => Op::And,
        0x24..=0x27 => Op::Eor,
        0x28..=0x2b => Op::Or,
        0x2c..=0x2f => Op::Mov,
        0x30..=0x3f => Op::Cpi,
        0x40..=0x4f => Op::Sbci,
        0x50..=0x5f => Op::Subi,
        0x60..=0x6f => Op::Ori,
        0x70..=0x7f => Op::Andi,
        0x80 | 0x81 | 0x84 | 0x85 | 0x88 | 0x89 | 0x8c | 0x8d | 0xa0 | 0xa1 | 0xa4 | 0xa5
        | 0xa8 | 0xa9 | 0xac | 0xad => Op::Ldd,
        0x82 | 0x83 | 0x86 | 0x87 | 0x8a | 0x8b | 0x8e | 0x8f | 0xa2 | 0xa3 | 0xa6 | 0xa7
        | 0xaa | 0xab | 0xae | 0xaf => Op::Std,
        0x90 | 0x91 => Op::Load,
        0x92 | 0x93 => Op::Store,
        0x94 | 0x95 => Op::Unary,
        0x96 => Op::Adiw,
        0x97 => Op::Sbiw,
        0x98 => Op::Cbi,
        0x99 => Op::Sbic,
        0x9a => Op::Sbi,
        0x9b => Op::Sbis,
        0x9c..=0x9f => Op::Mul,
        0xb0..=0xb7 => Op::In,
        0xb8..=0xbf => Op::Out,
        0xc0..=0xcf => Op::Rjmp,
        0xd0..=0xdf => Op::Rcall,
        0xe0..=0xef => Op::Ldi,
        0xf0..=0xf3 => Op::Brbs,
        0xf4..=0xf7 => Op::Brbc,
        0xf8 | 0xf9 => Op::Bld,
        0xfa | 0xfb => Op::Bst,
        0xfc | 0xfd => Op::Sbrc,
        _ => Op::Sbrs,
    };
    let arg = match kind {
        Op::Cpi | Op::Sbci | Op::Subi | Op::Ori | Op::Andi | Op::Ldi => k8(op),
        _ => rr5(op) as u8,
    };
    Decoded { op, kind, arg }
}

#[cfg(feature = "avr-jit")]
mod jit;
#[cfg(feature = "avr-jit-check")]
pub use jit::check_opcodes;

/// An ATmega88: its registers, data space, flash and timer 2. A clone is a snapshot.
#[derive(Clone)]
#[cfg_attr(feature = "avr-jit", repr(C, align(4)))]
pub struct Cpu {
    /// Registers, I/O and SRAM.
    mem: [u8; DATA_SIZE],
    #[cfg(feature = "avr-jit")]
    native: jit::Cache,
    flash: Arc<[Decoded; FLASH_WORDS]>,
    /// A word address. The PC and the stack pointer are kept in 32 bits: the host loads and
    /// stores them whole.
    pc: u32,
    sp: u32,
    sreg: u8,
    /// Bits 0–2: the interrupts pending and enabled (TIFR2 & TIMSK2); [`SLEEPING`]. Zero in
    /// the usual case: a step looks at it once.
    attention: u8,
    timer: Timer2,
    powered: bool,
}

impl std::fmt::Debug for Cpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cpu")
            .field("pc", &self.pc)
            .field("sp", &self.sp)
            .field("sreg", &self.sreg)
            .field("registers", &&self.mem[..32])
            .field("attention", &self.attention)
            .finish_non_exhaustive()
    }
}

/// The flash image of a program: little-endian words, `0xFFFF` past its end.
pub fn flash_image(bytes: &[u8]) -> Arc<[u16; FLASH_WORDS]> {
    let mut words = vec![0xffff; FLASH_WORDS];
    for (word, pair) in words.iter_mut().zip(bytes.chunks(2)) {
        *word = u16::from(pair[0]) | u16::from(pair.get(1).copied().unwrap_or(0xff)) << 8;
    }
    let words: Arc<[u16]> = Arc::from(words);
    Arc::<[u16; FLASH_WORDS]>::try_from(words)
        .unwrap_or_else(|_| unreachable!("the image has FLASH_WORDS words"))
}

/// The register Rd of a 5-bit field at bit 4.
#[inline(always)]
fn rd5(op: u16) -> usize {
    usize::from((op >> 4) & 0x1f)
}

/// The register Rr of a 5-bit field split at bits 9 and 0–3.
#[inline(always)]
fn rr5(op: u16) -> usize {
    usize::from(((op >> 5) & 0x10) | (op & 0x0f))
}

/// The register R16–R31 of a 4-bit field at bit 4.
#[inline(always)]
fn rd4(op: u16) -> usize {
    16 + usize::from((op >> 4) & 0x0f)
}

/// The 8-bit constant K split at bits 8–11 and 0–3.
#[inline(always)]
fn k8(op: u16) -> u8 {
    (((op >> 4) & 0xf0) | (op & 0x0f)) as u8
}

/// The displacement q of LDD and STD.
#[inline(always)]
fn q6(op: u16) -> u16 {
    ((op >> 8) & 0x20) | ((op >> 7) & 0x18) | (op & 0x07)
}

/// The skipped instruction is two words long (LDS, STS, JMP, CALL).
#[inline(always)]
fn is_long(op: u16) -> bool {
    (op & 0xfc0f) == 0x9000 || (op & 0xfe0c) == 0x940c
}

/// N, S (with V clear) and Z of a result.
#[inline(always)]
fn nsz(res: u8) -> u8 {
    RESULT[usize::from(res)]
}

// N, S and Z from the low byte, C from the carry or borrow in bit 8.
// Overflow flips S and sets V, both encoded by the same XOR below.
const RESULT: [u8; 512] = {
    let mut table = [0; 512];
    let mut i = 0;
    while i < 512 {
        let low = i as u8;
        table[i] = if low == 0 {
            Z
        } else if low >= 128 {
            N | S
        } else {
            0
        } | (i >> 8) as u8;
        i += 1;
    }
    table
};

impl Cpu {
    /// The chip switched on with the program `flash`, then reset; its SRAM cleared.
    pub fn new(flash: Arc<[u16; FLASH_WORDS]>) -> Cpu {
        let mut cpu = Cpu {
            mem: [0; DATA_SIZE],
            #[cfg(feature = "avr-jit")]
            native: jit::Cache::new(flash.clone()),
            flash: flash
                .iter()
                .copied()
                .map(decode)
                .collect::<Arc<[_]>>()
                .try_into()
                .unwrap_or_else(|_| unreachable!("one entry per flash word")),
            pc: 0,
            sp: 0,
            sreg: 0,
            attention: 0,
            timer: Timer2 {
                event: FAR,
                synced: FAR,
                count: 0,
                prescale: STOPPED,
                shift: 0,
                mode: 0,
            },
            powered: false,
        };
        cpu.reset();
        cpu
    }

    /// The RESET pin, as MAME resets the chip: the PC, the registers, SREG, the stack pointer
    /// and the I/O registers cleared (MCUSR says power-on, then external reset), the timer
    /// stopped; the SRAM kept. The ports are not told.
    pub fn reset(&mut self) {
        let mcusr = if self.powered {
            self.mem[usize::from(MCUSR)] | 0x02
        } else {
            0x01
        };
        self.powered = true;
        self.mem[..0x100].fill(0);
        self.mem[usize::from(MCUSR)] = mcusr;
        self.pc = 0;
        self.sp = 0;
        self.sreg = 0;
        self.attention = 0;
        self.timer = Timer2 {
            event: FAR,
            synced: FAR,
            count: 0,
            prescale: STOPPED,
            shift: 0,
            mode: 0,
        };
    }

    /// The program counter, a word address.
    pub fn pc(&self) -> u16 {
        self.pc as u16
    }

    pub fn set_pc(&mut self, pc: u16) {
        self.pc = u32::from(pc) & PC_MASK;
    }

    pub fn sp(&self) -> u16 {
        self.sp as u16
    }

    pub fn sreg(&self) -> u8 {
        self.sreg
    }

    /// Register `n` (0 to 31).
    pub fn register(&self, n: usize) -> u8 {
        self.mem[n & 31]
    }

    pub fn set_register(&mut self, n: usize, value: u8) {
        self.mem[n & 31] = value;
    }

    /// The SRAM byte at `address` (`$100`–`$4FF`), or a register's or an I/O register's
    /// storage below, without a read's side effects; 0 past the SRAM.
    pub fn peek(&self, address: u16) -> u8 {
        match address {
            SPL => self.sp as u8,
            SPH => (self.sp >> 8) as u8,
            SREG => self.sreg,
            _ => self.mem.get(usize::from(address)).copied().unwrap_or(0),
        }
    }

    /// Writes the SRAM byte at `address` (`$100`–`$4FF`), without a write's side effects.
    pub fn poke(&mut self, address: u16, value: u8) {
        if let Some(byte) = self.mem.get_mut(usize::from(address))
            && address >= 0x100
        {
            *byte = value;
        }
    }

    /// The CPU sleeps, waiting for an interrupt.
    pub fn sleeping(&self) -> bool {
        self.attention & SLEEPING != 0
    }

    /// Runs one instruction, after an interrupt's entry if one is due, or lets time go by while
    /// the CPU sleeps; returns the clock cycles it took. Always inlined: in the machine's loop,
    /// the step saves and restores no host registers; each call site is a copy of the core, so
    /// a machine calls it from its loop only.
    #[inline(always)]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let mut cycles = 0;
        if self.attention != 0 {
            cycles = self.attend(bus);
        }
        if cycles == 0 {
            cycles = self.execute(bus);
        }
        self.timer.event -= cycles as i32;
        if self.timer.event <= 0 {
            self.timer_due();
        }
        cycles
    }

    // ---- Interrupts ----

    /// An interrupt pending, or the CPU asleep: the interrupt taken if it may be, then the
    /// idle time if the CPU still sleeps (up to the timer's next event, when an interrupt may
    /// come), or 0 for the instruction to run.
    fn attend<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.attention & 7 != 0 && self.sreg & I != 0 {
            self.interrupt(bus);
        }
        if self.attention & SLEEPING != 0 {
            self.timer.event.clamp(1, IDLE_SLICE as i32) as u32
        } else {
            0
        }
    }

    /// Takes the pending interrupt with the lowest vector, if it is still pending: its flag
    /// cleared, the PC pushed, the interrupts disabled.
    #[cold]
    fn interrupt<B: Bus>(&mut self, bus: &mut B) {
        self.sync_timer();
        self.update_pending();
        let pending = self.attention;
        let (flag, vector) = if pending & OCF2A != 0 {
            (OCF2A, VECTOR_T2COMPA)
        } else if pending & OCF2B != 0 {
            (OCF2B, VECTOR_T2COMPB)
        } else if pending & TOV2 != 0 {
            (TOV2, VECTOR_T2OVF)
        } else {
            return;
        };
        self.mem[usize::from(TIFR2)] &= !flag;
        self.update_pending();
        self.schedule_timer();
        self.sreg &= !I;
        let pc = self.pc;
        self.push(bus, pc as u8);
        self.push(bus, (pc >> 8) as u8);
        self.pc = u32::from(vector);
        self.attention &= !SLEEPING;
    }

    fn update_pending(&mut self) {
        let pending = self.mem[usize::from(TIFR2)] & self.mem[usize::from(TIMSK2)] & 7;
        self.attention = (self.attention & SLEEPING) | pending;
    }

    // ---- Timer 2 ----

    /// The timer's event has come: brought up to date, its next event set.
    #[cold]
    fn timer_due(&mut self) {
        self.sync_timer();
        self.update_pending();
        self.schedule_timer();
    }

    /// Brings the timer up to date: the counts since the last update, as MAME makes them one
    /// cycle at a time (a count when the prescaler's count passes its divisor).
    fn sync_timer(&mut self) {
        let t = &mut self.timer;
        let elapsed = t.synced.wrapping_sub(t.event) as u32;
        t.synced = t.event;
        if elapsed == 0 || t.prescale == STOPPED {
            return;
        }
        let p = u32::from(t.prescale);
        let c = u32::from(t.count);
        let first = p + 1 - c;
        if elapsed < first {
            t.count = (c + elapsed) as u16;
            return;
        }
        let counts = 1 + ((elapsed - first) >> t.shift);
        t.count = (c + elapsed - counts * p) as u16;
        let mode = t.mode;
        self.count_timer(counts, mode);
    }

    /// `counts` counts of the timer in `mode`.
    fn count_timer(&mut self, counts: u32, mode: u8) {
        let tcnt = u32::from(self.mem[usize::from(TCNT2)]);
        let after = (tcnt + counts) as u8;
        self.mem[usize::from(TCNT2)] = after;
        if mode != 0 {
            return;
        }
        // Normal mode: a count from $FF sets the overflow flag, any other clears it (MAME);
        // an overflow before the last count stays if its interrupt was taken then.
        let overflowed = 0xff - tcnt < counts;
        let taken = self.mem[usize::from(TIMSK2)] & TOV2 != 0 && self.sreg & I != 0;
        let tifr = &mut self.mem[usize::from(TIFR2)];
        if after == 0 || (overflowed && taken) {
            *tifr |= TOV2;
        } else {
            *tifr &= !TOV2;
        }
    }

    /// Sets the timer's next event: the count that overflows it, or the next count if its
    /// overflow flag is set (that count clears it).
    fn schedule_timer(&mut self) {
        let t = &mut self.timer;
        t.event = if t.prescale == STOPPED || t.mode != 0 {
            FAR
        } else {
            let p = i32::from(t.prescale);
            let first = p + 1 - i32::from(t.count);
            let counts = if self.mem[usize::from(TIFR2)] & TOV2 != 0 {
                1
            } else {
                0x100 - i32::from(self.mem[usize::from(TCNT2)])
            };
            first + (counts - 1) * p
        };
        t.synced = t.event;
    }

    /// TCCR2A or TCCR2B written: the mode and the prescaler (MAME's `update_timer_clock_source`).
    fn timer_control(&mut self) {
        let a = self.mem[usize::from(TCCR2A)];
        let b = self.mem[usize::from(TCCR2B)];
        let t = &mut self.timer;
        t.mode = (a & 3) | ((b >> 1) & 4);
        let select = usize::from(b & 7);
        let old = t.prescale;
        t.prescale = T2_PRESCALE[select];
        t.shift = T2_SHIFT[select];
        if old == STOPPED || t.count > t.prescale {
            t.count = t.prescale;
        }
    }

    // ---- The data space ----

    /// Reads the data space.
    #[inline(always)]
    fn read<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        let a = usize::from(address);
        if a >= 0x100 {
            if a < DATA_SIZE { self.mem[a] } else { 0 }
        } else if a >= 0x20 {
            self.read_io(bus, address)
        } else {
            self.mem[a]
        }
    }

    /// Writes the data space.
    #[inline(always)]
    fn write<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        let a = usize::from(address);
        if a >= 0x100 {
            if a < DATA_SIZE {
                self.mem[a] = value;
            }
        } else if a >= 0x20 {
            self.write_io(bus, address, value);
        } else {
            self.mem[a] = value;
        }
    }

    /// Reads an I/O register (`$20`–`$FF`).
    fn read_io<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        match address {
            PINB => bus.pins(Port::B),
            PINC => bus.pins(Port::C),
            PIND => bus.pins(Port::D),
            // The pins of the ports MAME's map has and the ATmega88 lacks.
            0x20 | 0x2c | 0x2f | 0x32 => 0,
            TIFR2 | TCNT2 => {
                self.sync_timer();
                self.mem[usize::from(address & 0xff)]
            }
            SPL => self.sp as u8,
            SPH => (self.sp >> 8) as u8,
            SREG => self.sreg,
            _ => self.mem[usize::from(address & 0xff)],
        }
    }

    /// Writes an I/O register (`$20`–`$FF`).
    fn write_io<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        let a = usize::from(address & 0xff);
        match address {
            DDRB | PORTB => {
                self.mem[a] = value;
                bus.output(
                    Port::B,
                    self.mem[usize::from(PORTB)] | !self.mem[usize::from(DDRB)],
                );
            }
            DDRC | PORTC => {
                self.mem[a] = value;
                bus.output(
                    Port::C,
                    self.mem[usize::from(PORTC)] | !self.mem[usize::from(DDRC)],
                );
            }
            DDRD | PORTD => {
                self.mem[a] = value;
                bus.output(
                    Port::D,
                    self.mem[usize::from(PORTD)] | !self.mem[usize::from(DDRD)],
                );
            }
            TIFR2 => {
                // MAME clears every flag set, whatever is written.
                self.sync_timer();
                self.mem[a] &= !(TOV2 | OCF2A | OCF2B);
                self.update_pending();
                self.schedule_timer();
            }
            GTCCR => {
                // Not kept (MAME): only the prescaler's reset does something.
                if value & PSRASY != 0 {
                    self.sync_timer();
                    self.timer.count = 0;
                    self.schedule_timer();
                }
            }
            SPL => self.sp = (self.sp & 0xff00) | u32::from(value),
            SPH => self.sp = (self.sp & 0x00ff) | u32::from(value) << 8,
            SREG => self.sreg = value,
            TIMSK2 => {
                self.sync_timer();
                self.mem[a] = value;
                self.update_pending();
            }
            TCCR2A | TCCR2B => {
                self.sync_timer();
                self.mem[a] = value;
                self.timer_control();
                self.schedule_timer();
            }
            TCNT2 => {
                self.sync_timer();
                self.mem[a] = value;
                self.schedule_timer();
            }
            _ => self.mem[a] = value,
        }
    }

    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        let sp = self.sp;
        self.write(bus, sp as u16, value);
        self.sp = sp.wrapping_sub(1) & 0xffff;
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.sp = (self.sp + 1) & 0xffff;
        let sp = self.sp as u16;
        self.read(bus, sp)
    }

    /// Pushes a return address (a word address), low byte first.
    #[inline(always)]
    fn push_pc<B: Bus>(&mut self, bus: &mut B, pc: u32) {
        self.push(bus, pc as u8);
        self.push(bus, (pc >> 8) as u8);
    }

    #[inline(always)]
    fn pop_pc<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let high = self.pop(bus);
        let low = self.pop(bus);
        (u32::from(high) << 8 | u32::from(low)) & PC_MASK
    }

    /// The word at the PC; the PC moves on.
    #[inline(always)]
    fn fetch(&mut self) -> u16 {
        let word = self.flash[self.pc as usize & (FLASH_WORDS - 1)].op;
        self.pc = (self.pc + 1) & PC_MASK;
        word
    }

    /// A byte of flash (LPM), its address mirrored in the 8 KB.
    #[inline(always)]
    fn flash_byte(&self, address: u32) -> u8 {
        let word = self.flash[(address as usize >> 1) & (FLASH_WORDS - 1)].op;
        (word >> ((address & 1) * 8)) as u8
    }

    #[inline(always)]
    fn pair(&self, low: usize) -> u16 {
        u16::from(self.mem[low & 31]) | u16::from(self.mem[(low + 1) & 31]) << 8
    }

    #[inline(always)]
    fn set_pair(&mut self, low: usize, value: u16) {
        self.mem[low & 31] = value as u8;
        self.mem[(low + 1) & 31] = (value >> 8) as u8;
    }

    /// Skips the next instruction: the cycles it takes (1, or 2 over a two-word one).
    #[inline(always)]
    fn skip(&mut self) -> u32 {
        let next = self.flash[self.pc as usize & (FLASH_WORDS - 1)].op;
        let words = if is_long(next) { 2 } else { 1 };
        self.pc = (self.pc + words) & PC_MASK;
        words
    }

    // ---- Flags ----

    #[inline(always)]
    fn set_flags(&mut self, mask: u8, flags: u8) {
        self.sreg = (self.sreg & !mask) | flags;
    }

    /// H, V, N, S, Z, C of an addition of `rd` and `rr` (and the carry): `sum`, its 9 bits.
    #[inline(always)]
    fn add_flags(&mut self, rd: u8, rr: u8, sum: u32) {
        let (rd, rr) = (u32::from(rd), u32::from(rr));
        // Bit 4: the carry from bit 3; bit 7: the overflow.
        let carries = rd ^ rr ^ sum;
        let overflow = !(rd ^ rr) & (rd ^ sum);
        let mut f = RESULT[(sum & 511) as usize] ^ (((overflow >> 7) & 1) as u8 * (S | V));
        f |= (carries as u8).wrapping_shl(1) & H;
        self.set_flags(H | V | N | S | Z | C, f);
    }

    /// H, V, N, S, Z, C of a subtraction of `rr` (and the carry) from `rd`: `diff`, wrapped in
    /// 32 bits (bit 8 the borrow). With `keep_z`, Z stays set only if it was (SBC, SBCI, CPC).
    #[inline(always)]
    fn sub_flags(&mut self, rd: u8, rr: u8, diff: u32, keep_z: bool) {
        let (rd, rr) = (u32::from(rd), u32::from(rr));
        // Bit 4: the borrow from bit 3; bit 8: the borrow out; bit 7: the overflow.
        let borrows = rd ^ rr ^ diff;
        let overflow = (rd ^ rr) & (rd ^ diff);
        let mut f = RESULT[(diff & 511) as usize] ^ (((overflow >> 7) & 1) as u8 * (S | V));
        f |= (borrows as u8).wrapping_shl(1) & H;
        if keep_z {
            f &= self.sreg | !Z;
        }
        self.set_flags(H | V | N | S | Z | C, f);
    }

    /// The flags of AND, OR, EOR: V clear, N, S, Z.
    #[inline(always)]
    fn logic_flags(&mut self, res: u8) {
        self.set_flags(V | N | S | Z, nsz(res));
    }

    /// The flags of ASR, LSR, ROR: C from the operand's bit 0, N from the result's bit 7.
    #[inline(always)]
    fn shift_flags(&mut self, rd: u8, res: u8) {
        let c = rd & 1;
        let n = res >> 7;
        let v = n ^ c;
        let mut f = c | n << 2 | v << 3 | (n ^ v) << 4;
        if res == 0 {
            f |= Z;
        }
        self.set_flags(V | N | S | Z | C, f);
    }

    /// The flags of the multiplications: C from bit 15 of `carry_from`, Z from the result.
    #[inline(always)]
    fn mul_flags(&mut self, product: u16, carry_from: u16) {
        let mut f = (carry_from >> 15) as u8;
        if product == 0 {
            f |= Z;
        }
        self.set_flags(Z | C, f);
    }

    // ---- Instructions ----

    /// Runs the instruction at the PC: its cycles. Dispatch on the decoded operation.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let Decoded { op, kind, arg } = self.flash[self.pc as usize & (FLASH_WORDS - 1)];
        self.pc = (self.pc + 1) & PC_MASK;
        match kind {
            // NOP
            Op::Nop => 1,
            // MOVW
            Op::Movw => {
                let d = usize::from((op >> 4) & 0x0f) * 2;
                let r = usize::from(op & 0x0f) * 2;
                let value = self.pair(r);
                self.set_pair(d, value);
                1
            }
            // MULS (R16–R31)
            Op::Muls => {
                let rd = self.mem[rd4(op)] as i8;
                let rr = self.mem[16 + usize::from(op & 0x0f)] as i8;
                let product = (i16::from(rd) * i16::from(rr)) as u16;
                self.set_pair(0, product);
                self.mul_flags(product, product);
                2
            }
            // MULSU, FMUL, FMULS, FMULSU (R16–R23)
            Op::Fractional => {
                let a = self.mem[16 + usize::from((op >> 4) & 7)];
                let b = self.mem[16 + usize::from(op & 7)];
                let kind = ((op >> 6) & 2) | ((op >> 3) & 1);
                let raw = match kind {
                    1 => i32::from(a) * i32::from(b),
                    2 => i32::from(a as i8) * i32::from(b as i8),
                    _ => i32::from(a as i8) * i32::from(b),
                } as u16;
                let product = if kind != 0 { raw << 1 } else { raw };
                self.set_pair(0, product);
                self.mul_flags(product, raw);
                2
            }
            // CPC
            Op::Cpc => {
                let (rd, rr) = (self.mem[rd5(op)], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, self.sreg & C);
                self.sub_flags(rd, rr, diff, true);
                1
            }
            // SBC
            Op::Sbc => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, self.sreg & C);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, rr, diff, true);
                1
            }
            // ADD
            Op::Add => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let sum = u32::from(rd) + u32::from(rr);
                self.mem[d] = sum as u8;
                self.add_flags(rd, rr, sum);
                1
            }
            // CPSE
            Op::Cpse => {
                if self.mem[rd5(op)] == self.mem[usize::from(arg & 31)] {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // CP
            Op::Cp => {
                let (rd, rr) = (self.mem[rd5(op)], self.mem[usize::from(arg & 31)]);
                self.sub_flags(rd, rr, sub(rd, rr, 0), false);
                1
            }
            // SUB
            Op::Sub => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let diff = sub(rd, rr, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, rr, diff, false);
                1
            }
            // ADC
            Op::Adc => {
                let d = rd5(op);
                let (rd, rr) = (self.mem[d], self.mem[usize::from(arg & 31)]);
                let sum = u32::from(rd) + u32::from(rr) + u32::from(self.sreg & C);
                self.mem[d] = sum as u8;
                self.add_flags(rd, rr, sum);
                1
            }
            // AND
            Op::And => {
                let d = rd5(op);
                let res = self.mem[d] & self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // EOR
            Op::Eor => {
                let d = rd5(op);
                let res = self.mem[d] ^ self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // OR
            Op::Or => {
                let d = rd5(op);
                let res = self.mem[d] | self.mem[usize::from(arg & 31)];
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // MOV
            Op::Mov => {
                self.mem[rd5(op)] = self.mem[usize::from(arg & 31)];
                1
            }
            // CPI
            Op::Cpi => {
                let (rd, k) = (self.mem[rd4(op)], arg);
                self.sub_flags(rd, k, sub(rd, k, 0), false);
                1
            }
            // SBCI
            Op::Sbci => {
                let d = rd4(op);
                let (rd, k) = (self.mem[d], arg);
                let diff = sub(rd, k, self.sreg & C);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, k, diff, true);
                1
            }
            // SUBI
            Op::Subi => {
                let d = rd4(op);
                let (rd, k) = (self.mem[d], arg);
                let diff = sub(rd, k, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(rd, k, diff, false);
                1
            }
            // ORI
            Op::Ori => {
                let d = rd4(op);
                let res = self.mem[d] | arg;
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // ANDI
            Op::Andi => {
                let d = rd4(op);
                let res = self.mem[d] & arg;
                self.mem[d] = res;
                self.logic_flags(res);
                1
            }
            // LDD Rd,Z+q and LDD Rd,Y+q (LD Rd,Z and LD Rd,Y with q = 0)
            Op::Ldd => {
                let address = self.displaced(op);
                self.mem[rd5(op)] = self.read(bus, address);
                2
            }
            // STD Z+q,Rr and STD Y+q,Rr
            Op::Std => {
                let address = self.displaced(op);
                let value = self.mem[rd5(op)];
                self.write(bus, address, value);
                2
            }
            Op::Load => self.load(bus, op),
            Op::Store => self.store(bus, op),
            Op::Unary => self.op_94(bus, op),
            // ADIW
            Op::Adiw => {
                let low = 24 + usize::from((op >> 4) & 3) * 2;
                let value = self.pair(low);
                let res = value.wrapping_add(((op >> 2) & 0x30) | (op & 0x0f));
                let (r15, h7) = ((res >> 15) as u8, (value >> 15) as u8);
                let v = !h7 & r15 & 1;
                let c = h7 & !r15 & 1;
                self.set_pair(low, res);
                self.word_flags(res, c | v << 3 | r15 << 2 | (r15 ^ v) << 4);
                2
            }
            // SBIW
            Op::Sbiw => {
                let low = 24 + usize::from((op >> 4) & 3) * 2;
                let value = self.pair(low);
                let res = value.wrapping_sub(((op >> 2) & 0x30) | (op & 0x0f));
                let (r15, h7) = ((res >> 15) as u8, (value >> 15) as u8);
                let v = h7 & !r15 & 1;
                let c = r15 & !h7 & 1;
                self.set_pair(low, res);
                self.word_flags(res, c | v << 3 | r15 << 2 | (r15 ^ v) << 4);
                2
            }
            // CBI
            Op::Cbi => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                let value = self.read_io(bus, address) & !(1 << (op & 7));
                self.write_io(bus, address, value);
                2
            }
            // SBIC
            Op::Sbic => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                if self.read_io(bus, address) & (1 << (op & 7)) == 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // SBI
            Op::Sbi => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                let value = self.read_io(bus, address) | 1 << (op & 7);
                self.write_io(bus, address, value);
                2
            }
            // SBIS
            Op::Sbis => {
                let address = 0x20 + ((op >> 3) & 0x1f);
                if self.read_io(bus, address) & (1 << (op & 7)) != 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // MUL
            Op::Mul => {
                let product =
                    u16::from(self.mem[rd5(op)]) * u16::from(self.mem[usize::from(arg & 31)]);
                self.set_pair(0, product);
                self.mul_flags(product, product);
                2
            }
            // IN
            Op::In => {
                let address = 0x20 + (((op >> 5) & 0x30) | (op & 0x0f));
                self.mem[rd5(op)] = self.read_io(bus, address);
                1
            }
            // OUT
            Op::Out => {
                let address = 0x20 + (((op >> 5) & 0x30) | (op & 0x0f));
                let value = self.mem[rd5(op)];
                self.write_io(bus, address, value);
                1
            }
            // RJMP
            Op::Rjmp => {
                self.pc = self.pc.wrapping_add(sext12(op)) & PC_MASK;
                2
            }
            // RCALL
            Op::Rcall => {
                let pc = self.pc;
                self.push_pc(bus, pc);
                self.pc = pc.wrapping_add(sext12(op)) & PC_MASK;
                3
            }
            // LDI
            Op::Ldi => {
                self.mem[rd4(op)] = arg;
                1
            }
            // BRBS
            Op::Brbs => {
                if self.sreg & (1 << (op & 7)) != 0 {
                    self.branch(op)
                } else {
                    1
                }
            }
            // BRBC
            Op::Brbc => {
                if self.sreg & (1 << (op & 7)) == 0 {
                    self.branch(op)
                } else {
                    1
                }
            }
            // BLD
            Op::Bld => {
                let d = rd5(op);
                let bit = 1u8 << (op & 7);
                if self.sreg & T != 0 {
                    self.mem[d] |= bit;
                } else {
                    self.mem[d] &= !bit;
                }
                1
            }
            // BST
            Op::Bst => {
                let set = self.mem[rd5(op)] >> (op & 7) & 1;
                self.set_flags(T, set << 6);
                1
            }
            // SBRC
            Op::Sbrc => {
                if self.mem[rd5(op)] & (1 << (op & 7)) == 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
            // SBRS
            Op::Sbrs => {
                if self.mem[rd5(op)] & (1 << (op & 7)) != 0 {
                    1 + self.skip()
                } else {
                    1
                }
            }
        }
    }

    /// The address of LDD and STD: Y or Z (bit 3) plus the displacement.
    #[inline(always)]
    fn displaced(&self, op: u16) -> u16 {
        let base = 30 - usize::from((op >> 2) & 2);
        self.pair(base).wrapping_add(q6(op))
    }

    /// A branch taken: its offset added, two cycles.
    #[inline(always)]
    fn branch(&mut self, op: u16) -> u32 {
        let k = ((op >> 3) & 0x7f) as u8;
        let k = ((k << 1) as i8 >> 1) as u32;
        self.pc = self.pc.wrapping_add(k) & PC_MASK;
        2
    }

    /// ADIW's and SBIW's flags, Z from the word.
    #[inline(always)]
    fn word_flags(&mut self, res: u16, f: u8) {
        let z = if res == 0 { Z } else { 0 };
        self.set_flags(V | N | S | Z | C, f | z);
    }

    /// `$90xx`–`$91xx`: LDS, LD through X, Y or Z, LPM, ELPM, POP.
    #[inline(always)]
    fn load<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let d = rd5(op);
        match op & 0x0f {
            // LDS
            0x0 => {
                let address = self.fetch();
                self.mem[d] = self.read(bus, address);
                2
            }
            // LD Rd,Z+ and LD Rd,Y+, LD Rd,X+
            0x1 | 0x9 | 0xd => {
                let base = pointer(op);
                let address = self.pair(base);
                self.mem[d] = self.read(bus, address);
                self.set_pair(base, address.wrapping_add(1));
                2
            }
            // LD Rd,-Z, LD Rd,-Y, LD Rd,-X
            0x2 | 0xa | 0xe => {
                let base = pointer(op);
                let address = self.pair(base).wrapping_sub(1);
                self.mem[d] = self.read(bus, address);
                self.set_pair(base, address);
                2
            }
            // LD Rd,X
            0xc => {
                let address = self.pair(26);
                self.mem[d] = self.read(bus, address);
                2
            }
            // LPM Rd,Z and LPM Rd,Z+
            0x4 | 0x5 => {
                let z = self.pair(30);
                self.mem[d] = self.flash_byte(u32::from(z));
                if op & 1 != 0 {
                    self.set_pair(30, z.wrapping_add(1));
                }
                3
            }
            // ELPM Rd,Z and ELPM Rd,Z+ (RAMPZ:Z)
            0x6 | 0x7 => {
                let rampz = self.mem[usize::from(RAMPZ)];
                let address = u32::from(rampz) << 16 | u32::from(self.pair(30));
                self.mem[d] = self.flash_byte(address);
                if op & 1 != 0 {
                    let next = address.wrapping_add(1);
                    self.set_pair(30, next as u16);
                    self.mem[usize::from(RAMPZ)] = (next >> 16) as u8;
                }
                3
            }
            // POP
            0xf => {
                self.mem[d] = self.pop(bus);
                2
            }
            _ => 1,
        }
    }

    /// `$92xx`–`$93xx`: STS, ST through X, Y or Z, PUSH.
    #[inline(always)]
    fn store<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let value = self.mem[rd5(op)];
        match op & 0x0f {
            // STS
            0x0 => {
                let address = self.fetch();
                self.write(bus, address, value);
                2
            }
            // ST Z+,Rr, ST Y+,Rr, ST X+,Rr
            0x1 | 0x9 | 0xd => {
                let base = pointer(op);
                let address = self.pair(base);
                self.write(bus, address, value);
                self.set_pair(base, address.wrapping_add(1));
                2
            }
            // ST -Z,Rr, ST -Y,Rr, ST -X,Rr
            0x2 | 0xa | 0xe => {
                let base = pointer(op);
                let address = self.pair(base).wrapping_sub(1);
                self.write(bus, address, value);
                self.set_pair(base, address);
                2
            }
            // ST X,Rr: one cycle in MAME
            0xc => {
                let address = self.pair(26);
                self.write(bus, address, value);
                1
            }
            // PUSH
            0xf => {
                self.push(bus, value);
                2
            }
            _ => 1,
        }
    }

    /// `$94xx`–`$95xx`: one-operand instructions, the flag settings, jumps and returns.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn op_94<B: Bus>(&mut self, bus: &mut B, op: u16) -> u32 {
        let d = rd5(op);
        let rd = self.mem[d];
        match op & 0x0f {
            // COM
            0x0 => {
                let res = !rd;
                self.mem[d] = res;
                self.set_flags(V | N | S | Z | C, nsz(res) | C);
                1
            }
            // NEG
            0x1 => {
                let diff = sub(0, rd, 0);
                self.mem[d] = diff as u8;
                self.sub_flags(0, rd, diff, false);
                1
            }
            // SWAP
            0x2 => {
                self.mem[d] = rd.rotate_left(4);
                1
            }
            // INC
            0x3 => {
                let res = rd.wrapping_add(1);
                self.mem[d] = res;
                let f = if res == 0x80 { N | V } else { nsz(res) };
                self.set_flags(V | N | S | Z, f);
                1
            }
            // ASR
            0x5 => {
                let res = (rd & 0x80) | (rd >> 1);
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            // LSR
            0x6 => {
                let res = rd >> 1;
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            // ROR
            0x7 => {
                let res = (rd >> 1) | (self.sreg & C) << 7;
                self.mem[d] = res;
                self.shift_flags(rd, res);
                1
            }
            0x8 => {
                if op & 0x0100 == 0 {
                    // BSET, BCLR: SEC … SEI, CLC … CLI
                    let bit = 1u8 << ((op >> 4) & 7);
                    if op & 0x80 == 0 {
                        self.sreg |= bit;
                    } else {
                        self.sreg &= !bit;
                    }
                    return 1;
                }
                match op {
                    // RET
                    0x9508 => {
                        self.pc = self.pop_pc(bus);
                        4
                    }
                    // RETI
                    0x9518 => {
                        self.pc = self.pop_pc(bus);
                        self.sreg |= I;
                        4
                    }
                    // SLEEP
                    0x9588 => {
                        if self.mem[usize::from(SMCR)] & 1 != 0 {
                            self.attention |= SLEEPING;
                        }
                        1
                    }
                    // LPM (R0)
                    0x95c8 => {
                        let z = self.pair(30);
                        self.mem[0] = self.flash_byte(u32::from(z));
                        3
                    }
                    // WDR, BREAK, ELPM, SPM, the others
                    _ => 1,
                }
            }
            0x9 => match op {
                // IJMP
                0x9409 => {
                    self.pc = u32::from(self.pair(30)) & PC_MASK;
                    2
                }
                // ICALL
                0x9509 => {
                    let pc = self.pc;
                    self.push_pc(bus, pc);
                    self.pc = u32::from(self.pair(30)) & PC_MASK;
                    3
                }
                // EIJMP, EICALL: not on this chip
                _ => 1,
            },
            // DEC
            0xa => {
                let res = rd.wrapping_sub(1);
                self.mem[d] = res;
                let f = if res == 0x7f { V | S } else { nsz(res) };
                self.set_flags(V | N | S | Z, f);
                1
            }
            // JMP
            0xc | 0xd => {
                self.pc = u32::from(self.fetch()) & PC_MASK;
                3
            }
            // CALL
            0xe | 0xf => {
                let target = self.fetch();
                let pc = self.pc;
                self.push_pc(bus, pc);
                self.pc = u32::from(target) & PC_MASK;
                4
            }
            _ => 1,
        }
    }
}

/// `rd - rr - carry`, wrapped in 32 bits: bit 8 is the borrow.
#[inline(always)]
fn sub(rd: u8, rr: u8, carry: u8) -> u32 {
    u32::from(rd)
        .wrapping_sub(u32::from(rr))
        .wrapping_sub(u32::from(carry))
}

/// A 12-bit relative jump, sign-extended.
#[inline(always)]
fn sext12(op: u16) -> u32 {
    (((op << 4) as i16) >> 4) as u32
}

/// The pointer register of an indirect load or store: 30 (Z), 28 (Y) or 26 (X).
#[inline(always)]
fn pointer(op: u16) -> usize {
    match op & 0x0c {
        0x00 => 30,
        0x08 => 28,
        _ => 26,
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    /// A machine around the chip: pins that read what the test sets, and the outputs written.
    #[derive(Debug, Default)]
    struct TestBus {
        pins: [u8; 3],
        outputs: Vec<(Port, u8)>,
    }

    fn slot(port: Port) -> usize {
        match port {
            Port::B => 0,
            Port::C => 1,
            Port::D => 2,
        }
    }

    impl Bus for TestBus {
        fn pins(&mut self, port: Port) -> u8 {
            self.pins[slot(port)]
        }

        fn output(&mut self, port: Port, value: u8) {
            self.outputs.push((port, value));
        }
    }

    /// A chip with `code` at word 0; the stack at the top of SRAM.
    fn cpu_with(code: &[u16]) -> Cpu {
        let mut bytes = Vec::new();
        for w in code {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        let mut cpu = Cpu::new(flash_image(&bytes));
        cpu.sp = 0x4ff;
        cpu
    }

    #[test]
    fn arithmetic_table_matches_signed_and_unsigned_results() {
        let mut cpu = cpu_with(&[]);
        for x in 0..=u8::MAX {
            for y in 0..=u8::MAX {
                for carry in [0, 1] {
                    let signed = |b: u8| i16::from(b as i8);
                    for subtract in [false, true] {
                        let combine = |a: i16, b: i16| {
                            if subtract {
                                a - b - carry
                            } else {
                                a + b + carry
                            }
                        };
                        let wide = combine(i16::from(x), i16::from(y));
                        let half = combine(i16::from(x & 15), i16::from(y & 15));
                        let v = i8::try_from(combine(signed(x), signed(y))).is_err();
                        let n = (wide as i8) < 0;
                        let mut expected = I | T;
                        if v {
                            expected |= V;
                        }
                        if n {
                            expected |= N;
                        }
                        if n != v {
                            expected |= S;
                        }
                        if wide as u8 == 0 {
                            expected |= Z;
                        }
                        if !(0..16).contains(&half) {
                            expected |= H;
                        }
                        if u8::try_from(wide).is_err() {
                            expected |= C;
                        }
                        cpu.sreg = I | T;
                        if subtract {
                            cpu.sub_flags(x, y, wide as u32, true);
                            assert_eq!(cpu.sreg, expected & !Z);
                            cpu.sub_flags(x, y, wide as u32, false);
                        } else {
                            cpu.add_flags(x, y, wide as u32);
                        }
                        assert_eq!(cpu.sreg, expected);
                    }
                }
            }
        }
    }

    /// Runs `count` steps: their cycles.
    fn run(cpu: &mut Cpu, bus: &mut TestBus, count: usize) -> Vec<u32> {
        (0..count).map(|_| cpu.step(bus)).collect()
    }

    // Encoders: two registers, a register and a constant (R16–R31), one register, IN/OUT,
    // LDS/STS.
    fn two(base: u16, d: u16, r: u16) -> u16 {
        base | (r & 0x10) << 5 | d << 4 | (r & 0x0f)
    }
    fn imm(base: u16, d: u16, k: u8) -> u16 {
        base | (u16::from(k) & 0xf0) << 4 | (d - 16) << 4 | u16::from(k) & 0x0f
    }
    fn ldi(d: u16, k: u8) -> u16 {
        imm(0xe000, d, k)
    }
    fn one(base: u16, d: u16) -> u16 {
        base | d << 4
    }
    fn io(base: u16, d: u16, a: u16) -> u16 {
        base | (a & 0x30) << 5 | d << 4 | (a & 0x0f)
    }
    fn sts(address: u16, r: u16) -> [u16; 2] {
        [0x9200 | r << 4, address]
    }
    fn lds(d: u16, address: u16) -> [u16; 2] {
        [0x9000 | d << 4, address]
    }

    const NOP: u16 = 0x0000;
    const SEZ: u16 = 0x9418;
    const SEI: u16 = 0x9478;
    const CLI: u16 = 0x94f8;
    const CLT: u16 = 0x94e8;
    const SET: u16 = 0x9468;
    const RET: u16 = 0x9508;
    const RETI: u16 = 0x9518;
    const SLEEP: u16 = 0x9588;
    const ADD: u16 = 0x0c00;
    const ADC: u16 = 0x1c00;
    const SUB: u16 = 0x1800;
    const SBC: u16 = 0x0800;
    const CP: u16 = 0x1400;
    const CPC: u16 = 0x0400;
    const AND: u16 = 0x2000;
    const EOR: u16 = 0x2400;
    const OR: u16 = 0x2800;
    const MOV: u16 = 0x2c00;
    const CPSE: u16 = 0x1000;
    const MUL: u16 = 0x9c00;
    const SUBI: u16 = 0x5000;
    const SBCI: u16 = 0x4000;
    const CPI: u16 = 0x3000;
    const ANDI: u16 = 0x7000;
    const ORI: u16 = 0x6000;
    const COM: u16 = 0x9400;
    const NEG: u16 = 0x9401;
    const SWAP: u16 = 0x9402;
    const INC: u16 = 0x9403;
    const ASR: u16 = 0x9405;
    const LSR: u16 = 0x9406;
    const ROR: u16 = 0x9407;
    const DEC: u16 = 0x940a;
    const PUSH: u16 = 0x920f;
    const POP: u16 = 0x900f;
    const IN: u16 = 0xb000;
    const OUT: u16 = 0xb800;

    /// Runs `op` on `rd` and `rr` (R16 and R17) with SREG `sreg`: R16 and SREG after.
    fn alu(op: u16, rd: u8, rr: u8, sreg: u8) -> (u8, u8) {
        let mut cpu = cpu_with(&[op]);
        cpu.mem[16] = rd;
        cpu.mem[17] = rr;
        cpu.sreg = sreg;
        let mut bus = TestBus::default();
        assert_eq!(cpu.step(&mut bus), 1);
        (cpu.mem[16], cpu.sreg)
    }

    #[test]
    fn addition_sets_every_flag() {
        let add = two(ADD, 16, 17);
        assert_eq!(alu(add, 0x7f, 0x01, 0), (0x80, H | V | N));
        assert_eq!(alu(add, 0xff, 0x01, 0), (0x00, H | Z | C));
        assert_eq!(alu(add, 0x80, 0x80, 0), (0x00, V | S | Z | C));
        assert_eq!(alu(add, 0x10, 0x20, I | T), (0x30, I | T));
        let adc = two(ADC, 16, 17);
        assert_eq!(alu(adc, 0x0f, 0x00, C), (0x10, H));
        // ADC's zero is its own result's.
        assert_eq!(alu(adc, 0xff, 0x00, C), (0x00, H | Z | C));
    }

    #[test]
    fn subtraction_keeps_zero_across_bytes() {
        let sub = two(SUB, 16, 17);
        assert_eq!(alu(sub, 0x00, 0x01, 0), (0xff, H | N | S | C));
        assert_eq!(alu(sub, 0x80, 0x01, 0), (0x7f, H | V | S));
        assert_eq!(alu(sub, 0x05, 0x05, 0), (0x00, Z));
        // SBC, SBCI and CPC keep Z only if it was set.
        let sbc = two(SBC, 16, 17);
        assert_eq!(alu(sbc, 0x05, 0x05, Z), (0x00, Z));
        assert_eq!(alu(sbc, 0x05, 0x05, 0), (0x00, 0));
        assert_eq!(alu(sbc, 0x05, 0x04, C | Z), (0x00, Z));
        let cp = two(CP, 16, 17);
        assert_eq!(alu(cp, 0x10, 0x20, 0), (0x10, N | S | C));
        let cpc = two(CPC, 16, 17);
        assert_eq!(alu(cpc, 0x10, 0x0f, C), (0x10, H));
        assert_eq!(alu(cpc, 0x10, 0x0f, C | Z), (0x10, H | Z));
        assert_eq!(alu(imm(SUBI, 16, 0x01), 0x00, 0, 0), (0xff, H | N | S | C));
        assert_eq!(
            alu(imm(SBCI, 16, 0x00), 0x00, 0, C | Z),
            (0xff, H | N | S | C)
        );
        assert_eq!(alu(imm(CPI, 16, 0x42), 0x42, 0, 0), (0x42, Z));
    }

    #[test]
    fn logic_clears_overflow_and_keeps_carry() {
        assert_eq!(alu(two(AND, 16, 17), 0xf0, 0x0f, V | C), (0x00, Z | C));
        assert_eq!(alu(two(OR, 16, 17), 0x80, 0x01, V), (0x81, N | S));
        assert_eq!(alu(two(EOR, 16, 17), 0x55, 0x55, 0), (0x00, Z));
        assert_eq!(alu(imm(ANDI, 16, 0x80), 0xff, 0, H), (0x80, H | N | S));
        assert_eq!(alu(imm(ORI, 16, 0x00), 0x00, 0, 0), (0x00, Z));
        assert_eq!(alu(two(MOV, 16, 17), 0x00, 0x99, C), (0x99, C));
    }

    #[test]
    fn one_operand_instructions() {
        assert_eq!(alu(one(COM, 16), 0xff, 0, 0), (0x00, Z | C));
        assert_eq!(alu(one(COM, 16), 0x00, 0, V), (0xff, N | S | C));
        assert_eq!(alu(one(NEG, 16), 0x80, 0, 0), (0x80, N | V | C));
        assert_eq!(alu(one(NEG, 16), 0x00, 0, C), (0x00, Z));
        assert_eq!(alu(one(NEG, 16), 0x01, 0, 0), (0xff, H | N | S | C));
        assert_eq!(alu(one(SWAP, 16), 0x12, 0, 0), (0x21, 0));
        assert_eq!(alu(one(INC, 16), 0x7f, 0, C), (0x80, N | V | C));
        assert_eq!(alu(one(INC, 16), 0xff, 0, 0), (0x00, Z));
        assert_eq!(alu(one(DEC, 16), 0x80, 0, 0), (0x7f, V | S));
        assert_eq!(alu(one(DEC, 16), 0x01, 0, 0), (0x00, Z));
        assert_eq!(alu(one(ASR, 16), 0x81, 0, 0), (0xc0, N | S | C));
        assert_eq!(alu(one(LSR, 16), 0x01, 0, 0), (0x00, Z | C | V | S));
        // LSR's N is the result's: always clear (MAME takes the operand's).
        assert_eq!(alu(one(LSR, 16), 0x80, 0, 0), (0x40, 0));
        assert_eq!(alu(one(ROR, 16), 0x02, 0, C), (0x81, N | V));
    }

    #[test]
    fn multiplications() {
        let mut cpu = cpu_with(&[
            two(MUL, 16, 17),
            0x0211, // MULS R17,R17
            0x032b, // FMUL R18,R19
            0x03a3, // FMULS R18,R19
        ]);
        cpu.mem[16] = 200;
        cpu.mem[17] = 0xff; // -1 for MULS
        cpu.mem[18] = 0xc0; // 1.5 unsigned, -0.5 signed
        cpu.mem[19] = 0xc0;
        let mut bus = TestBus::default();
        assert_eq!(run(&mut cpu, &mut bus, 1), [2]);
        assert_eq!(cpu.pair(0), 200 * 255);
        assert_eq!(cpu.sreg, C);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.pair(0), 1);
        assert_eq!(cpu.sreg, 0);
        // 1.5 × 1.5 = 2.25: shifted out of 1.15, the carry its bit 15 before the shift.
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.pair(0), 0x2000);
        assert_eq!(cpu.sreg, C);
        // -0.5 × -0.5 = 0.25.
        cpu.step(&mut bus);
        assert_eq!(cpu.pair(0), 0x2000);
        assert_eq!(cpu.sreg, 0);
    }

    #[test]
    fn word_arithmetic() {
        // ADIW R24,1; SBIW R30,1; MOVW R2,R24
        let mut cpu = cpu_with(&[0x9601, 0x9731, 0x011c]);
        cpu.set_pair(24, 0x7fff);
        cpu.set_pair(30, 0x0000);
        let mut bus = TestBus::default();
        assert_eq!(run(&mut cpu, &mut bus, 2), [2, 2]);
        assert_eq!(cpu.pair(24), 0x8000);
        assert_eq!(cpu.pair(30), 0xffff);
        assert_eq!(cpu.sreg, N | S | C);
        cpu.sreg = 0;
        cpu.pc = 0;
        cpu.set_pair(24, 0x7fff);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg, N | V);
        cpu.pc = 2;
        assert_eq!(cpu.step(&mut bus), 1);
        assert_eq!(cpu.pair(2), 0x8000);
    }

    #[test]
    fn loads_and_stores_through_the_pointers() {
        let mut code = vec![
            0x920d, // ST X+,R0
            0x920d, // ST X+,R0
            0x921e, // ST -X,R1
            0x921c, // ST X,R1 (1 cycle)
            0x9109, // LD R16,Y+
            0x8128, // LDD R18,Y+0
            0x8e39, // STD Y+25,R3 (q = 011001)
        ];
        code.extend(sts(0x480, 16));
        code.extend(lds(20, 0x480));
        let mut cpu = cpu_with(&code);
        cpu.mem[0] = 0x11;
        cpu.mem[1] = 0x22;
        cpu.mem[3] = 0x33;
        cpu.set_pair(26, 0x200);
        cpu.set_pair(28, 0x200);
        let mut bus = TestBus::default();
        assert_eq!(run(&mut cpu, &mut bus, 9), [2, 2, 2, 1, 2, 2, 2, 2, 2]);
        assert_eq!(cpu.peek(0x200), 0x11);
        assert_eq!(cpu.peek(0x201), 0x22);
        assert_eq!(cpu.pair(26), 0x201);
        assert_eq!(cpu.mem[16], 0x11);
        assert_eq!(cpu.mem[18], 0x22);
        assert_eq!(cpu.pair(28), 0x201);
        assert_eq!(cpu.peek(0x201 + 25), 0x33);
        assert_eq!(cpu.peek(0x480), 0x11);
        assert_eq!(cpu.mem[20], 0x11);
        assert_eq!(cpu.pc, 11);
    }

    #[test]
    fn registers_and_io_are_in_the_data_space() {
        // LD R16,X with X = 5 reads R5; then ST X,R17 with X = $5F writes SREG.
        let mut cpu = cpu_with(&[0x910c, 0x931c]);
        cpu.mem[5] = 0x5a;
        cpu.mem[17] = I | C;
        cpu.set_pair(26, 5);
        let mut bus = TestBus::default();
        cpu.step(&mut bus);
        assert_eq!(cpu.mem[16], 0x5a);
        cpu.set_pair(26, SREG);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg, I | C);
    }

    #[test]
    fn calls_returns_and_the_stack() {
        let mut cpu = cpu_with(&[
            0xd003, // 0: RCALL 4
            0x940e,
            0x0007,        // 1: CALL 7
            NOP,           // 3
            one(PUSH, 16), // 4
            one(POP, 17),  // 5
            RET,           // 6
            RET,           // 7
        ]);
        cpu.mem[16] = 0x77;
        let mut bus = TestBus::default();
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.pc, 4);
        assert_eq!(cpu.sp, 0x4fd);
        // The return address low byte first, at the top.
        assert_eq!((cpu.peek(0x4ff), cpu.peek(0x4fe)), (0x01, 0x00));
        assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 4]);
        assert_eq!(cpu.mem[17], 0x77);
        assert_eq!(cpu.pc, 1);
        // CALL returns after its two words.
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc, 7);
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc, 3);
        assert_eq!(cpu.sp, 0x4ff);
    }

    #[test]
    fn jumps_and_branches() {
        let mut cpu = cpu_with(&[
            0xc001, // 0: RJMP 2
            NOP,    // 1
            0x940c, 0x0006, // 2: JMP 6
            NOP, NOP, SEZ,    // 6
            0xf3c9, // 7: BREQ 1
        ]);
        let mut bus = TestBus::default();
        assert_eq!(run(&mut cpu, &mut bus, 2), [2, 3]);
        assert_eq!(cpu.pc, 6);
        assert_eq!(run(&mut cpu, &mut bus, 2), [1, 2]);
        assert_eq!(cpu.pc, 1);
        // Not taken: one cycle.
        cpu.sreg = 0;
        cpu.pc = 7;
        assert_eq!(cpu.step(&mut bus), 1);
        assert_eq!(cpu.pc, 8);
        // IJMP and ICALL through Z.
        let mut cpu = cpu_with(&[0x9409, NOP, NOP, 0x9509]);
        cpu.set_pair(30, 3);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.pc, 3);
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.pc, 3);
        assert_eq!(cpu.pop_pc(&mut bus), 4);
    }

    #[test]
    fn skips_step_over_two_word_instructions() {
        let mut code = vec![two(CPSE, 16, 17)];
        code.extend(lds(16, 0x123)); // skipped: two words
        code.extend([
            0xfd07, // 3: SBRC R16,7 (bit 7 clear: skips)
            NOP, 0xff07, // 5: SBRS R16,7 (no skip)
            NOP, 0x9b18, // 7: SBIS PINB,0
            NOP,
        ]);
        let mut cpu = cpu_with(&code);
        let mut bus = TestBus::default();
        bus.pins[0] = 0x01;
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.pc, 3);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.pc, 5);
        assert_eq!(run(&mut cpu, &mut bus, 2), [1, 1]);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.pc, 9);
    }

    #[test]
    fn bits_and_the_t_flag() {
        // BST R0,7; BLD R1,3; CLT; SET
        let mut cpu = cpu_with(&[0xfa07, 0xf813, CLT, SET]);
        cpu.mem[0] = 0x80;
        let mut bus = TestBus::default();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.sreg, T);
        assert_eq!(cpu.mem[1], 0x08);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg, 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg, T);
    }

    #[test]
    fn program_memory_reads() {
        // LPM R16,Z+; LPM R16,Z+; LPM (R0)
        let mut cpu = cpu_with(&[0x9105, 0x9105, 0x95c8, 0xbeef]);
        cpu.set_pair(30, 6);
        let mut bus = TestBus::default();
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.mem[16], 0xef);
        cpu.step(&mut bus);
        assert_eq!(cpu.mem[16], 0xbe);
        assert_eq!(cpu.pair(30), 8);
        cpu.set_pair(30, 7);
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.mem[0], 0xbe);
    }

    #[test]
    fn ports_drive_their_latch_or_float_high() {
        let mut cpu = cpu_with(&[
            ldi(16, 0x0f),
            io(OUT, 16, 0x07), // DDRC = $0F
            ldi(16, 0x05),
            io(OUT, 16, 0x08),        // PORTC = $05
            0x9800 | (0x08 << 3) | 2, // CBI PORTC,2
            io(IN, 17, 0x06),         // IN R17,PINC
            io(IN, 18, 0x08),         // IN R18,PORTC
        ]);
        let mut bus = TestBus::default();
        bus.pins[1] = 0xa5;
        assert_eq!(run(&mut cpu, &mut bus, 7), [1, 1, 1, 1, 2, 1, 1]);
        assert_eq!(
            bus.outputs,
            [(Port::C, 0xf0), (Port::C, 0xf5), (Port::C, 0xf1)]
        );
        assert_eq!(cpu.mem[17], 0xa5);
        assert_eq!(cpu.mem[18], 0x01);
    }

    /// Timer 2 at clock/128 in normal mode with its overflow interrupt, the CPU asleep between
    /// interrupts; the vector at word 9 counts them in R20.
    fn timer_program() -> Vec<u16> {
        let mut code = vec![0xc00b]; // 0: RJMP 12
        code.resize(9, NOP);
        code.extend([one(INC, 20), RETI, NOP]); // 9: the vector
        code.push(ldi(16, 0x01)); // 12
        code.extend(sts(TIMSK2, 16));
        code.push(ldi(16, 0x05));
        code.extend(sts(TCCR2B, 16)); // 16: clock/128
        code.extend([
            SEI,               // 18
            ldi(16, 0x01),     // 19
            io(OUT, 16, 0x33), // 20: SMCR = SE
            SLEEP,             // 21
            0xcffe,            // 22: RJMP 21
        ]);
        code
    }

    #[test]
    fn the_timer_overflows_and_wakes_the_sleeper() {
        let mut cpu = cpu_with(&timer_program());
        let mut bus = TestBus::default();
        let mut cycles = 0u32;
        while cpu.pc != 18 {
            cycles += cpu.step(&mut bus);
        }
        // MAME: the first count a cycle after the write to TCCR2B (two cycles before the end
        // of its STS), then one every 128; the overflow is the 256th count.
        let mut overflow = cycles - 1 + 255 * 128;
        for n in 1..=3 {
            let mut asleep = 0;
            loop {
                let before = cycles;
                if cpu.sleeping() {
                    asleep += 1;
                }
                cycles += cpu.step(&mut bus);
                if cpu.pc == 10 {
                    // The vector's first instruction ran in this step.
                    assert_eq!(before, overflow, "interrupt {n}");
                    break;
                }
            }
            assert!(asleep > 100, "{asleep} idle steps");
            assert_eq!(cpu.mem[20], n);
            // RETI back after SLEEP.
            cycles += cpu.step(&mut bus);
            assert_eq!(cpu.pc, 22);
            assert!(!cpu.sleeping());
            cpu.sync_timer();
            assert_eq!(cpu.peek(TCNT2), 0);
            overflow += 256 * 128;
        }
    }

    #[test]
    fn the_counter_reads_as_mame_counts_it() {
        let mut code = vec![ldi(16, 0x02)];
        code.extend(sts(TCCR2B, 16)); // clock/8
        code.push(NOP);
        code.extend(lds(17, TCNT2));
        let mut cpu = cpu_with(&code);
        let mut bus = TestBus::default();
        // The STS's two cycles and the NOP's after the write: one count, the first coming a
        // cycle after the write.
        run(&mut cpu, &mut bus, 4);
        assert_eq!(cpu.mem[17], 1);
        // 80 cycles later (and the LDS's 2): ten more counts.
        cpu.timer.event -= 80;
        cpu.pc = 4;
        cpu.step(&mut bus);
        assert_eq!(cpu.mem[17], 11);
    }

    #[test]
    fn an_overflow_not_taken_clears_at_the_next_count() {
        let mut code = vec![ldi(16, 0x01)];
        code.extend(sts(TCCR2B, 16)); // clock/1, no interrupt
        code.push(ldi(16, 0xfe));
        code.extend(sts(TCNT2, 16)); // its two cycles count $FE, $FF: overflow
        code.extend(lds(17, TIFR2));
        code.extend(lds(18, TIFR2)); // two counts later: cleared
        let mut cpu = cpu_with(&code);
        let mut bus = TestBus::default();
        run(&mut cpu, &mut bus, 6);
        assert_eq!(cpu.mem[17], TOV2);
        assert_eq!(cpu.mem[18], 0);
    }

    #[test]
    fn writing_tifr2_clears_its_flags() {
        let mut cpu = cpu_with(&[io(OUT, 16, 0x17)]); // OUT TIFR2,R16 with R16 = 0
        cpu.mem[usize::from(TIFR2)] = TOV2;
        cpu.mem[usize::from(TIMSK2)] = TOV2;
        cpu.update_pending();
        let mut bus = TestBus::default();
        cpu.step(&mut bus);
        assert_eq!(cpu.peek(TIFR2), 0);
        assert_eq!(cpu.attention, 0);
    }

    #[test]
    fn interrupts_wait_for_the_flag_i() {
        let mut code = vec![CLI, NOP, NOP, SEI, NOP];
        code.resize(9, NOP);
        code.push(RETI);
        let mut cpu = cpu_with(&code);
        cpu.mem[usize::from(TIFR2)] = TOV2;
        cpu.mem[usize::from(TIMSK2)] = TOV2;
        cpu.update_pending();
        let mut bus = TestBus::default();
        run(&mut cpu, &mut bus, 4);
        assert_eq!(cpu.pc, 4);
        // Taken right after SEI, as in MAME: the vector's RETI, then back to 4.
        assert_eq!(cpu.step(&mut bus), 4);
        assert_eq!(cpu.pc, 4);
        assert_eq!(cpu.peek(TIFR2), 0);
        assert_eq!(cpu.sreg, I);
        assert_eq!(cpu.sp, 0x4ff);
    }

    #[test]
    fn sleep_needs_its_enable_bit() {
        let mut cpu = cpu_with(&[SLEEP, NOP]);
        let mut bus = TestBus::default();
        cpu.step(&mut bus);
        assert!(!cpu.sleeping());
        cpu.mem[usize::from(SMCR)] = 1;
        cpu.pc = 0;
        cpu.step(&mut bus);
        assert!(cpu.sleeping());
        // Asleep with nothing to wake it: slices of idle time.
        assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
        assert_eq!(cpu.pc, 1);
    }

    #[test]
    fn reset_keeps_the_sram() {
        let mut cpu = cpu_with(&[NOP]);
        cpu.poke(0x123, 0x45);
        cpu.mem[3] = 9;
        cpu.reset();
        assert_eq!(cpu.peek(0x123), 0x45);
        assert_eq!(cpu.register(3), 0);
        // Power-on, then the RESET pin.
        assert_eq!(cpu.peek(MCUSR), 0x03);
    }
}
