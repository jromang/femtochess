//! What a board does with an image, done on the PC. [`install`] is the `install_regions` of the
//! tests, a [`Mapping`] their `Native`: the emitted code is interpreted, and its first fault panics
//! with the place and the instruction.
//!
//! The memories of a [`Call`] are passed on as the slices that they are. The code sees each at an
//! address below, which has nothing to do with where the PC keeps it: no pointer is followed. The
//! address keeps the slice's own alignment to 16 bytes, for the code looks at it before a vector
//! transfer.

use crate::rv32::{Call, Extra, Image, Native, tier::Plan};
use femtochess_rv32_sim::{Backing, Code, Memory, Section, Segment, call};
use std::cell::Cell;
use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};

// The stack is at 0x1000_0000. Each memory has more room than the largest machine's.
const FRAME: u32 = 0x1100_0000;
const RAM: u32 = 0x2000_0000;
const ROM: u32 = 0x3000_0000;
const BANK: u32 = 0x3800_0000;
/// Where the images go, from the start of the board's PSRAM on.
const IMAGES: u32 = 0x4800_0000;
/// Between two images, at least.
const GAP: u32 = Code::ALIGNMENT;

/// The instructions that a call may take beside those its clocks pay for: entry and exit.
const OVERHEAD: u64 = 4096;
/// The instructions for one clock of the guest, at most.
const PER_CLOCK: u64 = 64;

/// Makes this process's JITs run on the interpreter. A second call changes nothing.
pub fn install() {
    crate::rv32::install_regions(publish);
    crate::jit68k::install(|program, d, ram, rounds| Some(trace::execute(program, d, ram, rounds)));
}

/// How often this thread entered the images of each tier, and the short programs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Entries {
    pub first: u64,
    pub second: u64,
    pub(crate) loops: u64,
}

thread_local! {
    static ENTRIES: Cell<Entries> = const {
        Cell::new(Entries { first: 0, second: 0, loops: 0 })
    };
}

pub fn entries() -> Entries {
    ENTRIES.get()
}

#[derive(Debug)]
struct Mapping {
    code: Code,
    entry: u32,
    cpu: &'static str,
    second: bool,
}

/// The images published so far. An address is never used twice, so that a jump into an image that
/// is gone finds nothing there.
struct Space {
    free: u32,
    sections: Vec<Weak<Section>>,
}

static SPACE: Mutex<Space> = Mutex::new(Space {
    free: IMAGES,
    sections: Vec::new(),
});

// Only 386 near transfers can reach a separately published peer.
// Drop unmaps it even if another mapping still remembers its address.
static PAGES: RwLock<Code> = RwLock::new(Code::paged());

impl Drop for Mapping {
    fn drop(&mut self) {
        if self.cpu == "386" {
            assert!(
                PAGES
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .unmap(self.entry)
            );
        }
    }
}

impl Space {
    fn reserve(&mut self, words: usize) -> u32 {
        let base = self.free;
        let end = base.checked_add(words as u32 * 4 + GAP);
        self.free = end
            .and_then(|end| end.checked_next_multiple_of(GAP))
            .expect("room for one more image");
        base
    }

    fn publish(&mut self, base: u32, words: &[u32]) -> Arc<Section> {
        let section = Arc::new(Section::new(base, words.to_vec()));
        self.sections.retain(|old| old.strong_count() != 0);
        self.sections.push(Arc::downgrade(&section));
        section
    }

    fn at(&self, address: u32) -> Option<Arc<Section>> {
        self.sections
            .iter()
            .filter_map(Weak::upgrade)
            .find(|section| section.contains(address))
    }
}

/// As the board's: the hot code in a section of its own, the addresses resolved once.
fn publish(image: &mut Image) -> Option<Arc<dyn Native>> {
    let mut space = SPACE.lock().unwrap_or_else(PoisonError::into_inner);
    // The table of a second tier still holds the addresses of its first one, where the code goes
    // back for all that is not hot. No other image is within its reach.
    let first = match &image.plan {
        Some(Plan::Ready(_)) => {
            let target = image.binary.table()[0];
            Some(space.at(target).expect("the first tier of a second one"))
        }
        _ => None,
    };
    let hot = image.hot_words().map(<[u32]>::to_vec);
    let hot = hot.map(|words| (space.reserve(words.len()), words));
    let entry = space.reserve(image.words().len());
    image.bind(entry, hot.as_ref().map(|(base, _)| *base))?;
    let second = first.is_some();
    let mut sections = vec![space.publish(entry, image.words())];
    if image.cpu() == "386" {
        PAGES
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .map(Arc::clone(&sections[0]))
            .expect("the simulator reserved a fresh range for this 386 page");
    }
    sections.extend(hot.map(|(base, words)| space.publish(base, &words)));
    sections.extend(first);
    Some(Arc::new(Mapping {
        code: Code::new(sections),
        entry,
        cpu: image.cpu(),
        second,
    }))
}

fn aligned(base: u32, bytes: &[u8]) -> u32 {
    base + (bytes.as_ptr().addr() & 15) as u32
}

fn writable<'a>(name: &'static str, base: u32, bytes: &'a mut [u8]) -> Segment<'a> {
    Segment {
        name,
        base: aligned(base, bytes),
        backing: Backing::Writable(bytes),
    }
}

impl Native for Mapping {
    fn enter(&self, invocation: Call<'_>) {
        let Call {
            frame,
            ram,
            rom,
            extra,
        } = invocation;
        let mut clocks = u64::from((frame[17] as i32).max(0) as u32);
        let mut handoff = None;
        let mut segments = vec![
            writable("ram", RAM, ram),
            writable("frame", FRAME, bytemuck::bytes_of_mut(frame)),
            Segment {
                name: "rom",
                base: aligned(ROM, rom),
                backing: Backing::ReadOnly(rom),
            },
        ];
        match extra {
            Extra::Bank(None) => {}
            Extra::Bank(Some(bank)) => segments.push(writable("bank", BANK, bank)),
            Extra::V5(flow) => {
                clocks += u64::from(flow.limit);
                let (words, shared) = handoff::lend(flow);
                segments.extend(shared);
                handoff = Some((flow, words));
            }
        }
        if let Some((_, words)) = &mut handoff {
            segments.push(writable("handoff", BANK, bytemuck::bytes_of_mut(words)));
        }
        // The segments' addresses are the arguments, in the order of the calling convention.
        let argument = |name| {
            let segment = segments.iter().find(|segment| segment.name == name);
            segment.map_or(0, |segment| segment.base)
        };
        let arguments = [
            argument("frame"),
            argument("ram"),
            argument("rom"),
            argument("bank").max(argument("handoff")),
        ];
        let mut entries = ENTRIES.get();
        entries.first += u64::from(!self.second);
        entries.second += u64::from(self.second);
        ENTRIES.set(entries);
        let limit = OVERHEAD + PER_CLOCK * clocks;
        let memory = Memory::new(segments);
        let pages =
            (self.cpu == "386").then(|| PAGES.read().unwrap_or_else(PoisonError::into_inner));
        let code = pages.as_deref().unwrap_or(&self.code);
        if let Err(trap) = call(code, self.entry, arguments, memory, limit) {
            panic!("{} JIT, {trap}", self.cpu);
        }
        if let Some((flow, words)) = handoff {
            handoff::take_back(flow, &words);
        }
    }
}

/// The V5's mailbox: a structure of the PC, whose pointers are 64 bits wide. The code gets a copy
/// at the same offsets (it takes them from the structure, too) with addresses of its own in the
/// place of the pointers. The two words behind them are the shared ones themselves.
mod handoff {
    use super::{Backing, Segment};
    use crate::bus68k::link::Handoff;
    use std::mem::offset_of;

    const REQUEST: u32 = 0x1300_0000;
    const REPLY: u32 = 0x1400_0000;
    pub(super) type Words = [u32; size_of::<Handoff<'_>>() / 4];

    pub(super) fn lend<'a>(flow: &Handoff<'a>) -> (Words, [Segment<'a>; 2]) {
        let mut words = Words::default();
        for (offset, value) in [
            (offset_of!(Handoff<'_>, request), REQUEST),
            (offset_of!(Handoff<'_>, reply), REPLY),
            (offset_of!(Handoff<'_>, limit), flow.limit),
            (offset_of!(Handoff<'_>, response), flow.response.get()),
            (offset_of!(Handoff<'_>, through), flow.through.get()),
            (offset_of!(Handoff<'_>, target), flow.target.get()),
        ] {
            words[offset / 4] = value;
        }
        let shared = [
            Segment {
                name: "request",
                base: REQUEST,
                backing: Backing::Shared(flow.request),
            },
            Segment {
                name: "reply",
                base: REPLY,
                backing: Backing::Shared(flow.reply),
            },
        ];
        (words, shared)
    }

    pub(super) fn take_back(flow: &Handoff<'_>, words: &Words) {
        flow.response
            .set(words[offset_of!(Handoff<'_>, response) / 4]);
        flow.through
            .set(words[offset_of!(Handoff<'_>, through) / 4]);
        flow.target.set(words[offset_of!(Handoff<'_>, target) / 4]);
    }
}

/// The short programs of closed loops, which have a calling convention of their own.
mod trace {
    use super::{Arc, call, writable};
    use super::{Backing, Code, ENTRIES, FRAME, IMAGES, Memory, OVERHEAD, RAM, Section, Segment};
    use crate::jit68k::{MAX_WORDS, Program, Ram};

    pub(super) fn execute(
        program: &Arc<Program>,
        d: &mut [u32; 8],
        ram: &mut Ram,
        rounds: u32,
    ) -> u32 {
        let code = Section::new(IMAGES, program.words().to_vec());
        let ram = writable("ram", RAM, ram);
        let arguments = [FRAME, ram.base, rounds, 0];
        let d = Segment {
            name: "registers",
            base: FRAME,
            backing: Backing::Writable(bytemuck::bytes_of_mut(d)),
        };
        let limit = OVERHEAD + u64::from(rounds) * MAX_WORDS as u64;
        let code = Code::new(vec![Arc::new(code)]);
        let mut entries = ENTRIES.get();
        entries.loops += 1;
        ENTRIES.set(entries);
        match call(&code, IMAGES, arguments, Memory::new(vec![ram, d]), limit) {
            Ok(extend) => extend,
            Err(trap) => panic!("68k loop, {trap}"),
        }
    }
}
