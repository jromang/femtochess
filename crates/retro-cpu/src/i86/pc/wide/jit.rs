//! Hot pages of writable DOS code. An image is immutable and shared across
//! takebacks. A snapshot never has to roll the translation cache back: its
//! code bytes are checked on first entry and after a possible write.
use super::super::DosTime;
use super::{
    AUX, CARRY, CS, DIRECTION, OVERFLOW, PARITY, PARITY_TABLE, SIGN, STEP_TICKS as TICKS, Wide,
    Word, ZERO, x32,
};
use crate::rv32::{INSTALL, Linked};
use std::sync::{Arc, Mutex, MutexGuard};

mod emit;
#[cfg(all(test, feature = "jit-check"))]
mod tests;

const PAGE: usize = 512;
const MASK: u32 = PAGE as u32 - 1;
const SLOTS: usize = 2048;
const WARM: u32 = 4096;
const UNKNOWN: u8 = 0;
const VALID: u8 = 1;
const STALE: u8 = 2;

// The LE loader's bases are multiples of 256. Keep a full selector
// alongside the base because different selectors can share a base.
const LE_SHIFT: u32 = 8;
const _: () = {
    let mut i = 0;
    while i < super::le::BASES.len() {
        let base = super::le::BASES[i].1;
        assert!(base & 255 == 0 && base < (1 << 24));
        i += 1;
    }
};

fn uses_le_selectors(pc: &Wide) -> bool {
    matches!(&pc.mode, super::Mode::Flat(ext) if !ext.is_x32())
}

fn load_segments(pc: &Wide, frame: &mut [u32; 23]) {
    for (dst, seg) in frame[frame::SEGMENTS..]
        .iter_mut()
        .zip(super::DATA_SEGMENTS)
    {
        let base = pc.linear(seg, 0);
        *dst = if uses_le_selectors(pc) {
            (base << LE_SHIFT) | u32::from(pc.seg[seg])
        } else {
            base
        };
    }
}

fn restore_segments(pc: &mut Wide, frame: &[u32; 23]) {
    let shift = if pc.width() == Word {
        4
    } else if uses_le_selectors(pc) {
        0
    } else {
        return;
    };
    for (&value, seg) in frame[frame::SEGMENTS..].iter().zip(super::DATA_SEGMENTS) {
        pc.seg[seg] = (value >> shift) as u16;
    }
}

// Keep this local to a run. A takeback can move the clock backwards
// while the translated pages are shared with later positions.
#[derive(Default)]
pub(super) struct Clock {
    expires: u64,
    packed: u32,
}

impl Clock {
    fn limit(&mut self, now: u64, until: u64) -> u64 {
        if now >= self.expires {
            let t = DosTime::at(now);
            self.packed = (u32::from(t.hours_minutes) << 16) | u32::from(t.seconds_hundredths);
            self.expires = now.saturating_add(DosTime::PERIOD - now % DosTime::PERIOD);
        }
        until.min(self.expires)
    }
}

// Linked uses word 16 for a checked dispatch and word 17 for its budget.
// The first eight words follow x86 register order. The next five follow
// the emitter's FLAGS, with parity and overflow evaluated on demand.
mod frame {
    pub(super) const RESULT: usize = 8;
    pub(super) const CARRY: usize = 9;
    pub(super) const OVERFLOW: usize = 10;
    pub(super) const AUX: usize = 11;
    pub(super) const PARITY: usize = 12;
    pub(super) const GOAL: usize = 13;
    pub(super) const DIRECTION: usize = 14;
    pub(super) const IP: usize = 15;
    // Hours occupy bits 24..28 and cannot overlap the input flag.
    pub(super) const KEY_PENDING: u32 = 31;
    pub(super) const ENTRY: usize = 16;
    pub(super) const LEFT: usize = 17;
    pub(super) const SEGMENTS: usize = 18;

    pub(super) const fn offset(word: usize) -> u32 {
        word as u32 * 4
    }
}

// Code pages are relative to CS and need not be physically page-aligned.
// The flag for a page starting in physical bucket i lives at i+1. A store
// can also reach the preceding page, or cross into the following one.
fn marks(bank: usize) -> usize {
    bank.div_ceil(PAGE) + 2
}

pub(super) fn invalidate(checked: &mut [u8], address: u32) {
    if let Some(mark) = checked
        .get_mut(address as usize / PAGE..)
        .and_then(|s| s.first_chunk_mut::<3>())
    {
        *mark = [UNKNOWN; 3];
    }
}

#[derive(Clone, Debug)]
pub(super) struct Shared(Option<Arc<Mutex<Cache>>>);

impl Default for Shared {
    fn default() -> Self {
        Self(
            INSTALL
                .get()
                .map(|_| Arc::new(Mutex::new(Cache::default()))),
        )
    }
}
impl Shared {
    #[cfg(feature = "jit-check")]
    pub(super) fn reference(&self, pc: &Wide) -> Option<Wide> {
        self.0.as_ref()?;
        let mut reference = pc.clone();
        reference.interpret_only();
        Some(reference)
    }
    #[cfg(feature = "jit-check")]
    pub(super) fn disabled() -> Self {
        Self(None)
    }
    pub(super) fn lock(&self) -> Option<MutexGuard<'_, Cache>> {
        self.0
            .as_ref()
            .map(|c| c.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

#[derive(Debug, Default)]
pub(super) struct Cache {
    slots: Vec<Option<Box<Slot>>>,
}

#[derive(Debug, Default, Clone, Copy)]
struct Starts([u32; PAGE / 32]);
impl Starts {
    fn add(&mut self, n: usize) {
        self.0[n / 32] |= 1 << (n % 32);
    }
    fn has(&self, n: usize) -> bool {
        self.0[n / 32] & (1 << (n % 32)) != 0
    }
}

#[derive(Debug, Default)]
struct Slot {
    origin: Option<u32>,
    seen: Starts,
    tried: Starts,
    visits: u32,
    builds: u8,
    image: Option<Page>,
}

#[derive(Debug)]
struct Page {
    code: Linked<0>,
    bank: usize,
    mark_count: usize,
    entries: Starts,
    original: Vec<u8>,
    ip: u32,
}

impl Cache {
    #[cold]
    #[inline(never)]
    fn allocate(&mut self) {
        self.slots.resize_with(SLOTS, || None);
    }

    // Keep allocation and compilation off the path between native pages.
    #[inline(always)]
    fn lookup(&mut self, pc: &mut Wide, cs: u32) -> Option<&mut Page> {
        let ip = pc.ip & !MASK;
        // A far return in 16-bit code can leave high bits in EIP. An X-32
        // negative offset can alias the low memory window.
        if (pc.width() == Word && ip > 65535) || ip >= x32::NEGATIVE {
            return None;
        }
        // Below the X-32 split the code segment has a constant base.
        let base = cs.wrapping_add(ip);
        let offset = (pc.ip & MASK) as usize;
        let index = ((base as usize / PAGE) ^ (base >> 16) as usize) % SLOTS;
        if self.slots.is_empty() {
            self.allocate();
        }
        let slot = self.slots[index].get_or_insert_with(Slot::allocate);
        if slot.origin != Some(base) {
            // Keep a hot image when a rare call hashes to the same slot.
            if slot.image.is_some() {
                return None;
            }
            slot.origin = Some(base);
            slot.seen = Starts::default();
            slot.tried = Starts::default();
            slot.visits = 0;
        }
        let index = base as usize / PAGE + 1;
        if let Some(page) = &slot.image
            && page.entries.has(offset)
            && page.ip == ip
            && page.bank <= pc.ram().len()
            && (pc.checked.len() >= page.mark_count && pc.checked.get(index) == Some(&VALID)
                || page.current(pc, index, base))
        {
            return slot.image.as_mut();
        }
        if slot.tried.has(offset) && slot.image.as_ref().is_none_or(|p| !p.entries.has(offset)) {
            return None;
        }
        slot.seen.add(offset);
        slot.visits = slot.visits.saturating_add(1);
        if slot.builds < 6 && slot.visits >= (WARM << slot.builds.min(2)) {
            slot.compile(pc, base, ip, index);
        }
        None
    }
}

impl Slot {
    #[cold]
    #[inline(never)]
    fn allocate() -> Box<Self> {
        Box::default()
    }

    #[cold]
    #[inline(never)]
    fn compile(&mut self, pc: &mut Wide, base: u32, ip: u32, index: usize) {
        self.visits = 0;
        self.builds += 1;
        self.tried = self.seen;
        if let Some(mark) = pc.checked.get_mut(index) {
            *mark = UNKNOWN;
        }
        self.image = Page::compile(pc, base, ip, &self.seen);
    }
}

impl Page {
    #[inline(never)]
    fn current(&self, pc: &mut Wide, index: usize, base: u32) -> bool {
        if pc.checked.len() < self.mark_count {
            pc.checked.resize(marks(pc.ram().len()), UNKNOWN);
        }
        // The compiler accepted a full page in this bank at this origin.
        if pc.checked[index] == UNKNOWN {
            pc.checked[index] = if pc.ram()[base as usize..].starts_with(&self.original) {
                VALID
            } else {
                STALE
            };
        }
        pc.checked[index] == VALID
    }

    fn compile(pc: &mut Wide, base: u32, ip: u32, seen: &Starts) -> Option<Self> {
        let original = pc.ram().get(base as usize..)?.get(..PAGE)?.to_vec();
        let saved = (pc.ip, pc.start, pc.p);
        let result = emit::compile(pc, base, ip, seen);
        (pc.ip, pc.start, pc.p) = saved;
        match result {
            Ok(Some(compiled)) => Some(Self {
                code: compiled.image.publish_page()?,
                bank: pc.ram().len(),
                mark_count: marks(pc.ram().len()),
                entries: compiled.entries,
                ip,
                original,
            }),
            Ok(None) => None,
            Err(error) => {
                eprintln!("386 JIT: {error}");
                None
            }
        }
    }
}

impl Cache {
    // Neighbouring pages can share the frame until a guard fails, DOS
    // needs control or the instruction budget runs out.
    #[inline(never)]
    pub(super) fn execute(
        &mut self,
        pc: &mut Wide,
        until: u64,
        goal: Option<u32>,
        clock: &mut Clock,
    ) -> bool {
        let mut cs = pc.linear(CS, 0);
        let Some(mut page) = self.lookup(pc, cs) else {
            return false;
        };
        // LAHF emits the fixed bits of a normal x86 flags byte. A
        // guest-supplied interrupt frame can contain other values.
        if (pc.flag(SIGN) && pc.flag(ZERO)) || pc.flags & 0x2a != 2 {
            return false;
        }
        let mut frame = [0; 23];
        frame[..frame::RESULT].copy_from_slice(&pc.r);
        frame[frame::RESULT] = if pc.flag(SIGN) {
            u32::MAX
        } else {
            u32::from(!pc.flag(ZERO))
        };
        frame[frame::CARRY] = u32::from(pc.flag(CARRY));
        frame[frame::OVERFLOW] = u32::from(pc.flag(OVERFLOW)) << 31;
        frame[frame::AUX] = u32::from(pc.flags & AUX);
        frame[frame::PARITY] = u32::from(!pc.flag(PARITY));
        frame[frame::GOAL] = goal.map_or(u32::MAX, |g| g.wrapping_sub(cs));
        frame[frame::DIRECTION] = if pc.flag(DIRECTION) { u32::MAX } else { 1 };
        // A flat-mode INT 21h/2Ch can read the same value throughout
        // this budget. The outer loop still owns the BIOS timer tick.
        let until = if pc.width() == Word {
            until
        } else {
            clock.limit(pc.cycles(), until)
        };
        let budget = (until - pc.cycles()).div_ceil(TICKS) as u32;
        frame[frame::LEFT] = budget;
        load_segments(pc, &mut frame);
        let input = clock.packed | (u32::from(pc.input_pending()) << frame::KEY_PENDING);
        loop {
            let offset = (pc.ip & MASK) as usize;
            // The entry index selects the first instruction. Its IP
            // output slot is available for the time until the epilogue.
            frame[frame::IP] = input;
            frame[frame::ENTRY] = offset as u32 * 4;
            let left = frame[frame::LEFT];
            page.code.enter(
                &mut frame,
                &mut pc.pc.mem.ram[..page.bank],
                &[],
                Some(&mut pc.checked[..page.mark_count]),
            );
            if frame[frame::LEFT] == left {
                if goal != Some(pc.code()) {
                    // Don't keep paying the entry cost for a misaligned operand.
                    page.entries.0[offset / 32] &= !(1 << (offset % 32));
                }
                break;
            }
            pc.ip = frame[frame::IP];
            // Real-mode code reuses the consumed table index for the
            // return selector. A far transfer always ends the region.
            if pc.width() == Word && pc.seg[CS] != frame[frame::ENTRY] as u16 {
                pc.seg[CS] = frame[frame::ENTRY] as u16;
                if pc.seg[CS] == super::BIOS {
                    break;
                }
                cs = pc.linear(CS, 0);
                frame[frame::GOAL] = goal.map_or(u32::MAX, |g| g.wrapping_sub(cs));
            }
            if frame[frame::LEFT] == 0 || pc.ip == frame[frame::GOAL] {
                break;
            }
            let Some(next) = self.lookup(pc, cs) else {
                break;
            };
            page = next;
        }
        if frame[frame::LEFT] == budget {
            return false;
        }
        pc.r.copy_from_slice(&frame[..frame::RESULT]);
        restore_segments(pc, &frame);
        pc.mark(SIGN, frame[frame::RESULT] >> 31 != 0);
        pc.mark(ZERO, frame[frame::RESULT] == 0);
        pc.mark(CARRY, frame[frame::CARRY] != 0);
        pc.mark(DIRECTION, frame[frame::DIRECTION] == u32::MAX);
        pc.mark(OVERFLOW, frame[frame::OVERFLOW] >> 31 != 0);
        pc.mark(AUX, frame[frame::AUX] & u32::from(AUX) != 0);
        pc.mark(PARITY, PARITY_TABLE[frame[frame::PARITY] as u8 as usize]);
        pc.pc.cycles = pc
            .pc
            .cycles
            .saturating_add(u64::from(budget - frame[frame::LEFT]) * TICKS);
        // On a miss the caller executes the pending instruction directly.
        pc.cycles() >= until
            || goal == Some(pc.code())
            || (pc.width() == Word && pc.seg[CS] == super::BIOS)
    }
}
