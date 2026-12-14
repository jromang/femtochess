//! The CMOS 6502s of the later chess computers, one type for the three kinds `mos6502` emulates:
//! GTE's G65SC02 (no bit instructions), Rockwell's R65C02 (BBR/BBS/RMB/SMB) and WDC's W65C02S
//! (also WAI and STP). The CPU runs in a tight loop up to a deadline, the machine serving its
//! devices between two deadlines.

use mos6502::cpu::{CPU, WaitState};
use mos6502::instruction::Mos65C02;
use mos6502::memory::Bus;

/// The kind of 65C02 a machine has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    G65sc02,
    R65c02,
    W65c02,
}

/// A 65C02 of one of the three kinds, on its bus.
#[derive(Clone)]
pub(crate) enum Core<B: Bus> {
    G(CPU<B, Mos65C02<false, false>>),
    R(CPU<B, Mos65C02<true, false>>),
    W(CPU<B, Mos65C02<true, true>>),
}

macro_rules! with_cpu {
    ($core:expr, $cpu:ident => $body:expr) => {
        match $core {
            Core::G($cpu) => $body,
            Core::R($cpu) => $body,
            Core::W($cpu) => $body,
        }
    };
}

impl<B: Bus> Core<B> {
    /// The CPU on `bus`, reset.
    pub(crate) fn new(chip: Chip, bus: B) -> Core<B> {
        let mut core = match chip {
            Chip::G65sc02 => Core::G(CPU::new(bus, Mos65C02::<false, false>)),
            Chip::R65c02 => Core::R(CPU::new(bus, Mos65C02::<true, false>)),
            Chip::W65c02 => Core::W(CPU::new(bus, Mos65C02::<true, true>)),
        };
        with_cpu!(&mut core, cpu => cpu.reset());
        core
    }

    #[inline]
    pub(crate) fn bus(&mut self) -> &mut B {
        with_cpu!(self, cpu => &mut cpu.memory)
    }

    #[inline]
    pub(crate) fn bus_ref(&self) -> &B {
        with_cpu!(self, cpu => &cpu.memory)
    }

    /// The cycles run since the CPU was switched on.
    #[inline]
    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(self, cpu => cpu.cycles)
    }

    /// Runs instructions until the cycle count reaches `deadline`; `false` if the CPU met an
    /// instruction it cannot run or stopped for good (STP).
    pub(crate) fn run_until(&mut self, deadline: u64) -> bool {
        with_cpu!(self, cpu => {
            while cpu.cycles < deadline {
                if !cpu.single_step() && cpu.wait_state() != WaitState::WaitingForInterrupt {
                    return false;
                }
            }
            true
        })
    }
}

/// A 64 KB address space's image, every byte `fill`, made on the heap.
pub(crate) fn blank_image(fill: u8) -> Box<[u8; 0x10000]> {
    let image: Box<[u8]> = vec![fill; 0x10000].into_boxed_slice();
    match image.try_into() {
        Ok(image) => image,
        Err(_) => unreachable!("64 KB"),
    }
}

/// Copies `bytes` into `image` from `at`, as far as the image goes.
pub(crate) fn put(image: &mut [u8; 0x10000], at: usize, bytes: &[u8]) {
    let end = (at + bytes.len()).min(image.len());
    if at < end {
        image[at..end].copy_from_slice(&bytes[..end - at]);
    }
}
