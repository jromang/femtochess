//! Run the V5's independent CPUs in parallel. Each owns its processor, bus
//! and port for the whole run. Only two atomic words cross cores per slice.
//! Snapshots are taken between runs, when the worker has been joined.
use super::{Halt, Link, Machine, Port, Sub};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{
        AtomicU32,
        Ordering::{Acquire, Release},
    },
};
use std::thread::JoinHandle;

type Spawn = fn(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>;
static SPAWN: OnceLock<Spawn> = OnceLock::new();

/// Supply a worker pinned to a different core from the engine thread.
pub fn install_v5_worker(spawn: Spawn) {
    let _ = SPAWN.set(spawn);
}

// Alternating epochs keep a late reader from consuming the previous reply.
// A preliminary request lets the sub CPU start immediately. The final one
// includes any instruction crossing the deadline and the main port's writes.
const EPOCH: u32 = 1 << 31;
const FINAL: u32 = 1 << 30;
const STOP: u32 = u32::MAX;
const READ: u32 = 1 << 25;
const RESET: u32 = 1 << 26;
const WRITE: u32 = 1 << 24;

#[derive(Default)]
#[repr(align(64))]
struct Line(AtomicU32);
#[derive(Default)]
pub(super) struct Exchange {
    request: Line,
    reply: Line,
}
impl Exchange {
    pub(super) fn start(&self, previous: &mut u32, slice: u32) -> u32 {
        // finish already consumed the previous reply. The main thread
        // can alternate locally without re-reading the other core's line.
        *previous ^= EPOCH;
        let epoch = *previous;
        self.request.0.store(epoch | slice, Release);
        epoch
    }
    pub(super) fn finish(&self, epoch: u32, used: u32, port: &Port) -> Link {
        assert!(used <= 0xffff);
        let write = port.wrote.map_or(0, |v| WRITE | (u32::from(v) << 16));
        self.request.0.store(
            epoch
                | FINAL
                | used
                | write
                | if port.read { READ } else { 0 }
                | if port.reset { RESET } else { 0 },
            Release,
        );
        loop {
            let r = self.reply.0.load(Acquire);
            assert_ne!(r, STOP, "V5 worker stopped unexpectedly");
            if r & EPOCH == epoch {
                return Link {
                    to_sub: (r as u8, r & 256 != 0),
                    to_main: ((r >> 9) as u8, r & (1 << 17) != 0),
                };
            }
            std::hint::spin_loop();
        }
    }
    fn serve(&self, sub: &mut Sub, mut now: u64) {
        let mut sub = sub.runner();
        let mut epoch = EPOCH;
        #[cfg(target_os = "espidf")]
        let mut rest = std::time::Instant::now();
        loop {
            let msg = self.request.0.load(Acquire);
            if msg == STOP {
                return;
            }
            if msg & EPOCH != epoch {
                std::hint::spin_loop();
                continue;
            }
            let end = now + u64::from(msg & 0xffff);
            sub.run_to(end);
            if msg & FINAL == 0 {
                while self.request.0.load(Acquire) == msg {
                    std::hint::spin_loop();
                }
                continue;
            }
            let main = Port {
                wrote: (msg & WRITE != 0).then_some((msg >> 16) as u8),
                read: msg & READ != 0,
                ..Port::default()
            };
            if msg & RESET != 0 {
                *sub.reset_until = end + 16_000_000 * 52 / 1000;
            }
            let port = sub.port();
            let link = port.view.merged(&main, port);
            *port = Port {
                view: link,
                ..Port::default()
            };
            let pack = |(v, full): (u8, bool)| u32::from(v) | (u32::from(full) << 8);
            self.reply.0.store(
                epoch | pack(link.to_sub) | (pack(link.to_main) << 9),
                Release,
            );
            now = end;
            epoch ^= EPOCH;
            // Core 0 also hosts the UI, services and a watched idle task.
            #[cfg(target_os = "espidf")]
            if now & 0x3fff < 128 && rest.elapsed().as_millis() >= 250 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                rest = std::time::Instant::now();
            }
        }
    }
}

// Release the other side on early return or unwind.
struct Wake<'a>(&'a Line);
impl Drop for Wake<'_> {
    fn drop(&mut self) {
        self.0.0.store(STOP, Release);
    }
}

impl Machine {
    pub(super) fn run_pair(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(spawn) = SPAWN.get() else {
            return self.run_slices(seconds, stop, None);
        };
        let start = self.cycles;
        let sub = Arc::new(Mutex::new(self.sub.take().expect("V5 sub CPU")));
        let exchange = Arc::new(Exchange::default());
        let worker = exchange.clone();
        let other = sub.clone();
        let task = spawn(Box::new(move || {
            let _wake = Wake(&worker.reply);
            worker.serve(&mut other.lock().expect("V5 sub CPU lock"), start);
        }));
        let result = if let Ok(task) = task {
            let wake = Wake(&exchange.request);
            let result = self.run_slices(seconds, stop, Some(&exchange));
            drop(wake);
            task.join().expect("V5 worker");
            Some(result)
        } else {
            None
        };
        self.sub = Some(
            Arc::into_inner(sub)
                .expect("worker joined")
                .into_inner()
                .expect("V5 sub CPU lock"),
        );
        result.unwrap_or_else(|| self.run_slices(seconds, stop, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{eag68k::Model, follow::Hands};
    use m68k::Processor;
    use shakmaty::{Chess, uci::UciMove};

    fn compare(a: &Machine, b: &Machine) {
        let cpu = |a: &Processor, b: &Processor| match (a, b) {
            (Processor::M68000(l), Processor::M68000(r)) => assert_eq!(l, r),
            _ => unreachable!(),
        };
        cpu(&a.cpu, &b.cpu);
        assert_eq!(a.cycles, b.cycles);
        assert_eq!(a.link, b.link);
        assert!(a.mem.ram == b.mem.ram);
        assert!(*a.hash.lock() == *b.hash.lock());
        let (a, b) = (
            a.sub.as_ref().expect("reference secondary CPU"),
            b.sub.as_ref().expect("parallel secondary CPU"),
        );
        cpu(&a.cpu, &b.cpu);
        assert_eq!(
            (a.cycles, a.next_tick, a.reset_until),
            (b.cycles, b.next_tick, b.reset_until)
        );
        assert_eq!(a.port.view, b.port.view);
        assert!(a.ram == b.ram);
    }

    #[test]
    fn v5_parallel_matches_serial_through_boot_and_search() {
        let Some(dir) = std::env::var_os("FEMTOCHESS_ROMS") else {
            return;
        };
        let Ok(zip) = std::fs::read(std::path::PathBuf::from(dir).join("feagv5.zip")) else {
            return;
        };
        let model = Model::EagV5;
        let image = model.image(&crate::rom::load_set(&zip, "feagv5").expect("V5 ROM"));
        let make = || Machine::new(model, &image);
        let mut serial = make();
        let stop = &|| false;
        let boot = [0.01, 0.07, 0.92];
        for dt in boot {
            serial.run_slices(dt, stop, None).expect("serial slice");
        }
        let pos = Chess::default();
        let m = "b1a3"
            .parse::<UciMove>()
            .expect("Na3")
            .to_move(&pos)
            .expect("legal move");
        serial.play(&pos, m, stop).expect("serial move");
        install_v5_worker(|job| std::thread::Builder::new().spawn(job));
        let mut parallel = make();
        let mut reference = make();
        for dt in boot {
            reference
                .run_slices(dt, stop, None)
                .expect("reference slice");
            parallel.run(dt, stop).expect("parallel slice");
            compare(&reference, &parallel);
        }
        parallel.play(&pos, m, stop).expect("parallel move");
        compare(&serial, &parallel);
        for dt in [0.05, 0.2, 0.25] {
            serial.run_slices(dt, stop, None).expect("serial slice");
            parallel.run(dt, stop).expect("parallel slice");
            compare(&serial, &parallel);
        }
        assert!(parallel.run(0.5, &|| true).is_err());
        assert!(parallel.sub.is_some());
    }
}
