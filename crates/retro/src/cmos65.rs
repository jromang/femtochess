//! The CMOS 6502s of the later chess computers, one type for the three kinds: GTE's G65SC02
//! (no bit instructions), Rockwell's R65C02 (BBR/BBS/RMB/SMB, WAI, STP) and WDC's W65C02S. The
//! CPU runs on the shared bus ([`crate::bus65`]) up to a deadline, the machine serving its
//! devices between two deadlines; the interrupt lines are looked at before each instruction.

use crate::bus65::{self, Cpu65, Io65, Memory};

/// The kind of 65C02 a machine has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    G65sc02,
    R65c02,
    W65c02,
}

/// A 65C02 of one of the three kinds, its memory and its I/O, on the shared bus.
#[derive(Clone)]
pub(crate) struct Core<B: Io65 + Clone> {
    cpu: Cpu65,
    mem: Memory,
    io: B,
}

impl<B: Io65 + Clone> Core<B> {
    /// The CPU on `mem` and `io`, reset. A waiting CPU (WAI) steps a cycle at a time.
    pub(crate) fn new(chip: Chip, mut mem: Memory, mut io: B) -> Core<B> {
        let mut cpu = Cpu65::new(match chip {
            Chip::G65sc02 => bus65::Chip::G65sc02,
            Chip::R65c02 => bus65::Chip::R65c02,
            Chip::W65c02 => bus65::Chip::W65c02s,
        });
        mem.pins.idle_on_wait = false;
        cpu.reset(&mut mem.bus(&mut io));
        Core { cpu, mem, io }
    }

    /// The I/O.
    #[inline]
    pub(crate) fn bus(&mut self) -> &mut B {
        &mut self.io
    }

    #[inline]
    pub(crate) fn bus_ref(&self) -> &B {
        &self.io
    }

    /// The memories and the lines.
    #[inline]
    pub(crate) fn mem(&mut self) -> &mut Memory {
        &mut self.mem
    }

    /// The cycles run since the CPU was switched on.
    #[inline]
    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Polgar, Academy and Milano have a fixed ROM and periodic NMI.
    pub(crate) fn run_polgar<const ROM: u16>(&mut self, deadline: u64) -> bool {
        self.mem.pins.deadline = deadline;
        let bus = &mut self.mem.bus(&mut self.io);
        match &mut self.cpu {
            Cpu65::R65c02(cpu) => bus65::run_flat::<_, ROM, false>(cpu, bus),
            Cpu65::W65c02s(cpu) => bus65::run_flat::<_, ROM, false>(cpu, bus),
            other => other.run(bus),
        }
    }

    /// Runs instructions until the cycle count reaches `deadline`; `false` if the CPU stopped
    /// for good (STP).
    pub(crate) fn run_until(&mut self, deadline: u64) -> bool {
        self.mem.pins.deadline = deadline;
        self.cpu.run(&mut self.mem.bus(&mut self.io))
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
