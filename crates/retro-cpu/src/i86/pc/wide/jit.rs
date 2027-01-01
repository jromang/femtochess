//! Hot pages of writable DOS code. An image is immutable and shared across
//! takebacks. A snapshot never has to roll the translation cache back: its
//! code bytes are checked on first entry and after a possible write.
use super::super::DosTime;
use super::super::marks::{PAGE, UNKNOWN, count as marks};
use super::{
    AUX, CARRY, CS, DIRECTION, Halt, OVERFLOW, PARITY, PARITY_TABLE, SIGN, STEP_TICKS as TICKS,
    Wide, Word, ZERO, x32,
};
use crate::rv32::{INSTALL, PageCode};
use std::sync::{Arc, Mutex, MutexGuard};

mod emit;
#[cfg(all(test, feature = "jit-check"))]
mod tests;

const ENTRY_BYTES: u32 = size_of::<u16>() as u32;
// The final opcode can extend into the next page. Invalidation covers
// two physical buckets, including when CS is not page-aligned.
const TEXT_BYTES: usize = PAGE + super::MAX_INSTRUCTION - 1;
const MASK: u32 = PAGE as u32 - 1;
const SLOTS: usize = 2048;
const WARM: u32 = 4096;
// A single uninterrupted run longer than the page must revisit code.
// Leave part of the 1,024-step time slice to execute the translation.
const LOOP_STEPS: u32 = 768;
const MAX_BUILDS: u8 = 6;

// Each physical bucket has one validation byte. A match for one way
// says nothing about the other's source bytes. The complemented value
// records a mismatch until the next write or change of snapshot.
#[derive(Clone, Copy, Debug)]
#[repr(u8)]
enum Way {
    Primary = 1,
    Secondary = 2,
}

// Flat segment bases are multiples of 256. Keep a full selector
// alongside the base because different selectors can share a base.
const BASE_SHIFT: u32 = 8;
const fn check_bases(bases: &[(u16, u32)]) {
    let mut i = 0;
    while i < bases.len() {
        let base = bases[i].1;
        assert!(base & 255 == 0 && base < (1 << 24));
        i += 1;
    }
}
const _: () = check_bases(&super::le::BASES);
const _: () = check_bases(&x32::BASES);
const _: () = check_bases(&[(0, x32::CODE)]);

// LE applications normally keep the data and stack selectors flat. Check
// both bases at dispatch and leave selector changes to the interpreter so
// a chain of native pages can use the offsets directly.
fn flat_data(pc: &Wide) -> bool {
    matches!(&pc.mode, super::Mode::Flat(ext) if !ext.is_x32())
}

fn load_segments(pc: &Wide, frame: &mut [u32; 23]) {
    for (dst, seg) in frame[frame::SEGMENTS..]
        .iter_mut()
        .zip(super::DATA_SEGMENTS)
    {
        let base = pc.linear(seg, 0);
        *dst = if pc.width() == Word {
            base
        } else {
            // Virtua's unaligned graphics selector is interpreted. Its
            // low address byte must not overwrite the selector itself.
            ((base & !255) << BASE_SHIFT) | u32::from(pc.seg[seg])
        };
    }
}

fn restore_segments(pc: &mut Wide, frame: &[u32; 23]) {
    let shift = if pc.width() == Word { 4 } else { 0 };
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
    fn input(&self, pc: &Wide) -> u32 {
        // Real-mode INT pushes the full flags word. The high bits other
        // than DF and OF stay constant throughout a translated region.
        if pc.width() == Word {
            u32::from(pc.flags & !(0xff | DIRECTION | OVERFLOW))
        } else {
            self.packed | (u32::from(pc.input_pending()) << frame::KEY_PENDING)
        }
    }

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
    pub(super) const SIGN_PARITY: usize = 12;
    // Word regions derive these flags from RESULT, freeing this slot
    // for the 64 KiB banks visited between calls to the dispatcher.
    pub(super) const WORD_BANKS: usize = SIGN_PARITY;
    pub(super) const GOAL: usize = 13;
    pub(super) const DIRECTION: usize = 14;
    pub(super) const IP: usize = 15;
    // Hours occupy bits 24..28 and cannot overlap the input flag.
    pub(super) const KEY_PENDING: u32 = 31;
    pub(super) const ENTRY: usize = 16;
    pub(super) const LEFT: usize = 17;
    pub(super) const SEGMENTS: usize = 18;

    pub(super) fn segment(seg: usize) -> Option<usize> {
        super::super::DATA_SEGMENTS
            .iter()
            .position(|&s| s == seg)
            .map(|i| SEGMENTS + i)
    }

    pub(super) const fn offset(word: usize) -> u32 {
        word as u32 * 4
    }
}

// All pages in a chain must agree on which bits live in the native
// registers. Snapshots inherit the layout together with the cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Registers {
    Full,
    Words,
}

#[derive(Clone, Debug)]
pub(super) struct Shared {
    cache: Option<Arc<Mutex<Cache>>>,
    registers: Registers,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            cache: INSTALL
                .get()
                .map(|_| Arc::new(Mutex::new(Cache::default()))),
            registers: Registers::Full,
        }
    }
}
impl Shared {
    #[cfg(feature = "jit-check")]
    pub(super) fn reference(&self, pc: &Wide) -> Option<Wide> {
        self.cache.as_ref()?;
        let mut reference = pc.clone();
        reference.interpret_only();
        Some(reference)
    }
    #[cfg(feature = "jit-check")]
    pub(super) fn disabled() -> Self {
        Self {
            cache: None,
            registers: Registers::Full,
        }
    }
    pub(super) fn lock(&self) -> Option<MutexGuard<'_, Cache>> {
        self.cache
            .as_ref()
            .map(|c| c.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

/// Entry offsets that recur across training games. The masks carry no
/// guest bytes or native code. All decoding uses the live machine's RAM.
#[derive(Debug)]
pub struct HotPage {
    pub segment: u16,
    pub ip: u32,
    pub starts: [u32; PAGE / 32],
}

pub fn recording_profile() -> bool {
    cfg!(all(feature = "jit-check", feature = "board-bench"))
        && option_env!("FEMTOCHESS_JIT_TRAIN") == Some("1")
}

impl Wide {
    /// Prefer 16-bit native registers for MZ programs that rarely use
    /// 386 overrides. Select the layout before publishing any pages.
    pub fn load_word_registers(files: Arc<[super::File]>) -> Result<Self, Halt> {
        let mut pc = Self::load(files)?;
        pc.jit.registers = Registers::Words;
        Ok(pc)
    }

    /// Hints sorted by code segment and page IP for this executable.
    pub fn compilation_profile(&self, pages: &'static [HotPage]) {
        if !recording_profile()
            && let Some(mut cache) = self.jit.lock()
        {
            cache.profile = pages;
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Cache {
    profile: &'static [HotPage],
    slots: Vec<Option<Box<Slot>>>,
    links: Links,
}

// Each address belongs to a mapping in slots. The cache lock spans the
// entire call, and compile removes the old link before releasing a mapping.
// Only the read-only argument of the native call exposes these words.
#[derive(Debug, Default)]
struct Links(Vec<[u32; 4]>);

impl Links {
    const COUNT: usize = 256;
    const STRIDE: usize = size_of::<[u32; 4]>();
    // The first row carries a conservative end address for all translated
    // text, including pages that have been displaced from the near table.
    const HEADER: usize = 1;
    const BYTES: usize = (Self::HEADER + Self::COUNT) * Self::STRIDE;

    fn include_text(&mut self, base: u32) {
        self.0[0][0] = self.0[0][0].max(base.saturating_add(TEXT_BYTES as u32));
    }

    fn text_end(&self) -> usize {
        self.0[0][0] as usize
    }

    fn row(&mut self, ip: u32) -> &mut [u32; 4] {
        &mut self.0[Self::HEADER + ip as usize / PAGE % Self::COUNT]
    }

    fn record(&mut self, page: &Page, base: u32) {
        if let Some(address) = page.code.address {
            // A near transfer skips the prologue. Only the destination
            // text must fit in the caller's bank, including the final
            // instruction's spill. Reserve two low bits for the way.
            if let Some(end) = base.checked_add(TEXT_BYTES as u32 + 3) {
                *self.row(page.ip) = [page.ip, base, (end & !3) | page.way as u32, address];
            }
        }
    }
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

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum StopCheck {
    #[default]
    Dispatch,
    Instruction,
}

#[derive(Debug, Default)]
struct Slot {
    origin: Option<u32>,
    stop: StopCheck,
    seen: Starts,
    tried: Starts,
    heat: u32,
    builds: u8,
    image: Option<Page>,
}

#[derive(Debug)]
struct Page {
    code: PageCode,
    bank: usize,
    mark_count: usize,
    way: Way,
    entries: Starts,
    ranges: Vec<std::ops::Range<usize>>,
    original: Vec<u8>,
    ip: u32,
}

struct Ready<'a> {
    page: &'a mut Page,
    links: &'a Links,
}

impl Ready<'_> {
    fn enter(&mut self, pc: &mut Wide, frame: &mut [u32; 23]) -> bool {
        if pc.jit.registers == Registers::Words {
            // Use the live frame here. A previous region may have changed
            // a selector before the interpreter sees the result.
            if self.links.text_end() >= self.page.bank {
                return false;
            }
            for seg in [super::DS, super::SS] {
                let Some(slot) = frame::segment(seg) else {
                    return false;
                };
                let base = frame[slot];
                // Offset FFFFh must allow both bytes of a word.
                if base as usize >= self.page.bank.saturating_sub(1 << u16::BITS) {
                    return false;
                }
                frame[frame::WORD_BANKS] |= 1 << (base >> u16::BITS);
            }
        }
        self.page.code.linked.enter(
            frame,
            &mut pc.pc.mem.ram[..self.page.bank],
            bytemuck::cast_slice(&self.links.0),
            Some(&mut pc.pc.mem.marks.tags[..self.page.mark_count]),
        );
        true
    }
}

enum Lookup<'a> {
    Ready(Ready<'a>),
    Warming(&'a mut Slot),
    Interpret,
}

impl Cache {
    #[cold]
    #[inline(never)]
    fn allocate(&mut self) {
        self.slots.resize_with(SLOTS, || None);
        self.links.0.resize(Links::HEADER + Links::COUNT, [0; 4]);
    }

    // Keep allocation and compilation off the path between native pages.
    #[inline(always)]
    fn lookup(&mut self, pc: &mut Wide, cs: u32, goal: Option<u32>) -> Lookup<'_> {
        let ip = pc.ip & !MASK;
        // A far return in 16-bit code can leave high bits in EIP. An X-32
        // negative offset can alias the low memory window.
        if (pc.width() == Word && ip > 65535) || ip >= x32::NEGATIVE {
            return Lookup::Interpret;
        }
        // Below the X-32 split the code segment has a constant base.
        let base = cs.wrapping_add(ip);
        let offset = (pc.ip & MASK) as usize;
        let index = ((base as usize / PAGE) ^ (base >> 16) as usize) % SLOTS;
        if self.slots.is_empty() {
            self.allocate();
        }
        // Different real-mode segments can place two code pages in
        // the same physical bucket. Separate them even while warming
        // up, or a far call can reset both visit counts on every trip.
        let way = if self.slots[index].as_ref().is_some_and(|s| {
            s.origin.is_some_and(|other| {
                other != base && (s.image.is_some() || other & !MASK == base & !MASK)
            })
        }) {
            Way::Secondary
        } else {
            Way::Primary
        };
        let index = match way {
            Way::Primary => index,
            Way::Secondary => index ^ (SLOTS / 2),
        };
        let slot = self.slots[index].get_or_insert_with(Slot::allocate);
        if slot.origin != Some(base) {
            // Keep a hot image when a rare call hashes to the same slot.
            if slot.image.is_some() {
                return Lookup::Interpret;
            }
            slot.origin = Some(base);
            slot.stop = StopCheck::Dispatch;
            slot.seen = Starts::default();
            slot.tried = Starts::default();
            slot.heat = 0;
            if !self.profile.is_empty() && slot.builds == 0 {
                slot.seed(self.profile, pc.seg[CS], ip);
            }
        }
        let index = base as usize / PAGE + 1;
        // A loop inside a page can only hit the driver's stopping address
        // if that address lies in this page. Rebuild once if a later run
        // introduces such a stop, then keep checking even if it moves.
        if slot.stop == StopCheck::Dispatch
            && goal.is_some_and(|at| at.wrapping_sub(base) < PAGE as u32)
        {
            if slot.builds >= MAX_BUILDS {
                return Lookup::Interpret;
            }
            slot.stop = StopCheck::Instruction;
            if slot.image.is_some() {
                slot.compile(pc, base, ip, index, way, &mut self.links);
            }
        }
        if let Some(page) = &slot.image
            && page.entries.has(offset)
            && page.ip == ip
            && page.bank <= pc.native_limit()
            && (pc.pc.mem.marks.tags.len() >= page.mark_count
                && pc.pc.mem.marks.tags.get(index) == Some(&(page.way as u8))
                || page.current(pc, index))
        {
            self.links.record(page, base);
            return slot.image.as_mut().map_or(Lookup::Interpret, |page| {
                Lookup::Ready(Ready {
                    page,
                    links: &self.links,
                })
            });
        }
        // No more builds are possible, so batch misses within this page.
        if slot.builds == MAX_BUILDS {
            return Lookup::Warming(slot);
        }
        // A DOS allocation can put a formerly unreachable operand in RAM.
        // Existing hits can use the smaller bank until repeated misses
        // trigger recompilation with the larger bounds.
        if slot.tried.has(offset)
            && slot
                .image
                .as_ref()
                .is_none_or(|p| p.bank >= pc.native_limit() && !p.entries.has(offset))
        {
            return Lookup::Interpret;
        }
        slot.seen.add(offset);
        slot.heat = slot.heat.saturating_add(1);
        if slot.heat < slot.threshold() {
            return Lookup::Warming(slot);
        }
        slot.compile(pc, base, ip, index, way, &mut self.links);
        Lookup::Interpret
    }
}

impl Slot {
    #[inline(never)]
    fn seed(&mut self, profile: &[HotPage], segment: u16, ip: u32) {
        if let Ok(index) = profile.binary_search_by_key(&(segment, ip), |p| (p.segment, p.ip)) {
            // Still sample a short path to pick up entry points specific to
            // this game. Later builds use the normal back-off and checks.
            self.seen = Starts(profile[index].starts);
            self.heat = WARM - 128;
        }
    }

    fn threshold(&self) -> u32 {
        WARM << self.builds.min(2)
    }

    // A branch can expose an untranslated loop in an otherwise hot
    // page. Reuse its slot until we reach an offset considered by the
    // last build, where normal dispatch must check the existing image.
    fn warm(
        &mut self,
        pc: &mut Wide,
        cs: u32,
        until: u64,
        goal: Option<u32>,
    ) -> Result<bool, Halt> {
        let segment = pc.seg[CS];
        let page = pc.ip & !MASK;
        let stop_ip = goal.map(|at| at.wrapping_sub(cs));
        let last = (self.threshold() - 1).min(self.heat + LOOP_STEPS - 1);
        let exhausted = self.builds == MAX_BUILDS;
        // A miss at a translated offset means the image itself failed
        // validation. Rechecking it at every instruction is expensive on
        // self-modifying pages. Interpret until the next dispatch boundary,
        // where lookup can validate the image again.
        let entry = (pc.ip & MASK) as usize;
        let usable = self.image.as_ref().filter(|p| !p.entries.has(entry));
        loop {
            pc.warm_step(cs)?;
            pc.pc.cycles = pc.cycles().saturating_add(TICKS);
            let offset = (pc.ip & MASK) as usize;
            if pc.cycles() >= until
                || pc.flag(super::TRAP)
                || pc.activity == super::Activity::WaitingForInterrupt
                || pc.seg[CS] != segment
                || pc.ip & !MASK != page
                || stop_ip == Some(pc.ip)
            {
                return Ok(true);
            }
            if exhausted {
                if usable.is_some_and(|p| p.entries.has(offset)) {
                    return Ok(true);
                }
                continue;
            }
            if self.tried.has(offset) {
                return Ok(true);
            }
            if self.heat == last {
                // Dispatch must still check the next entry and the build limit.
                self.heat = self.threshold() - 1;
                return Ok(true);
            }
            self.seen.add(offset);
            self.heat += 1;
        }
    }

    #[cold]
    #[inline(never)]
    fn allocate() -> Box<Self> {
        Box::default()
    }

    #[cold]
    #[inline(never)]
    fn compile(
        &mut self,
        pc: &mut Wide,
        base: u32,
        ip: u32,
        index: usize,
        way: Way,
        links: &mut Links,
    ) {
        if let Some(old) = &self.image {
            *links.row(old.ip) = [0; 4];
        }
        self.heat = 0;
        self.builds += 1;
        self.tried = self.seen;
        #[cfg(all(feature = "jit-check", feature = "board-bench"))]
        if recording_profile() {
            eprintln!("I386PAGE {:x} {:x} {:x?}", pc.seg[CS], ip, self.seen.0);
        }
        if let Some(mark) = pc.pc.mem.marks.tags.get_mut(index) {
            *mark = UNKNOWN;
        }
        self.image = Page::compile(pc, base, ip, &self.seen, way, self.stop);
        if self.image.is_some() {
            links.include_text(base);
        }
    }
}

impl Page {
    #[inline(never)]
    fn current(&self, pc: &mut Wide, index: usize) -> bool {
        let mem = &mut pc.pc.mem;
        if mem.marks.tags.len() < self.mark_count && !mem.marks.ensure(mem.ram.len(), UNKNOWN) {
            return false;
        }
        let tags = &mut mem.marks.tags;
        // DOS programs can keep changing data beside the translated text.
        let tag = self.way as u8;
        if tags[index] != tag && tags[index] != !tag {
            let mut original = self.original.as_slice();
            tags[index] = if self.ranges.iter().all(|span| {
                let (expected, rest) = original.split_at(span.len());
                original = rest;
                mem.ram.get(span.clone()) == Some(expected)
            }) {
                tag
            } else {
                !tag
            };
        }
        tags[index] == tag
    }

    fn compile(
        pc: &mut Wide,
        base: u32,
        ip: u32,
        seen: &Starts,
        way: Way,
        stop: StopCheck,
    ) -> Option<Self> {
        if (base & MASK) as usize + TEXT_BYTES > 2 * PAGE {
            return None;
        }
        pc.ram()
            .get(..pc.native_limit())?
            .get(base as usize..)?
            .get(..PAGE)?;
        let saved = (pc.ip, pc.start, pc.p);
        let result = emit::compile(pc, base, ip, seen, stop);
        (pc.ip, pc.start, pc.p) = saved;
        match result {
            Ok(Some(mut compiled)) => {
                let mut original =
                    Vec::with_capacity(compiled.source.iter().map(ExactSizeIterator::len).sum());
                for span in &mut compiled.source {
                    span.start = (base as usize).checked_add(span.start)?;
                    span.end = (base as usize).checked_add(span.end)?;
                    original.extend_from_slice(pc.ram().get(span.clone())?);
                }
                Some(Self {
                    code: compiled.image.publish_page()?,
                    bank: pc.native_limit(),
                    mark_count: marks(pc.native_limit()),
                    way,
                    entries: compiled.entries,
                    ip,
                    ranges: compiled.source,
                    original,
                })
            }
            Ok(None) => None,
            Err(error) => {
                eprintln!("386 JIT: {error}");
                None
            }
        }
    }
}

#[inline]
fn load_flags(pc: &Wide, frame: &mut [u32; 23]) -> bool {
    // Guest interrupt frames can disagree with the fixed bits emitted by LAHF.
    if pc.flags & 0x2a != 2 {
        return false;
    }
    frame[frame::RESULT] = u32::from(!pc.flag(ZERO));
    frame[frame::CARRY] = u32::from(pc.flag(CARRY));
    frame[frame::OVERFLOW] = u32::from(pc.flag(OVERFLOW)) << 31;
    frame[frame::AUX] = u32::from(pc.flags & AUX);
    frame[frame::SIGN_PARITY] = (u32::from(pc.flag(SIGN)) << 31) | u32::from(!pc.flag(PARITY));
    if pc.jit.registers == Registers::Words {
        // A zero result is non-negative and has even parity. SAHF,
        // bit scans and interrupt frames can break that relationship.
        if pc.flag(ZERO) && frame[frame::SIGN_PARITY] != 0 {
            return false;
        }
        // Bit eight distinguishes non-zero with a zero parity byte.
        frame[frame::RESULT] = frame[frame::SIGN_PARITY] | (frame[frame::RESULT] << 8);
        frame[frame::WORD_BANKS] = 0;
    }
    true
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
    ) -> Result<bool, Halt> {
        if flat_data(pc) && (pc.linear(super::DS, 0) != 0 || pc.linear(super::SS, 0) != 0) {
            return Ok(false);
        }
        let mut cs = pc.linear(CS, 0);
        let mut ready = match self.lookup(pc, cs, goal) {
            Lookup::Warming(slot) => return slot.warm(pc, cs, until, goal),
            Lookup::Interpret => return Ok(false),
            Lookup::Ready(ready) => ready,
        };
        let mut frame = [0; 23];
        if !load_flags(pc, &mut frame) {
            return Ok(false);
        }
        frame[..frame::RESULT].copy_from_slice(&pc.r);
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
        let input = clock.input(pc);
        loop {
            let offset = (pc.ip & MASK) as usize;
            // The IP output slot also carries the mode-specific input.
            frame[frame::IP] = input;
            frame[frame::ENTRY] = offset as u32 * ENTRY_BYTES;
            let left = frame[frame::LEFT];
            if !ready.enter(pc, &mut frame) {
                break;
            }
            if frame[frame::LEFT] == left {
                if goal != Some(pc.code()) {
                    // Don't keep paying the entry cost for a misaligned operand.
                    ready.page.entries.0[offset / 32] &= !(1 << (offset % 32));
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
            let Lookup::Ready(next) = self.lookup(pc, cs, goal) else {
                break;
            };
            ready = next;
        }
        if frame[frame::LEFT] == budget {
            return Ok(false);
        }
        pc.r.copy_from_slice(&frame[..frame::RESULT]);
        restore_segments(pc, &frame);
        if pc.jit.registers == Registers::Words {
            pc.pc.mem.marks.compare_segments(frame[frame::WORD_BANKS]);
            frame[frame::SIGN_PARITY] = frame[frame::RESULT];
        }
        pc.mark(SIGN, frame[frame::SIGN_PARITY] >> 31 != 0);
        pc.mark(ZERO, frame[frame::RESULT] == 0);
        pc.mark(CARRY, frame[frame::CARRY] != 0);
        pc.mark(DIRECTION, frame[frame::DIRECTION] == u32::MAX);
        pc.mark(OVERFLOW, frame[frame::OVERFLOW] >> 31 != 0);
        pc.mark(AUX, frame[frame::AUX] & u32::from(AUX) != 0);
        pc.mark(
            PARITY,
            PARITY_TABLE[frame[frame::SIGN_PARITY] as u8 as usize],
        );
        pc.pc.cycles = pc
            .pc
            .cycles
            .saturating_add(u64::from(budget - frame[frame::LEFT]) * TICKS);
        // On a miss the caller executes the pending instruction directly.
        Ok(pc.cycles() >= until
            || goal == Some(pc.code())
            || (pc.width() == Word && pc.seg[CS] == super::BIOS))
    }
}
