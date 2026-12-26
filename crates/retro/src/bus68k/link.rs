//! What the two 68000s of the Elite Avant Garde V5 say to one another between their slices: the
//! latches they exchange, the words that carry them from one core of the host to the other, and
//! the [`Handoff`] with which translated code goes from slice to slice without leaving its registers.
//! The machine is `eag68k` of `femtochess-retro`; the translator emits these words itself.

#[cfg(feature = "m68k-jit")]
use std::sync::atomic::AtomicU32;
#[cfg(feature = "m68k-jit-check")]
use std::sync::atomic::Ordering::Acquire;

/// Two nine-bit latches in the low bits of a word: a byte each, followed by its full bit. This is
/// where the main processor's to the second one starts, and where the other does.
pub(crate) const TO_SUB: u32 = 0;
pub(crate) const TO_MAIN: u32 = 9;
pub(crate) const FULL: u32 = 1 << 8;
pub(crate) const LATCH: u32 = 2 * FULL - 1;
pub(crate) const VIEW: u32 = LATCH | (LATCH << TO_MAIN);

/// What a processor did to the latches in its slice: the last byte written, in the bits of a latch
/// from 16 on, a read, and the reset line of the second processor.
pub(crate) const WRITE: u32 = FULL << 16;
pub(crate) const READ: u32 = 1 << 25;
pub(crate) const RESET: u32 = 1 << 26;
pub(crate) const ACTIONS: u32 = (LATCH << 16) | READ | RESET;

// Alternating epochs keep a late reader from consuming the previous reply.
// A preliminary request lets the sub CPU start immediately. The final one
// includes any instruction crossing the deadline and the main port's writes.
pub(crate) const EPOCH: u32 = 1 << 31;
pub(crate) const FINAL: u32 = 1 << 30;
pub(crate) const STOP: u32 = u32::MAX;
// The main CPU guarantees another full slice before its next event.
// The worker can start it as soon as the current reply is visible.
pub(crate) const NEXT: u32 = 1 << 27;

/// The cycles the V5's two CPUs run on their own before they exchange their latches: 4 µs.
/// MAME syncs them every 4 cycles. While they search they exchange a byte every few hundred
/// cycles (the second asks the first for its hash table's entries): over 24 plies at 5 s a
/// move, 1.4% fewer at 64 than at 4 (14% fewer at 256), and the same moves at 4, 16, 64 and 256
/// (`tests/eag68k.rs` checks 16 against 64).
pub const LINK_SLICE: u32 = 64;

/// One RV32 register carries a 24-bit latch address and its status.
/// Neither V5 status port can match the absent address 0xff_ffff.
#[cfg(feature = "m68k-jit")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkStatus(pub(crate) u32);
#[cfg(feature = "m68k-jit")]
impl LinkStatus {
    pub(crate) const ABSENT: Self = Self(u32::MAX);

    pub(crate) fn new(address: u32, byte: u8) -> Self {
        debug_assert!(address < 0xff_ffff);
        Self(address << 8 | u32::from(byte))
    }
}

/// The V5's processors, which wait for one another at their latches.
#[cfg(feature = "m68k-jit")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum V5 {
    Primary,
    Secondary,
}

#[cfg(feature = "m68k-jit")]
impl V5 {
    /// The processor that has its RAM of `ram` bytes at `base`, and a ROM of `rom` bytes.
    pub(crate) fn of(base: u32, ram: u32, rom: u32) -> Option<Self> {
        match (base, ram, rom) {
            (0x10_4000, 0x4000, 0x2_0000) => Some(Self::Primary),
            (0x4_4000, 0x4000, 0x1_0000) => Some(Self::Secondary),
            _ => None,
        }
    }
}

/// Where each reads the status of its latch.
#[cfg(feature = "m68k-jit")]
pub(crate) const STATUS_PORTS: [u32; 2] = [0x14_0000, 0x50_0002];

/// Either CPU can keep its registers live across complete private slices.
/// Each call owns its cells. Only the two atomic words cross cores.
/// `through` counts completed exchanges, `target` includes the current
/// slice. The secondary predicts the next reply in `response`, while
/// the primary records the last reply it received.
#[cfg(feature = "m68k-jit")]
#[repr(C)]
#[derive(Debug)]
pub(crate) struct Handoff<'a> {
    pub(crate) request: &'a AtomicU32,
    pub(crate) reply: &'a AtomicU32,
    pub(crate) limit: u32,
    pub(crate) response: std::cell::Cell<u32>,
    pub(crate) through: std::cell::Cell<u32>,
    pub(crate) target: std::cell::Cell<u32>,
    #[cfg(feature = "bench-waits")]
    pub(crate) timing: [std::cell::Cell<u32>; 3],
}

#[cfg(feature = "m68k-jit")]
impl Handoff<'_> {
    // All action flags are in the high byte. The low bytes include
    // duration or latch data, which differ even for a private slice.
    pub(crate) const PRIVATE: u32 = (FINAL | NEXT) >> 24;
    pub(crate) const FLIP: u32 = EPOCH;
    // Inside a primary call only. Real replies at entry have no quiet bits.
    pub(crate) const DEFERRED: u32 = FINAL;
    /// Re-enter the scheduler at a possible polling loop. Only the
    /// scheduler can prove the RAM bytes still allow a long quiet period.
    pub(crate) fn poll_range(rom: &[u8]) -> Option<(u32, u32)> {
        let w = Wait::decode(rom)?;
        let first = w.pc.min(w.tail);
        Some((first, (w.pc + 6).max(w.tail) - first + 1))
    }

    pub(crate) fn extension(&self) -> u32 {
        self.target.get() - LINK_SLICE
    }

    #[cfg(feature = "m68k-jit-check")]
    pub(crate) fn check_primary(mut run: impl FnMut(&Handoff<'_>, u32) -> u32) {
        // The first slice ends on MOVE.W after 68 or 64 clocks depending
        // on the entry PC. Seven NOPs remain before the interpreter exit.
        for epoch in [0, EPOCH] {
            let last = (epoch ^ EPOCH) | 0x51;
            let expected = epoch | 0x51;
            for (pc, limit, prior, reply, through, cost) in [
                (0x4100, 68, last, expected, 68, 96),
                (0x4102, 64, last, expected, 64, 92),
                (0x4100, 67, last, expected, 0, 68),
                (0x4100, 68, last, expected | (1 << 17), 68, 68),
                (0x4100, 68, last, expected | (1 << 18), 68, 68),
                (0x4100, 68, last, STOP, 68, 68),
                (0x4100, 68, Self::DEFERRED, STOP, 68, 96),
            ] {
                let request = AtomicU32::new(0);
                let peer = AtomicU32::new(reply);
                let flow = Handoff {
                    request: &request,
                    reply: &peer,
                    limit,
                    response: prior.into(),
                    through: 0.into(),
                    target: LINK_SLICE.into(),
                    #[cfg(feature = "bench-waits")]
                    timing: Default::default(),
                };
                assert_eq!(run(&flow, pc), cost);
                assert_eq!(flow.extension(), through);
                assert_eq!(flow.through.get(), through);
                let sent = through != 0 && prior != Self::DEFERRED;
                assert_eq!(flow.response.get(), if sent { reply } else { prior });
                assert_eq!(
                    request.load(Acquire),
                    if sent {
                        epoch | FINAL | NEXT | through
                    } else {
                        0
                    }
                );
            }
        }
    }

    /// Run a finite ROM fragment with no live peer. Only a complete
    /// private request may be acknowledged before returning.
    #[cfg(feature = "m68k-jit-check")]
    pub(crate) fn check(mut run: impl FnMut(&Handoff<'_>) -> u32) {
        let next = FINAL | NEXT;
        for epoch in [0, EPOCH] {
            for (flags, used, limit, extension, ack) in [
                (next, 64, 64, 64, true),
                (next, 70, 70, 70, true),
                (next, 70, 69, 0, false),
                // The native fragment ends after 96 clocks. A longer
                // request must remain pending for interpreter recovery.
                (next, 98, 98, 34, false),
                (next | WRITE | (255 << 16), 64, 96, 0, false),
                (next | RESET, 64, 96, 0, false),
                (next | READ, 64, 96, 0, false),
                (FINAL, 64, 96, 0, false),
                (STOP, 64, 96, 0, false),
            ] {
                let request = AtomicU32::new(epoch | flags | used);
                let reply = AtomicU32::new(epoch ^ EPOCH);
                let response = epoch | VIEW;
                let flow = Handoff {
                    request: &request,
                    reply: &reply,
                    limit,
                    response: response.into(),
                    through: 0.into(),
                    target: LINK_SLICE.into(),
                    #[cfg(feature = "bench-waits")]
                    timing: Default::default(),
                };
                assert_eq!(run(&flow), if extension > 0 { 96 } else { 64 });
                assert_eq!(
                    reply.load(Acquire),
                    if ack { response } else { epoch ^ EPOCH }
                );
                assert_eq!(flow.through.get(), if ack { used } else { 0 });
                assert_eq!(flow.extension(), extension);
                assert_eq!(
                    flow.response.get(),
                    if ack { response ^ EPOCH } else { response }
                );
            }
        }
    }
}

/// A self-contained TST.B/BMI, BTST/BEQ, TST.B/BMI loop. Decode the
/// branch destinations from the ROM, with no machine-specific PCs. Both
/// tested bytes must be private RAM and the latch must be empty.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wait {
    pub(crate) pc: u32,
    pub(crate) tail: u32,
    pub(crate) first: i16,
    pub(crate) last: i16,
}

impl Wait {
    pub(crate) fn decode(rom: &[u8]) -> Option<Self> {
        (0..rom.len()).step_by(2).find_map(|pc| {
            let code = rom.get(pc..)?.first_chunk::<16>()?;
            if code[..2] != [0x4a, 0x2d]
                || code[4] != 0x6b
                || code[5] == 0
                || code[6..15] != [8, 0x39, 0, 0, 0, 0x14, 0, 0, 0x67]
                || code[15] == 0
            {
                return None;
            }
            let tail = (pc + 16).checked_add_signed(code[15] as i8 as isize)?;
            let end = rom.get(tail..)?.first_chunk::<6>()?;
            if tail & 1 != 0
                || end[..2] != [0x4a, 0x2d]
                || end[4] != 0x6b
                || end[5] == 0
                || (tail + 6).checked_add_signed(end[5] as i8 as isize)? != pc
            {
                return None;
            }
            Some(Self {
                pc: pc as u32,
                tail: tail as u32,
                first: i16::from_be_bytes([code[2], code[3]]),
                last: i16::from_be_bytes([end[2], end[3]]),
            })
        })
    }
}
