//! Linked code backend shared by the AVR8, H8, ARM, SPARClite, 386 and 68k translators.
//! The first argument is a 23-word register frame (entry at 16, budget at 17),
//! followed by writable RAM, read-only ROM and a nullable pointer to a
//! borrowed secondary bank, code validity flags or V5 worker handoff. Only the compilers create images. The platform
//! publishes them. Linked validates every call before platform dispatch.
use femtochess_rv32::{Binary, Stats};
#[cfg(any(
    feature = "arm-jit",
    feature = "h8-jit",
    feature = "sparc-jit",
    feature = "i386-jit"
))]
use femtochess_rv32::{Code, Error, Header};
use std::sync::{Arc, OnceLock};

#[cfg(feature = "jit-check")]
#[path = "rv32/tests/host.rs"]
pub mod host;
#[cfg(feature = "rv32-bench")]
mod profile;
mod tier;
#[cfg(feature = "jit-words")]
#[path = "rv32/tests/words.rs"]
pub mod words;
pub(crate) use tier::Seed;
#[cfg(feature = "board-bench")]
pub use tier::replay;
pub use tier::{searching, with_search};

/// Whether the target has the compressed instructions. A PC runs emitted code in the tests alone,
/// where it stands for the board.
pub(crate) const COMPRESSED: bool =
    cfg!(any(target_feature = "c", test, feature = "test-platform"));

/// The translation of a program: what a processor's compiler returns.
#[derive(Debug)]
pub(crate) struct Compiled {
    pub(crate) binary: Binary,
    /// What a second translation needs, if it can be worth its while.
    pub seed: Option<Seed>,
}

impl Compiled {
    /// The image for memories of these extents, for which the code was compiled.
    pub(crate) fn image(self, bounds: Bounds) -> Image {
        Image {
            binary: self.binary,
            bounds,
            plan: self.seed.map(tier::Plan::Warm),
            #[cfg(feature = "i386-jit")]
            address: None,
        }
    }
}

/// The code compressed, unless one of its jumps takes two instructions, which would have to
/// change together.
#[cfg(any(
    feature = "arm-jit",
    feature = "h8-jit",
    feature = "sparc-jit",
    feature = "i386-jit"
))]
pub(crate) fn compacted(code: Code, header: Header) -> Result<Binary, Error> {
    if COMPRESSED && !code.iter().any(|word| word.is_address()) {
        code.finish_compact(header, |_, _| {})
    } else {
        code.finish(header)
    }
}

/// The offsets of consecutive words, from `first` on.
#[cfg(any(
    feature = "arm-jit",
    feature = "h8-jit",
    feature = "m68k-jit",
    feature = "sparc-jit"
))]
pub fn slots(first: u32) -> impl Iterator<Item = u32> {
    (first..).step_by(4)
}

/// The lowest byte of a guest's instruction word, with its sign.
#[cfg(any(feature = "m68k-jit", feature = "h8-jit"))]
pub(crate) fn signed_byte(bits: u32) -> i32 {
    i32::from(bits.to_le_bytes()[0].cast_signed())
}

/// The lowest half of a guest's instruction word, with its sign.
#[cfg(any(feature = "m68k-jit", feature = "h8-jit"))]
pub(crate) fn signed_half(bits: u32) -> i32 {
    let [low, high, ..] = bits.to_le_bytes();
    i32::from(i16::from_le_bytes([low, high]))
}

/// Immutable executable mapping owned by the platform. Snapshots share it.
pub trait Native: Send + Sync + std::fmt::Debug {
    fn enter(&self, call: Call<'_>);
}

/// A checked invocation. Only the CPU adapters can supply a register frame.
#[derive(Debug)]
pub struct Call<'a> {
    frame: &'a mut [u32; 23],
    ram: &'a mut [u8],
    rom: &'a [u8],
    extra: Extra<'a>,
}

#[derive(Debug)]
enum Extra<'a> {
    Bank(Option<&'a mut [u8]>),
    #[cfg(feature = "m68k-jit")]
    V5(&'a crate::bus68k::link::Handoff<'a>),
}

impl<'a> Call<'a> {
    /// Consume the checked frame. The platform owns executable memory and
    /// the unsafe jump. Instrumentation can read the registers on return.
    pub fn dispatch(
        self,
        run: impl FnOnce(*mut u32, *mut u8, *const u8, *mut u8),
    ) -> &'a [u32; 23] {
        run(
            self.frame.as_mut_ptr(),
            self.ram.as_mut_ptr(),
            self.rom.as_ptr(),
            match self.extra {
                Extra::Bank(bank) => bank.map_or(std::ptr::null_mut(), <[u8]>::as_mut_ptr),
                #[cfg(feature = "m68k-jit")]
                Extra::V5(flow) => std::ptr::from_ref(flow).cast_mut().cast(),
            },
        );
        self.frame
    }
}

pub type Entry = unsafe extern "C" fn(*mut u32, *mut u8, *const u8, *mut u8);

/// A writable 386 page is rebuilt from the observed entry points.
/// It has no second translation and needs no promotion state.
#[derive(Debug)]
pub struct Linked<const PROMOTIONS: usize = 1> {
    mapping: Arc<dyn Native>,
    tier: [tier::Tier; PROMOTIONS],
    #[cfg(feature = "rv32-bench")]
    profile: Option<std::sync::Mutex<profile::Profile>>,
    bounds: Bounds,
}

impl<const PROMOTIONS: usize> Linked<PROMOTIONS> {
    #[inline(always)]
    pub(crate) fn enter(
        &self,
        frame: &mut [u32; 23],
        ram: &mut [u8],
        rom: &[u8],
        window: Option<&mut [u8]>,
    ) {
        self.invoke(frame, ram, rom, Extra::Bank(window));
    }

    #[cfg(feature = "m68k-jit")]
    #[inline(always)]
    pub(crate) fn enter_v5(
        &self,
        frame: &mut [u32; 23],
        ram: &mut [u8],
        rom: &[u8],
        flow: &crate::bus68k::link::Handoff<'_>,
    ) {
        if self.bounds.cpu == "68000" && self.bounds.window_bytes == 0 {
            self.invoke(frame, ram, rom, Extra::V5(flow));
        }
    }

    #[inline(always)]
    fn invoke(&self, frame: &mut [u32; 23], ram: &mut [u8], rom: &[u8], extra: Extra<'_>) {
        let window = match &extra {
            Extra::Bank(bank) => bank.as_deref(),
            #[cfg(feature = "m68k-jit")]
            Extra::V5(_) => None,
        };
        // An unchanged budget and zero instructions resume interpretation.
        if self.bounds.accepts(frame[16], ram, rom, window) {
            let start = (frame[16], frame[17]);
            #[cfg(feature = "m68k-jit")]
            let flow = match &extra {
                Extra::V5(flow) => Some(*flow),
                Extra::Bank(_) => None,
            };
            let tier = self.tier.first();
            let (selected, sample) =
                tier.map_or((&self.mapping, false), |t| t.select(start.0, &self.mapping));
            selected.enter(Call {
                frame,
                ram,
                rom,
                extra,
            });
            #[cfg(feature = "m68k-jit")]
            let start = (
                start.0,
                start.1 + flow.map_or(0, crate::bus68k::link::Handoff::extension),
            );
            #[cfg(feature = "rv32-bench")]
            if let Some(profile) = &self.profile
                && tier::searching()
            {
                profile
                    .lock()
                    .expect("no thread should have panicked with the counters")
                    .record(start.1, frame);
            }
            if sample && let Some(tier) = tier {
                tier.sample(self.bounds, start, frame);
            }
        }
    }
}

#[cfg(all(test, feature = "m68k-jit"))]
impl Linked {
    pub(crate) fn stub(mapping: Arc<dyn Native>, bounds: Bounds) -> Self {
        Self {
            mapping,
            bounds,
            tier: [tier::Tier::disabled()],
            #[cfg(feature = "rv32-bench")]
            profile: None,
        }
    }
}

/// Immutable ROMs share both successful compilations and failed attempts
/// with snapshots. Writable 68k text has its own invalidation policy.
#[cfg(any(feature = "h8-jit", feature = "avr-jit", feature = "sparc-jit"))]
#[derive(Clone, Debug, Default)]
pub(crate) struct RomCache(Arc<OnceLock<Option<Arc<Linked>>>>);
#[cfg(any(feature = "h8-jit", feature = "avr-jit", feature = "sparc-jit"))]
impl RomCache {
    pub(crate) fn get(&self, build: impl FnOnce() -> Option<Image>) -> Option<&Arc<Linked>> {
        INSTALL.get()?;
        self.0
            .get_or_init(|| Some(Arc::new(build()?.publish()?)))
            .as_ref()
    }
}

/// The 386 publishes individual pages as the guest runs.
pub const I386: &str = "386";

/// A translation for the platform to publish and run.
///
/// **What the platform may rely on.** [`Compiled::image`] alone makes one, in this crate, out of
/// a [`Binary`], whose words are instructions that a compiler of this crate asked for one by one.
/// Called through [`Linked`], which checks the memories against [`Bounds`] first, the code reads
/// and writes nothing but the frame, the memories of the [`Call`], and its own stack frame: each
/// access to an address of the guest comes after a [`mem_guard`], a 386 range and alignment
/// check, or uses an offset that its compiler checked against the same bounds.
/// It can reach its own instructions, the first translation from a second one, and
/// other live 386 pages via a read-only table owned by the locked translation cache.
/// It restores its caller's registers on return.
/// The tests run it in memories that it cannot leave (`femtochess-rv32-sim`).
///
/// [`mem_guard`]: femtochess_rv32::SideExits::mem_guard
#[derive(Debug)]
pub struct Image {
    binary: Binary,
    bounds: Bounds,
    plan: Option<tier::Plan>,
    #[cfg(feature = "i386-jit")]
    address: Option<u32>,
}

#[cfg(feature = "i386-jit")]
#[derive(Debug)]
pub(crate) struct PageCode {
    pub linked: Linked<0>,
    pub address: Option<u32>,
}

/// Memory extents baked into this image. The call gate must check both
/// before dispatching to a label and before using direct RAM accesses.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub text: u32,
    pub bank: usize,
    pub(crate) window_bytes: usize,
    pub(crate) rom_bytes: usize,
    pub cpu: &'static str,
}

impl Bounds {
    fn accepts(self, pc: u32, ram: &[u8], rom: &[u8], window: Option<&[u8]>) -> bool {
        pc & 1 == 0
            && pc < self.text
            && ram.len() == self.bank
            && ram.as_ptr().addr() & 3 == 0
            && (self.rom_bytes == 0
                || (rom.len() >= self.rom_bytes && rom.as_ptr().addr() & 3 == 0))
            && window.is_none_or(|w| {
                self.window_bytes != 0 && w.len() == self.window_bytes && w.as_ptr().addr() & 1 == 0
            })
    }
}

impl Image {
    pub fn publish(mut self) -> Option<Linked> {
        self.publish_with(|plan| [tier::Tier::new(plan)])
    }

    #[cfg(feature = "i386-jit")]
    pub(crate) fn publish_page(mut self) -> Option<PageCode> {
        if self.plan.is_some() {
            return None;
        }
        Some(PageCode {
            linked: self.publish_with(|_| [])?,
            address: self.address,
        })
    }

    fn publish_with<const N: usize>(
        &mut self,
        tier: impl FnOnce(Option<tier::Plan>) -> [tier::Tier; N],
    ) -> Option<Linked<N>> {
        Some(Linked {
            mapping: INSTALL.get()?(self)?,
            bounds: self.bounds,
            tier: tier(self.plan.take()),
            #[cfg(feature = "rv32-bench")]
            profile: profile::Profile::new(self.bounds),
        })
    }
    /// Optional second code section, allocated alongside the new table.
    pub fn hot_words(&self) -> Option<&[u32]> {
        match &self.plan {
            Some(tier::Plan::Ready(hot)) => Some(hot.words()),
            _ => None,
        }
    }

    /// Reserve space for the optimized code after the prologue when
    /// the platform could not allocate a separate SRAM section.
    pub fn publication_bytes(&self, separate: bool) -> usize {
        size_of_val(self.words())
            + if separate {
                0
            } else {
                self.hot_words().map_or(0, size_of_val)
            }
    }

    /// Resolve addresses exactly once, before publishing any entry point.
    /// The caller retains both immutable mappings throughout execution.
    pub fn bind(&mut self, image: u32, sram: Option<u32>) -> Option<()> {
        #[cfg(feature = "i386-jit")]
        {
            self.address = Some(image);
        }
        match &mut self.plan {
            Some(tier::Plan::Warm(seed)) => seed.link(image, &self.binary),
            Some(tier::Plan::Ready(hot)) => {
                // Without room for the code the first translation goes on alone.
                return hot.install(&mut self.binary, image, sram).ok();
            }
            None => {}
        }
        Some(())
    }
    /// Guest byte offsets redirected by the second compilation.
    #[cfg(feature = "rv32-bench")]
    pub fn optimized_pcs(&self) -> Vec<u32> {
        let Some(tier::Plan::Ready(hot)) = &self.plan else {
            return Vec::new();
        };
        let entries = self.binary.addresses(0).count();
        let stride = self.bounds.text as usize / entries;
        hot.labels()
            .filter_map(|(entry, _)| u32::try_from(entry * stride).ok())
            .collect()
    }
    pub fn optimization(&self) -> Option<&Stats> {
        match &self.plan {
            Some(tier::Plan::Ready(hot)) => Some(&hot.stats),
            _ => None,
        }
    }

    pub fn cpu(&self) -> &'static str {
        self.bounds.cpu
    }
    pub fn words(&self) -> &[u32] {
        self.binary.words()
    }
}

type Install = fn(&mut Image) -> Option<Arc<dyn Native>>;
pub(crate) static INSTALL: OnceLock<Install> = OnceLock::new();

/// Register a platform capable of publishing a whole linked region.
pub fn install_regions(install: Install) {
    let _ = INSTALL.set(install);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "jit-words")]
    mod opcodes;
    #[cfg(feature = "jit-check")]
    mod programs;
    #[cfg(feature = "jit-check")]
    mod sweeps;

    #[test]
    fn checks_entry_and_every_borrowed_bank_before_dispatch() {
        let data = [0u32; 5];
        let bytes = bytemuck::cast_slice::<_, u8>(&data);
        let b = Bounds {
            text: 16,
            bank: 16,
            rom_bytes: 16,
            window_bytes: 16,
            cpu: "test",
        };
        let bank = &bytes[..16];
        let odd = &bytes[1..17];
        assert!(b.accepts(14, bank, bytes, None));
        assert!(b.accepts(0, bank, bank, Some(bank)));
        assert!(!b.accepts(1, bank, bank, None));
        assert!(!b.accepts(16, bank, bank, None));
        assert!(!b.accepts(0, bytes, bank, None));
        assert!(!b.accepts(0, odd, bank, None));
        assert!(!b.accepts(0, bank, odd, None));
        assert!(!b.accepts(0, bank, &bank[..15], None));
        assert!(!b.accepts(0, bank, bank, Some(bytes)));
        assert!(!b.accepts(0, bank, bank, Some(odd)));
        let no_window = Bounds {
            window_bytes: 0,
            ..b
        };
        assert!(!no_window.accepts(0, bank, bank, Some(&[])));
    }
}
