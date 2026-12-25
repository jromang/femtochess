//! Linked code backend shared by the AVR8, H8, SPARClite and 68k translators. The first
//! argument is a 23-word register frame (PC at 16, remaining clocks at 17),
//! followed by writable RAM, read-only ROM and a nullable pointer to a
//! borrowed secondary bank or V5 worker handoff. Only the compilers create images. The platform
//! publishes them. Linked validates every call before platform dispatch.
use std::sync::{Arc, OnceLock};

pub(crate) mod compact;
#[cfg(any(
    feature = "m68k-jit",
    feature = "h8-jit",
    feature = "sparc-jit",
    feature = "arm-jit"
))]
pub(crate) mod exits;
pub(crate) mod hot;
mod ir;
mod optimize;
#[cfg(feature = "rv32-bench")]
mod profile;
mod tier;
#[cfg(feature = "board-bench")]
pub use tier::replay;
#[cfg(feature = "m68k-jit")]
pub(crate) use tier::searching;
pub use tier::with_search;
#[cfg(any(feature = "m68k-jit", feature = "h8-jit", feature = "avr-jit"))]
pub(crate) type Compiled = (Vec<u32>, Option<tier::Plan>);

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
    V5(&'a crate::eag68k::Handoff<'a>),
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
                Extra::Bank(bank) => bank.map_or(std::ptr::null_mut(), |w| w.as_mut_ptr()),
                #[cfg(feature = "m68k-jit")]
                Extra::V5(flow) => std::ptr::from_ref(flow).cast_mut().cast(),
            },
        );
        self.frame
    }
}

pub type Entry = unsafe extern "C" fn(*mut u32, *mut u8, *const u8, *mut u8);

#[derive(Debug)]
pub(crate) struct Linked {
    mapping: Arc<dyn Native>,
    tier: tier::Tier,
    #[cfg(feature = "rv32-bench")]
    profile: Option<std::sync::Mutex<profile::Profile>>,
    bounds: Bounds,
}

impl Linked {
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
        flow: &crate::eag68k::Handoff<'_>,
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
            let (selected, sample) = self.tier.select(start.0, &self.mapping);
            selected.enter(Call {
                frame,
                ram,
                rom,
                extra,
            });
            #[cfg(feature = "m68k-jit")]
            let start = (start.0, start.1 + flow.map_or(0, |f| f.extension()));
            #[cfg(feature = "rv32-bench")]
            if let Some(profile) = &self.profile
                && tier::searching()
            {
                profile
                    .lock()
                    .expect("JIT exit counters")
                    .record(start.1, frame);
            }
            if sample {
                self.tier.sample(self.bounds, start, frame);
            }
        }
    }

    #[cfg(all(test, feature = "m68k-jit"))]
    pub(crate) fn stub(mapping: Arc<dyn Native>, bounds: Bounds) -> Self {
        Self {
            mapping,
            bounds,
            tier: tier::Tier::disabled(),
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

/// Only the region compiler can construct an executable image.
#[derive(Debug)]
pub struct Image(
    pub(crate) Vec<u32>,
    pub(crate) Bounds,
    pub(crate) Option<tier::Plan>,
);

/// Memory extents baked into this image. The call gate must check both
/// before dispatching to a label and before using direct RAM accesses.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub(crate) text: u32,
    pub(crate) bank: usize,
    pub(crate) window_bytes: usize,
    pub(crate) rom_bytes: usize,
    pub(crate) cpu: &'static str,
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
    pub(crate) fn publish(mut self) -> Option<Linked> {
        if self.0.is_empty() {
            return None;
        }
        Some(Linked {
            mapping: INSTALL.get()?(&mut self)?,
            bounds: self.1,
            tier: tier::Tier::new(self.2),
            #[cfg(feature = "rv32-bench")]
            profile: profile::Profile::new(self.1),
        })
    }
    /// Optional second code section, allocated alongside the new table.
    pub fn hot_words(&self) -> Option<&[u32]> {
        match &self.2 {
            Some(tier::Plan::Ready(hot)) => Some(&hot.words),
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
        match &mut self.2 {
            Some(tier::Plan::Warm(seed)) => seed.link(image, &self.0),
            Some(tier::Plan::Ready(hot)) => {
                let base = image.wrapping_add(hot.base);
                let address = if let Some(addr) = sram {
                    addr
                } else {
                    let at = image.wrapping_add(size_of_val(self.0.as_slice()) as u32);
                    self.0.try_reserve_exact(hot.words.len()).ok()?;
                    self.0.extend_from_slice(&hot.words);
                    at
                };
                for slot in &mut self.0[hot.table.clone()] {
                    *slot = slot.wrapping_sub(base);
                }
                for &(slot, offset) in &hot.labels {
                    self.0[slot] = address.wrapping_sub(base).wrapping_add(offset);
                }
            }
            None => {}
        }
        Some(())
    }
    /// Guest byte offsets redirected by the second compilation.
    #[cfg(feature = "rv32-bench")]
    pub fn optimized_pcs(&self) -> Vec<u32> {
        if let Some(tier::Plan::Ready(hot)) = &self.2 {
            let stride = self.1.text / hot.table.len() as u32;
            return hot
                .labels
                .iter()
                .map(|(i, _)| (i - hot.table.start) as u32 * stride)
                .collect();
        }
        Vec::new()
    }
    pub fn optimization(&self) -> Option<&ir::Stats> {
        match &self.2 {
            Some(tier::Plan::Ready(hot)) => Some(&hot.stats),
            _ => None,
        }
    }

    pub fn cpu(&self) -> &'static str {
        self.1.cpu
    }
    pub fn words(&self) -> &[u32] {
        &self.0
    }
}

type Install = fn(&mut Image) -> Option<Arc<dyn Native>>;
pub(crate) static INSTALL: OnceLock<Install> = OnceLock::new();

/// Register a platform capable of publishing a whole linked region.
pub fn install_regions(install: Install) {
    let _ = INSTALL.set(install);
}

pub(crate) fn jal(delta: i32) -> u32 {
    let v = delta as u32;
    0x6f | (v & 0x100000) << 11 | (v & 0x7fe) << 20 | (v & 0x800) << 9 | (v & 0xff000)
}

/// RV32 instruction encodings shared by the guest register allocators.
pub(crate) trait Emitter {
    fn emit(&mut self, w: u32);
    fn i(&mut self, op: u32, d: u32, s: u32, k: u32) {
        self.emit(op | d << 7 | s << 15 | k << 20)
    }
    fn add(&mut self, d: u32, s: u32, t: u32) {
        self.i(0x33, d, s, t)
    }
    fn sub(&mut self, d: u32, s: u32, t: u32) {
        self.i(0x40000033, d, s, t)
    }
    fn imm(&mut self, d: u32, s: u32, k: u32) {
        self.i(0x13, d, s, k)
    }
    fn mov(&mut self, d: u32, s: u32) {
        if d != s {
            self.imm(d, s, 0)
        }
    }
    fn li(&mut self, d: u32, k: u32) {
        let hi = k.wrapping_add(2048) & !4095;
        if hi != 0 {
            self.emit(hi | d << 7 | 0x37)
        }
        if hi == 0 || k & 4095 != 0 {
            self.imm(d, if hi == 0 { 0 } else { d }, k)
        }
    }
    fn store(&mut self, s: u32, at: u32, off: u32, size: u32) {
        self.emit(0x23 | size << 12 | s << 20 | at << 15 | (off & 31) << 7 | (off & 0xfe0) << 20)
    }
    /// Fold the misalignment bits into the page number. Comparing the
    /// result with a valid page checks alignment and bounds together.
    #[cfg(any(feature = "arm-jit", feature = "m68k-jit", feature = "sparc-jit"))]
    fn aligned_page(&mut self, out: u32, addr: u32, shift: u32, align: u32) {
        debug_assert!(align <= shift && shift < 32);
        let source = if align == 0 {
            addr
        } else {
            self.i(0x5013, out, addr, 0x600 | align); // rori
            out
        };
        self.i(0x5013, out, source, shift - align);
    }
    fn skip(&mut self, cc: u32, a: u32, b: u32, words: u32) {
        self.emit(0x63 | cc << 12 | a << 15 | b << 20 | ((words + 1) * 4) << 7)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[cfg(feature = "jit-check")]
    mod games;
    #[cfg(feature = "jit-check")]
    pub(crate) mod host;
    #[cfg(feature = "jit-check")]
    mod programs;
    #[cfg(feature = "jit-check")]
    mod sweeps;
    #[cfg(all(
        feature = "m68k-jit",
        feature = "h8-jit",
        feature = "avr-jit",
        feature = "sparc-jit",
        feature = "arm-jit"
    ))]
    mod words;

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
