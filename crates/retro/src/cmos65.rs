//! The CMOS 6502s of the later chess computers, one type for the three kinds: GTE's G65SC02
//! (no bit instructions), Rockwell's R65C02 (BBR/BBS/RMB/SMB, WAI, STP) and WDC's W65C02S. The
//! CPU runs in a tight loop up to a deadline, the machine serving its devices between two
//! deadlines; the interrupt lines are looked at before each instruction ([`crate::m6502::Pins`]).

use crate::cpu::m65::{Cpu, G65sc02, Model, R65c02, State, W65c02s};
use crate::m6502::{self, Pins};

/// The kind of 65C02 a machine has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    G65sc02,
    R65c02,
    W65c02,
}

/// A 65C02 of one of the three kinds.
#[derive(Clone, Debug)]
enum Kind {
    G(Cpu<G65sc02>),
    R(Cpu<R65c02>),
    W(Cpu<W65c02s>),
}

macro_rules! with_cpu {
    ($kind:expr, $cpu:ident => $body:expr) => {
        match $kind {
            Kind::G($cpu) => $body,
            Kind::R($cpu) => $body,
            Kind::W($cpu) => $body,
        }
    };
}

/// A 65C02 of one of the three kinds, and its bus.
#[derive(Clone)]
pub(crate) struct Core<B: Pins> {
    cpu: Kind,
    bus: B,
}

impl<B: Pins> Core<B> {
    /// The CPU on `bus`, reset.
    pub(crate) fn new(chip: Chip, bus: B) -> Core<B> {
        let cpu = match chip {
            Chip::G65sc02 => Kind::G(Cpu::new()),
            Chip::R65c02 => Kind::R(Cpu::new()),
            Chip::W65c02 => Kind::W(Cpu::new()),
        };
        let mut core = Core { cpu, bus };
        let bus = &mut core.bus;
        with_cpu!(&mut core.cpu, cpu => cpu.reset(bus));
        core
    }

    #[inline]
    pub(crate) fn bus(&mut self) -> &mut B {
        &mut self.bus
    }

    #[inline]
    pub(crate) fn bus_ref(&self) -> &B {
        &self.bus
    }

    /// The cycles run since the CPU was switched on.
    #[inline]
    pub(crate) fn cycles(&self) -> u64 {
        with_cpu!(&self.cpu, cpu => cpu.cycles())
    }

    /// Runs instructions until the cycle count reaches `deadline`; `false` if the CPU stopped
    /// for good (STP).
    pub(crate) fn run_until(&mut self, deadline: u64) -> bool {
        let bus = &mut self.bus;
        with_cpu!(&mut self.cpu, cpu => run_cpu(cpu, bus, deadline))
    }
}

/// Runs `cpu` on `bus` until cycle `deadline`; `false` if it stopped for good.
fn run_cpu<M: Model, B: Pins>(cpu: &mut Cpu<M>, bus: &mut B, deadline: u64) -> bool {
    while cpu.cycles() < deadline {
        m6502::step(cpu, bus);
        if cpu.state() != State::Running && m6502::halted(cpu) {
            return false;
        }
    }
    true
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
