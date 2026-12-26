//! Linux RV32 bench. Keep the historical 2 KiB per-thread trace limit.
//! Linked regions own a separate RX mapping shared by all their snapshots.
use femtochess_retro::jit68k::{Program, Ram};
use std::cell::RefCell;
use std::sync::Arc;

struct Mapping {
    code: Arc<Program>,
    entry: *mut libc::c_void,
}

impl Mapping {
    fn new(code: &Arc<Program>) -> Self {
        let len = size_of_val(code.words());
        // SAFETY: private anonymous memory, initially writable, then RX.
        // No other thread uses this mapping. QEMU sees the protection change.
        unsafe {
            let entry = libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            );
            assert_ne!(entry, libc::MAP_FAILED);
            entry
                .cast::<u32>()
                .copy_from_nonoverlapping(code.words().as_ptr(), code.words().len());
            assert_eq!(
                libc::mprotect(entry, len, libc::PROT_READ | libc::PROT_EXEC),
                0
            );
            Self {
                code: code.clone(),
                entry,
            }
        }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: this mapping owns the page(s) and no call is in flight.
        unsafe { libc::munmap(self.entry, size_of_val(self.code.words())) };
    }
}

thread_local! {
    static PAGES: RefCell<Vec<Mapping>> = const { RefCell::new(Vec::new()) };
    static CALLS: std::cell::Cell<(u64,u64)> = const { std::cell::Cell::new((0,0)) };
}

pub fn execute(code: &Arc<Program>, d: &mut [u32; 8], ram: &mut Ram, n: u32) -> Option<u32> {
    PAGES.with_borrow_mut(|pages| {
        let entry = if let Some(page) = pages
            .iter()
            .find(|p| Arc::ptr_eq(&p.code, code) || p.code.words() == code.words())
        {
            page.entry
        } else {
            let used: usize = pages.iter().map(|p| p.code.words().len()).sum();
            if used + code.words().len() > 512 {
                return None;
            }
            let page = Mapping::new(code);
            let entry = page.entry;
            pages.push(page);
            entry
        };
        #[cfg(feature = "jit-check")]
        CALLS.with(|count| {
            let (calls, iterations) = count.get();
            count.set((calls + 1, iterations + n as u64));
        });
        // SAFETY: Program's closed emitter produces this ABI and addresses
        // only the two arrays. The page stays borrowed throughout the call.
        unsafe {
            let run: unsafe extern "C" fn(*mut u32, *mut u8, u32) -> u32 =
                std::mem::transmute(entry);
            Some(run(d.as_mut_ptr(), ram.as_mut_ptr(), n))
        }
    })
}

#[cfg(feature = "jit-check")]
thread_local! {
    static REGIONS: RefCell<(u64,u64,Vec<u32>)> = RefCell::new((0,0,vec![0;16384]));
}
#[cfg(feature = "jit-check")]
pub struct Report;

#[cfg(feature = "jit-check")]
impl Drop for Report {
    fn drop(&mut self) {
        PAGES.with_borrow(|pages| {
            eprintln!(
                "{} programs, {} bytes",
                pages.len(),
                pages
                    .iter()
                    .map(|p| size_of_val(p.code.words()))
                    .sum::<usize>()
            )
        });
        let (calls, iterations) = CALLS.get();
        eprintln!("{calls} checked native calls, {iterations} iterations");
        REGIONS.with_borrow(|(runs, insns, exits)| {
            if *runs > 0 {
                eprintln!("{runs} region calls, {insns} instructions checked");
                let mut misses = exits
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| **n != 0)
                    .collect::<Vec<_>>();
                misses.sort_unstable_by_key(|(_, n)| std::cmp::Reverse(**n));
                for (i, n) in misses.into_iter().take(24) {
                    eprintln!("exit +{:04x} {n}", i * 2);
                }
            }
            assert!(calls > 0 || *insns > 0, "no native code exercised");
        });
    }
}

/// Replay the P4 emulator's game, including replacing 2.d4 with 2.Nf3.
#[cfg(feature = "jit-check")]
pub fn game(set: &femtochess_retro::rom::VerifiedSet) {
    use shakmaty::{Chess, Position, uci::UciMove};
    let mut machine = femtochess_retro::machines::engine(set).expect("a machine of the registry");
    let mut history = vec![Chess::default()];
    for (played, expected) in [("e2e4", "e7e5"), ("d2d4", "e5d4"), ("g1f3", "b8c6")] {
        history.truncate(3);
        let mut pos = history.last().unwrap().clone();
        pos.play_unchecked(played.parse::<UciMove>().unwrap().to_move(&pos).unwrap());
        history.push(pos.clone());
        let reply = machine
            .go(&pos, &history, &Default::default())
            .expect("Genius reply")
            .best;
        assert_eq!(
            reply,
            expected.parse::<UciMove>().unwrap().to_move(&pos).unwrap()
        );
        eprintln!("{played} {expected}");
        pos.play_unchecked(reply);
        history.push(pos);
    }
}

#[cfg(feature = "aot")]
unsafe extern "C" {
    fn v11_matches(raw: *const u32, bytes: usize) -> i32;
    fn v11(
        frame: *mut u32,
        ram: *mut u8,
        rom: *const u8,
        hash: *mut u8,
        fallback: femtochess_retro::rv32::Entry,
    );
}

#[derive(Debug)]
struct Region {
    #[cfg(feature = "aot")]
    aot: bool,
    #[cfg(all(feature = "jit-check", feature = "h8"))]
    optimized: Vec<u32>,
    #[cfg(all(feature = "jit-check", feature = "h8"))]
    hits: std::sync::atomic::AtomicUsize,
    addr: *mut libc::c_void,
    size: usize,
}

// SAFETY: the mapping is immutable after publication and owned by the Arc.
unsafe impl Send for Region {}
unsafe impl Sync for Region {}

impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.addr, self.size);
            #[cfg(all(feature = "jit-check", feature = "h8"))]
            if !self.optimized.is_empty() {
                eprintln!(
                    "{} direct tier 2 entries",
                    self.hits.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
        }
    }
}

impl femtochess_retro::rv32::Native for Region {
    fn enter(&self, call: femtochess_retro::rv32::Call<'_>) {
        // SAFETY: this mapping owns the RX image for the whole call.
        let frame = call.dispatch(|frame, ram, rom, window| unsafe {
            #[cfg(all(feature = "jit-check", feature = "h8"))]
            if self.optimized.binary_search(&*frame.add(16)).is_ok() {
                self.hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            let run: femtochess_retro::rv32::Entry = std::mem::transmute(self.addr);
            // The linked object was produced from this exact unrelaxed
            // region. A cold dispatch reuses the normal checked JIT entry.
            #[cfg(feature = "aot")]
            if self.aot {
                return v11(frame, ram, rom, window, run);
            }
            run(frame, ram, rom, window);
        });
        #[cfg(not(feature = "jit-check"))]
        let _ = frame;
        #[cfg(feature = "jit-check")]
        REGIONS.with_borrow_mut(|(runs, insns, exits)| {
            *runs += 1;
            *insns += u64::from(frame[18]);
            if (frame[17] as i32) > 0 && frame[16] < 0x8000 {
                exits[frame[16] as usize / 2] += 1;
            }
        });
    }
}

// The direct LLVM experiment is linked into this Linux binary. Match
// the complete guest text and native layout before using its local edges.
#[cfg(feature = "direct")]
fn direct_image(image: &femtochess_retro::rv32::Image) -> Option<&'static [u8]> {
    let (guest, base, anchor) = image.aot_guest()?;
    image.aot_source()?;
    let expected = include_bytes!(concat!(env!("DIRECT_DIR"), "/compact"));
    let native = include_bytes!(concat!(env!("DIRECT_DIR"), "/direct.bin"));
    let matched = guest == include_bytes!(concat!(env!("DIRECT_DIR"), "/guest"))
        && format!("{base} {anchor}") == include_str!(concat!(env!("DIRECT_DIR"), "/bases"))
        && size_of_val(image.words()) == expected.len()
        && image
            .words()
            .iter()
            .zip(expected.chunks_exact(4))
            .all(|(w, bytes)| w.to_le_bytes() == bytes);
    if std::env::var_os("AOT_REQUIRE").is_some() {
        assert!(matched, "stale direct AOT image");
    }
    if !matched || std::env::var_os("AOT_DISABLE").is_some() {
        return None;
    }
    #[cfg(feature = "jit-check")]
    eprintln!("matched direct 68040 LLVM image");
    Some(native)
}

pub fn region(
    image: &mut femtochess_retro::rv32::Image,
) -> Option<Arc<dyn femtochess_retro::rv32::Native>> {
    if image.optimization().is_some() && std::env::var_os("DECLINE_TIER2").is_some() {
        eprintln!("declined tier 2");
        return None;
    }
    let extra = if std::env::var_os("SKIP_HOT").is_none() {
        image.hot_words().map_or(0, size_of_val)
    } else {
        0
    };
    let main = image.publication_bytes(extra != 0).next_multiple_of(4096);
    #[cfg(feature = "direct")]
    let direct = direct_image(image);
    #[cfg(feature = "direct")]
    let main = main.max(direct.map_or(0, <[u8]>::len).next_multiple_of(4096));
    let size = main + extra;
    #[cfg(feature = "jit-check")]
    eprintln!("linked region {size} bytes");
    unsafe {
        let addr = libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        );
        if addr == libc::MAP_FAILED {
            return None;
        }
        let sram = if extra != 0 {
            let hot = addr.cast::<u8>().add(main).cast::<u32>();
            let src = image.hot_words().unwrap();
            hot.copy_from_nonoverlapping(src.as_ptr(), src.len());
            Some(hot.addr() as u32)
        } else {
            None
        };
        #[cfg(feature = "aot")]
        let aot = image.aot_source().is_some_and(|(raw, _, _)| {
            let matched = v11_matches(raw.as_ptr(), size_of_val(&raw[..])) != 0;
            if std::env::var_os("AOT_REQUIRE").is_some() {
                assert!(matched, "stale AOT object");
            }
            matched && std::env::var_os("AOT_DISABLE").is_none()
        });
        #[cfg(all(feature = "aot", feature = "jit-check"))]
        if aot {
            eprintln!("matched V11 AOT image");
        }
        let region = Region {
            #[cfg(feature = "aot")]
            aot,
            addr,
            size,
            #[cfg(all(feature = "jit-check", feature = "h8"))]
            optimized: image.optimized_pcs(),
            #[cfg(all(feature = "jit-check", feature = "h8"))]
            hits: Default::default(),
        };
        image.bind(addr.addr() as u32, sram)?;
        #[cfg(feature = "h8")]
        if let Some((raw, dispatch, exit)) = image.aot_source()
            && let Some(dir) = std::env::var_os("AOT_CAPTURE")
        {
            let dir = std::path::PathBuf::from(dir);
            if let Some((text, base, anchor)) = image.aot_guest() {
                std::fs::write(dir.join("guest"), text).unwrap();
                std::fs::write(dir.join("bases"), format!("{base} {anchor}")).unwrap();
            }
            for (file, words) in [("raw", &raw[..]), ("compact", image.words())] {
                let bytes: Vec<_> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
                std::fs::write(dir.join(file), bytes).unwrap();
            }
            std::fs::write(
                dir.join("layout"),
                format!("{} {dispatch} {exit}", addr.addr()),
            )
            .unwrap();
        }
        // Unchecked runs reserve stderr for the QEMU phase counters.
        #[cfg(feature = "jit-check")]
        if let Some(stats) = image.optimization() {
            eprintln!("{} tier 2 SRAM {extra} bytes {stats:?}", image.cpu());
        }
        let words = image.words();
        addr.cast::<u32>()
            .copy_from_nonoverlapping(words.as_ptr(), words.len());
        #[cfg(feature = "direct")]
        if let Some(native) = direct {
            addr.cast::<u8>()
                .copy_from_nonoverlapping(native.as_ptr(), native.len());
        }
        (libc::mprotect(addr, size, libc::PROT_READ | libc::PROT_EXEC) == 0)
            .then(|| Arc::new(region) as Arc<_>)
    }
}
