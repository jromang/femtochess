//! Single-threaded Linux RV32 bench. Use one RX mapping per entry and the P4's 2 KiB code budget.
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
pub fn game(set: &[u8]) {
    use femtochess_retro::modular::{Model, Modular};
    use shakmaty::{Chess, Position, uci::UciMove};
    let mut machine = Modular::new(Model::Gen32, set, "NORML 01");
    let mut history = vec![Chess::default()];
    for (played, expected) in [("e2e4", "e7e5"), ("d2d4", "e5d4"), ("g1f3", "b8c6")] {
        history.truncate(3);
        let mut pos = history.last().unwrap().clone();
        pos.play_unchecked(played.parse::<UciMove>().unwrap().to_move(&pos).unwrap());
        history.push(pos.clone());
        let reply = machine
            .find_within(&pos, &history, 10., &|| false)
            .expect("Genius reply");
        assert_eq!(
            reply,
            expected.parse::<UciMove>().unwrap().to_move(&pos).unwrap()
        );
        eprintln!("{played} {expected}");
        pos.play_unchecked(reply);
        history.push(pos);
    }
}

#[derive(Debug)]
struct Region {
    bounds: femtochess_retro::rv32::Bounds,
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
        }
    }
}

impl femtochess_retro::rv32::Native for Region {
    fn enter(
        &self,
        frame: &mut [u32; 23],
        ram: &mut [u8],
        rom: &[u8],
        window: Option<&mut [u8; 32768]>,
    ) {
        self.bounds.check(frame[16], ram, rom);
        unsafe {
            let f: unsafe extern "C" fn(*mut u32, *mut u8, *const u8, *mut u8) =
                std::mem::transmute(self.addr);
            f(
                frame.as_mut_ptr(),
                ram.as_mut_ptr(),
                rom.as_ptr(),
                window.map_or(std::ptr::null_mut(), |w| w.as_mut_ptr()),
            );
        }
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

pub fn region(
    image: &femtochess_retro::rv32::Image,
) -> Option<Arc<dyn femtochess_retro::rv32::Native>> {
    let words = image.words();
    let size = size_of_val(words);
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
        let image = Region {
            addr,
            size,
            bounds: image.bounds(),
        };
        addr.cast::<u32>()
            .copy_from_nonoverlapping(words.as_ptr(), words.len());
        (libc::mprotect(addr, size, libc::PROT_READ | libc::PROT_EXEC) == 0)
            .then(|| Arc::new(image) as Arc<_>)
    }
}
