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

#[cfg(not(feature = "avr-jit"))]
use super::interpreted::Interpreted as Native;
use super::{Accelerator, Halt};
#[cfg(feature = "avr-jit")]
use decode::Op;
use decode::{Decoded, decode};
#[cfg(feature = "avr-jit")]
use exec::{is_long, pointer, q6, rd4, rd5, sext12};
#[cfg(feature = "avr-jit-check")]
pub use jit::check_opcodes;
#[cfg(feature = "avr-jit")]
use jit::{Cache, Native};
use std::sync::Arc;

mod decode;
mod exec;
mod peripherals;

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

#[cfg(feature = "avr-jit")]
mod jit;

/// An ATmega88: its registers, data space, flash and timer 2. A clone is a snapshot.
#[derive(Clone)]
#[cfg_attr(feature = "avr-jit", repr(C, align(4)))]
pub struct Cpu {
    /// Registers, I/O and SRAM.
    mem: [u8; DATA_SIZE],
    #[cfg(feature = "avr-jit")]
    native: Cache,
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

impl Cpu {
    /// The chip switched on with the program `flash`, then reset; its SRAM cleared.
    pub fn new(flash: Arc<[u16; FLASH_WORDS]>) -> Cpu {
        let mut cpu = Cpu {
            mem: [0; DATA_SIZE],
            #[cfg(feature = "avr-jit")]
            native: Cache::new(flash.clone()),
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

    /// Runs the program for `budget` cycles and to the end of the instruction that crosses them:
    /// the cycles it took. Always inlined, as [`Cpu::step`].
    #[inline(always)]
    pub fn run<B: Bus>(&mut self, bus: &mut B, budget: u32) -> Result<u32, Halt> {
        let mut native = Native::start(self, &mut ());
        let mut used = 0;
        while used < budget {
            used += native.try_run(self, &mut (), budget - used)?;
            if used < budget {
                used += self.step(bus);
            }
        }
        Ok(used)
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

    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        let sp = self.sp;
        self.write(bus, sp as u16, value);
impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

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
}

#[cfg(test)]
mod tests;
