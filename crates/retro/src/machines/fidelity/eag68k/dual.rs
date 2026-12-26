//! Run the V5's independent CPUs in parallel. Each owns its processor, bus
//! and port for the whole run. Only two atomic words cross cores per slice.
//! Snapshots are taken between runs, when the worker has been joined.
use super::{Halt, Link, Machine, Port, Sub};
#[cfg(feature = "m68k-jit")]
use crate::cpu::bus68k::link::Handoff;
use crate::cpu::bus68k::link::{self, EPOCH, FINAL, LINK_SLICE, NEXT, STOP, Wait};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{
        AtomicU32,
        Ordering::{Acquire, Relaxed, Release},
        fence,
    },
};
use std::thread::JoinHandle;

type Spawn = fn(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>;
static SPAWN: OnceLock<Spawn> = OnceLock::new();

/// Supply a worker pinned to a different core from the engine thread.
pub fn install_v5_worker(spawn: Spawn) {
    let _ = SPAWN.set(spawn);
}

#[derive(Default)]
#[repr(align(64))]
struct Line(AtomicU32);
impl Line {
    // On RV32 an acquire load executes a fence even when a poll misses.
    // Pair the release with one acquire fence after seeing the new word.
    #[inline]
    fn wait(&self, epoch: u32) -> u32 {
        #[cfg(feature = "bench-waits")]
        let start = crate::cpu::waits::stamp();
        loop {
            let msg = self.0.load(Relaxed);
            if msg == STOP || msg & EPOCH == epoch {
                fence(Acquire);
                #[cfg(feature = "bench-waits")]
                crate::cpu::waits::record(2, start, 0);
                return msg;
            }
            std::hint::spin_loop();
        }
    }
}
#[derive(Default)]
pub(super) struct Exchange {
    request: Line,
    reply: Line,
}

/// Whether the second processor goes round in `wait`: it is in the loop, and what the loop tests
/// lets it go on.
fn goes_round(wait: Wait, sub: &super::SubRun<'_>) -> bool {
    let Some((pc, a5)) = sub.cpu.rom_pc_a5(sub.bus.rom) else {
        return false;
    };
    if pc != wait.pc && pc != wait.pc + 6 && pc != wait.tail {
        return false;
    }
    let byte = |disp: i16| {
        sub.bus.ram.get(
            a5.wrapping_add_signed(i32::from(disp))
                .wrapping_sub(sub.bus.ram_base) as usize,
        )
    };
    byte(wait.first).is_some_and(|&b| b < 128) && byte(wait.last).is_some_and(|&b| b >= 128)
}

/// Keep every main-CPU boundary. Delay only unobservable worker requests
/// until a port action, interrupt or return to the caller. The worker
/// executes the same guest instructions before merging the next change.
#[derive(Default)]
pub(super) struct Cursor {
    epoch: u32,
    quiet: u32,
    deferred: u32,
    started: bool,
    promised: bool,
}
#[cfg(test)]
thread_local! {
    static STARTS: std::cell::Cell<(u32, u32)> = const { std::cell::Cell::new((0, 0)) };
}

impl Cursor {
    /// Return the clocks already exchanged and those of the final slice
    /// that the scheduler must still publish. Decline before executing
    /// anything when the normal single-slice path is required.
    #[cfg(feature = "m68k-jit")]
    #[inline(never)]
    pub(super) fn run_primary(
        &mut self,
        w: &Exchange,
        cpu: &mut crate::cpu::bus68k::Slices<'_>,
        bus: &mut crate::cpu::bus68k::Bus68k<'_>,
        link: Link,
        available: u64,
    ) -> Option<(u32, u32)> {
        // Leave a full final slice for the scheduler and bound the time
        // between cancellation checks even when no I/O interrupts the run.
        let mut limit = available.saturating_sub(u64::from(LINK_SLICE)).min(1024) as u32;
        let previous = if self.started {
            if self.deferred != 0 {
                return None;
            }
            (self.epoch ^ EPOCH) | link.0
        } else {
            // Every skipped start, including the last one, must still be
            // strictly inside the quiet interval proved by the worker.
            limit = limit.min(self.quiet.saturating_sub(self.deferred + LINK_SLICE + 1));
            Handoff::DEFERRED
        };
        if limit < LINK_SLICE {
            return None;
        }
        let flow = Handoff {
            request: &w.request.0,
            reply: &w.reply.0,
            limit,
            response: previous.into(),
            through: 0.into(),
            target: LINK_SLICE.into(),
            #[cfg(feature = "bench-waits")]
            timing: Default::default(),
        };
        let used = cpu.run_private(bus, LINK_SLICE, &flow)?;
        let through = flow.through.get();
        let prefix = used - through;
        if through != 0 {
            let io = bus.device::<super::Io>();
            io.base += u64::from(through);
            if self.started {
                let reply = flow.response.get();
                self.epoch = reply & EPOCH;
                let (view, quiet) = Exchange::decode(reply);
                self.quiet = quiet;
                self.promised = quiet == 0;
                io.port.view = view;
                bus.pins.ipl = io.ipl();
                self.start(w, LINK_SLICE);
                if view != link || quiet != 0 {
                    // The JIT returned before starting the promised slice.
                    // Re-sample interrupts and status before the next opcode.
                    debug_assert_eq!(prefix, 0);
                    return Some((through, cpu.run(bus, LINK_SLICE)));
                }
            } else {
                self.deferred += through;
            }
        }
        let last = if prefix < LINK_SLICE {
            cpu.finish_private(bus, prefix, LINK_SLICE)
        } else {
            prefix
        };
        Some((through, last))
    }

    pub(super) fn start(&mut self, w: &Exchange, slice: u32) {
        self.started = self.deferred + slice >= self.quiet;
        if self.started {
            self.epoch ^= EPOCH;
            #[cfg(test)]
            {
                let (starts, saved) = STARTS.get();
                STARTS.set((starts + 1, saved + u32::from(self.promised)));
            }
            if self.promised {
                debug_assert_eq!(slice, LINK_SLICE);
                debug_assert_eq!(self.deferred, 0);
            } else {
                w.request
                    .0
                    .store(self.epoch | (self.deferred + slice), Release);
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        w: &Exchange,
        used: u32,
        port: &Port,
        drain: bool,
        next: bool,
    ) -> Link {
        self.deferred += used;
        if !self.started {
            if self.deferred < self.quiet && !drain && port.actions == 0 {
                return port.view;
            }
            self.epoch ^= EPOCH;
        }
        let (link, quiet) = w.finish(self.epoch, std::mem::take(&mut self.deferred), port, next);
        self.promised = next && quiet == 0;
        self.quiet = quiet;
        link
    }
}

impl Exchange {
    fn finish(&self, epoch: u32, used: u32, port: &Port, next: bool) -> (Link, u32) {
        assert!(used <= 0xffff);
        let flags = if next { NEXT } else { 0 };
        self.request
            .0
            .store(epoch | FINAL | flags | used | port.actions, Release);
        Self::decode(self.reply.wait(epoch))
    }

    fn decode(r: u32) -> (Link, u32) {
        assert_ne!(r, STOP, "V5 worker stopped unexpectedly");
        (Link(r & link::VIEW), ((r >> 18) & 0x1fff) * 4)
    }
    #[cfg(feature = "m68k-jit")]
    #[inline]
    fn run_promised(
        &self,
        sub: &mut super::SubRun<'_>,
        now: &mut u64,
        epoch: &mut u32,
        link: Link,
    ) {
        const SLICE: u64 = LINK_SLICE as u64;
        let until = sub.next_tick.saturating_sub(*now);
        if *sub.cycles < *now + SLICE
            && until >= 2 * SLICE
            && *sub.reset_until <= *sub.cycles
            && sub.bus.pins.ipl == 0
        {
            // Reserve room for the NEXT promise itself. Bound each native
            // stay so the worker continues to service its watchdog.
            let flow = Handoff {
                request: &self.request.0,
                reply: &self.reply.0,
                limit: (until - SLICE).min(4096) as u32,
                response: (*epoch | link.0).into(),
                through: 0.into(),
                target: LINK_SLICE.into(),
                #[cfg(feature = "bench-waits")]
                timing: Default::default(),
            };
            let left = (*now + SLICE - *sub.cycles) as u32;
            *sub.cycles += u64::from(sub.cpu.run_private(&mut sub.bus, left, &flow).unwrap_or(0));
            *now += u64::from(flow.through.get());
            *epoch = flow.response.get() & EPOCH;
        }
    }

    fn serve(&self, sub: &mut Sub, mut now: u64) {
        let mut sub = sub.runner();
        let mut epoch = EPOCH;
        #[cfg(target_os = "espidf")]
        let mut rest = std::time::Instant::now();
        #[cfg(target_os = "espidf")]
        let mut check_at = now + 0x4000;
        loop {
            let msg = self.request.wait(epoch);
            if msg == STOP {
                return;
            }
            let end = now + u64::from(msg & 0xffff);
            // The six instructions in Wait take 12+8+20+10+12+10
            // clocks. Only coalesced requests can contain multiple laps.
            // Keep a full final lap for flags, prefetch and exact deadlines.
            const LAP: u64 = 72;
            let available = end.min(*sub.next_tick).saturating_sub(*sub.cycles);
            if available >= 2 * LAP
                && *sub.reset_until <= *sub.cycles
                && sub.bus.pins.ipl == 0
                && !sub.port().view.full(link::TO_SUB)
                && sub.wait.is_some_and(|w| goes_round(w, &sub))
            {
                *sub.cycles += (available / LAP - 1) * LAP;
            }
            sub.run_to(end);
            if msg & FINAL == 0 {
                #[cfg(feature = "bench-waits")]
                let start = crate::cpu::waits::stamp();
                while self.request.0.load(Relaxed) == msg {
                    std::hint::spin_loop();
                }
                #[cfg(feature = "bench-waits")]
                crate::cpu::waits::record(2, start, 0);
                continue;
            }
            let main = Port {
                actions: msg & link::ACTIONS,
                ..Port::default()
            };
            if msg & link::RESET != 0 {
                *sub.reset_until = end + 16_000_000 * 52 / 1000;
            }
            let port = sub.port();
            let link = port.view.merged(&main, port);
            *port = Port {
                view: link,
                ..Port::default()
            };
            // The spare 13 bits encode a conservative horizon in units of
            // four clocks. STOP can never be produced by this 16K timer.
            let quiet = if *sub.reset_until > end {
                (*sub.reset_until - end).min(0x4000)
            } else if !link.full(link::TO_SUB)
                && sub.bus.pins.ipl == 0
                && sub.wait.is_some_and(|w| goes_round(w, &sub))
            {
                sub.next_tick.saturating_sub(end).min(0x4000)
            } else {
                0
            };
            self.reply
                .0
                .store(epoch | link.0 | ((quiet as u32 / 4) << 18), Release);
            now = end;
            epoch ^= EPOCH;
            // Core 0 also hosts the UI, services and a watched idle task.
            // A chain can cross a sampling boundary between scheduler visits.
            #[cfg(target_os = "espidf")]
            if now >= check_at {
                check_at = now + 0x4000;
                if rest.elapsed().as_millis() >= 250 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    rest = std::time::Instant::now();
                }
            }
            // Keep writes private until the next final request. A quiet
            // worker stays parked so the main CPU can coalesce requests.
            // If the final count is already in the mailbox, consume it
            // directly. Running the promised prefix first would require
            // another native call just for the overshooting instruction.
            if msg & NEXT != 0 && quiet < 4 && self.request.0.load(Relaxed) & EPOCH != epoch {
                #[cfg(feature = "m68k-jit")]
                self.run_promised(&mut sub, &mut now, &mut epoch, link);
                sub.run_to(now + u64::from(LINK_SLICE));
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
        let sub = Arc::new(Mutex::new(
            self.sub
                .take()
                .expect("a V5 always has its second CPU between two runs"),
        ));
        let exchange = Arc::new(Exchange::default());
        let worker = exchange.clone();
        let other = sub.clone();
        #[cfg(feature = "m68k-jit")]
        let searching = crate::cpu::rv32::searching();
        let task = spawn(Box::new(move || {
            let _wake = Wake(&worker.reply);
            let serve = || {
                worker.serve(
                    &mut other
                        .lock()
                        .expect("the worker should not panic while it runs the second CPU"),
                    start,
                );
                #[cfg(feature = "bench-waits")]
                crate::cpu::waits::collect(1);
            };
            #[cfg(feature = "m68k-jit")]
            if searching {
                return crate::cpu::rv32::with_search(serve);
            }
            serve();
        }));
        let result = if let Ok(task) = task {
            let wake = Wake(&exchange.request);
            #[cfg(feature = "bench-waits")]
            crate::cpu::waits::reset();
            let result = self.run_slices(seconds, stop, Some(&exchange));
            drop(wake);
            task.join().expect("the worker should not panic");
            #[cfg(feature = "bench-waits")]
            crate::cpu::waits::collect(0);
            Some(result)
        } else {
            None
        };
        self.sub = Some(
            Arc::into_inner(sub)
                .expect("the joined worker has dropped its share")
                .into_inner()
                .expect("the worker should not panic while it runs the second CPU"),
        );
        result.unwrap_or_else(|| self.run_slices(seconds, stop, None))
    }
}

#[cfg(any(test, feature = "rv32-bench"))]
impl Machine {
    fn compare_v5(a: &Machine, b: &Machine) {
        use m68k::Processor;
        let cpu = |a: &Processor, b: &Processor| match (a, b) {
            (Processor::M68000(l), Processor::M68000(r)) => assert_eq!(l, r),
            _ => unreachable!(),
        };
        cpu(&a.cpu, &b.cpu);
        assert_eq!(a.cycles, b.cycles);
        assert_eq!(a.link, b.link);
        assert_eq!(a.irq, b.irq);
        assert_eq!(a.io.matrix, b.io.matrix);
        assert_eq!(
            (a.io.select, a.io.seg, a.io.leds),
            (b.io.select, b.io.seg, b.io.leds)
        );
        assert_eq!(a.mem.ram, b.mem.ram);
        assert_eq!(a.mem.nvram, b.mem.nvram);
        assert_eq!(*a.hash.lock(), *b.hash.lock());
        let (a, b) = (
            a.sub
                .as_ref()
                .expect("the reference should be a V5, with a second CPU"),
            b.sub
                .as_ref()
                .expect("the parallel machine should be a V5, with a second CPU"),
        );
        cpu(&a.cpu, &b.cpu);
        assert_eq!(
            (a.cycles, a.next_tick, a.reset_until),
            (b.cycles, b.next_tick, b.reset_until)
        );
        assert_eq!(a.port.view, b.port.view);
        assert_eq!(a.ram, b.ram);
    }

    /// Replay one V5 run serially and on two threads in a fresh process.
    /// The bench installs the RV32 code publisher before calling this.
    pub fn check_v5_pair(set: &crate::rom::VerifiedSet) {
        use crate::{
            eag68k::Model,
            follow::{Clocked, Hands},
        };
        use shakmaty::{Chess, uci::UciMove};
        assert!(
            SPAWN.get().is_none(),
            "serial reference needs a fresh process"
        );
        let model = Model::EagV5;
        let make = || Machine::new(model, set);
        let mut serial = make();
        assert!(
            serial
                .sub
                .as_ref()
                .expect("the worker should not panic")
                .wait
                .is_some()
        );
        let stop = &|| false;
        let boot = [0.01, 0.07, 0.92];
        for dt in boot {
            serial
                .run_slices(dt, stop, None)
                .expect("the serial machine should not halt");
        }
        let pos = Chess::default();
        let m = "b1a3"
            .parse::<UciMove>()
            .expect("b1a3 is a move in UCI")
            .to_move(&pos)
            .expect("1.Na3 is legal");
        serial
            .play(&pos, m, stop)
            .expect("the serial machine should take 1.Na3");
        install_v5_worker(|job| std::thread::Builder::new().spawn(job));
        #[cfg(test)]
        STARTS.set((0, 0));
        let mut parallel = make();
        let mut reference = make();
        for dt in boot {
            reference
                .run_slices(dt, stop, None)
                .expect("the reference should not halt");
            parallel
                .run(dt, stop)
                .expect("the parallel machine should not halt");
            Self::compare_v5(&reference, &parallel);
        }
        parallel
            .play(&pos, m, stop)
            .expect("the parallel machine should take 1.Na3");
        Self::compare_v5(&serial, &parallel);
        for dt in [0.05, 0.2, 0.25] {
            serial
                .run_slices(dt, stop, None)
                .expect("the serial machine should not halt");
            parallel
                .run(dt, stop)
                .expect("the parallel machine should not halt");
            Self::compare_v5(&serial, &parallel);
        }
        // The native primary checks cancellation between bounded chains.
        // Match the exact guest clock where both CPUs came to rest.
        let polls = std::cell::Cell::new(0);
        let result = parallel.run(0.5, &|| {
            polls.set(polls.get() + 1);
            polls.get() == 37
        });
        assert_eq!(result, Err(Halt::Stopped));
        let elapsed = parallel.cycles - serial.cycles;
        let dt = (elapsed as f64 + 0.5) / model.clock() as f64;
        serial
            .run_slices(dt, stop, None)
            .expect("the serial machine should reach the stop");
        Self::compare_v5(&serial, &parallel);
        serial
            .run_slices(0.05, stop, None)
            .expect("the serial machine should go on after the stop");
        parallel
            .run(0.05, stop)
            .expect("the parallel machine should go on after the stop");
        Self::compare_v5(&serial, &parallel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simultaneous_reads_observe_the_old_bytes_and_keep_the_last_writes() {
        for value in 0..=255u8 {
            let mut main = Port::default();
            let mut sub = Port::default();
            main.write(value);
            sub.write(!value);
            let link = Link::default().merged(&main, &sub);
            assert_eq!(link.0 & !link::VIEW, 0);
            let mut main = Port {
                view: link,
                actions: 0,
            };
            let mut sub = main;
            assert_eq!((main.main_status(), sub.status()), (1, 1));
            main.actions |= link::RESET;
            main.write(value);
            main.write(!value);
            assert_eq!(sub.read(link::TO_SUB), value);
            sub.write(value);
            assert_eq!(main.read(link::TO_MAIN), !value);
            assert_eq!(main.actions & link::RESET, link::RESET);
            assert_eq!(main.actions & !link::ACTIONS, 0);
            let next = sub.view.merged(&main, &sub);
            assert_eq!(link.merged(&main, &sub), next);
            let mut main = Port {
                view: next,
                actions: 0,
            };
            let mut sub = main;
            assert_eq!((main.main_status(), sub.status()), (1, 1));
            assert_eq!(main.read(link::TO_MAIN), value);
            assert_eq!(sub.read(link::TO_SUB), !value);
            let empty = Port {
                view: next.merged(&main, &sub),
                actions: 0,
            };
            assert_eq!((empty.main_status(), empty.status()), (2, 2));
        }
    }

    #[test]
    fn quiet_slices_drain_on_port_activity_or_an_early_stop() {
        for action in [link::READ, link::WRITE | (0x53 << 16), link::RESET, 0] {
            let exchange = Exchange::default();
            let mut cursor = Cursor {
                quiet: 1024,
                ..Cursor::default()
            };
            cursor.start(&exchange, 64);
            cursor.finish(&exchange, 66, &Port::default(), false, true);
            assert_eq!(exchange.request.0.load(Acquire), 0);

            let port = Port {
                actions: action,
                ..Port::default()
            };
            cursor.start(&exchange, 64);
            exchange.reply.0.store(EPOCH, Release);
            cursor.finish(&exchange, 70, &port, action == 0, false);
            assert_eq!(
                exchange.request.0.load(Acquire),
                EPOCH | FINAL | 136 | action
            );
            assert_eq!(cursor.deferred, 0);
        }
    }

    #[test]
    fn promised_slice_needs_only_a_final_message() {
        let w = Exchange::default();
        let mut c = Cursor::default();
        let port = Port::default();
        c.start(&w, LINK_SLICE);
        w.reply.0.store(EPOCH, Release);
        c.finish(&w, 68, &port, false, true);
        let first = EPOCH | FINAL | NEXT | 68;
        assert_eq!(w.request.0.load(Acquire), first);
        c.start(&w, LINK_SLICE);
        assert_eq!(w.request.0.load(Acquire), first);
        w.reply.0.store(0, Release);
        c.finish(&w, 72, &port, false, false);
        assert_eq!(w.request.0.load(Acquire), FINAL | 72);
        c.start(&w, 10);
        assert_eq!(w.request.0.load(Acquire), EPOCH | 10);
    }

    #[test]
    #[ignore = "needs the ROMs"]
    fn v5_parallel_matches_serial_through_boot_and_search() {
        let zip = femtochess_test_support::rom_archive("feagv5");
        let rom = crate::rom::load_set(&zip, "feagv5").expect("V5 ROM");
        Machine::check_v5_pair(&rom);
        let (starts, saved) = STARTS.get();
        eprintln!("V5 preliminary requests avoided {saved}/{starts}");
        assert!(saved > 0 && saved < starts);
    }
}
