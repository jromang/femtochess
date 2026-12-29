//! The board's threads: which core, which priority, how large a stack, and where.
//!
//! The first core is the application's, with the drivers and the network's services. The second is
//! the engines': one at work keeps it busy, and its idle task does not run then. The sizes are
//! guesses until the board tells its stacks' high-water marks.
//!
//! A stack in PSRAM costs nothing of the scarce internal RAM, but its thread never writes the flash:
//! ESP-IDF turns the caches off meanwhile, and the stack goes with them. The board checks it before
//! each write.

use std::ffi::CStr;

use femtochess_platform::ThreadClass;

const KB: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Core {
    /// The application's.
    First,
    /// The engines'.
    Second,
}

/// Where a stack is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    Internal,
    Psram,
}

/// What the firmware's build decides of its threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    /// Gaia's own stack.
    pub gaia_stack: usize,
    /// An L2 cache of 256 KB takes another 128 KB of internal RAM, and Ethernet's DMA buffers leave
    /// too little in one piece for the engines' stacks.
    pub large_l2: bool,
}

/// A thread of the board's own. The application's are [`ThreadClass`]'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    /// The screen, the session, the card, the small engines built: Slint's drawing, a machine's ROM
    /// unpacked. It writes the flash: the NVS, a new firmware.
    App,
    /// The fonts and tables unpacked while the drivers start, then gone.
    Assets,
    /// The Ethernet port's start, then gone.
    Ethernet,
    /// Improv Serial on the USB console.
    Improv,
    /// The `pie-check` build alone: the engines' kernels checked on the engines' core.
    KernelCheck,
    /// The microphones read, for the voice recorder.
    Microphones,
    /// The emulator's build alone: one request and one query. In PSRAM: a board has no such thread,
    /// and its services find the internal RAM that this one would take from theirs.
    NetworkCheck,
    /// The C6 module, Wi-Fi and Bluetooth LE brought up, then gone: what ESP-IDF's and
    /// `esp-idf-svc`'s Wi-Fi calls need, a scan's records.
    Radio,
    /// It keeps the secrets in the flash for the services, whose stacks are in PSRAM
    /// ([`crate::secrets`]).
    Secrets,
    /// The samples to the codec (a chunk of frames, 2 KB, and of samples, 0.5 KB), the amplifier.
    /// Above the application and the e-board's reader, below the USB drivers' tasks, so that the
    /// application's drawing does not starve the codec of samples (the DMA holds 64 ms).
    Sound,
    /// The touch panel read, its touches queued for the application: above it, so that the panel is
    /// read while the application works. The I2C driver's transactions, the log.
    Touch,
    /// The second processor of a vintage machine, beside its engine.
    VintageWorker,
}

/// What a thread is started with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: &'static CStr,
    /// `None`: either.
    pub core: Option<Core>,
    pub priority: u8,
    /// In bytes.
    pub stack: usize,
    pub memory: Memory,
    /// The name of the threads that this one starts, which take its core, its priority and its
    /// memory, their stacks of their own sizes.
    pub children: Option<&'static CStr>,
}

impl Settings {
    const fn new(
        name: &'static CStr,
        core: Option<Core>,
        priority: u8,
        stack: usize,
        memory: Memory,
    ) -> Settings {
        Settings {
            name,
            core,
            priority,
            stack,
            memory,
            children: None,
        }
    }

    /// Whether the thread is let to the flash's driver.
    pub const fn reaches_flash(&self) -> bool {
        matches!(self.memory, Memory::Internal)
    }
}

const FIRST: Option<Core> = Some(Core::First);
const SECOND: Option<Core> = Some(Core::Second);
const INTERNAL: Memory = Memory::Internal;
const PSRAM: Memory = Memory::Psram;

/// The core and priority of ESP-IDF's own settings for threads (`CONFIG_PTHREAD_TASK_*`). The stack
/// is for TLS, a handshake taking some 6 KB under the application's own frames.
const fn service(name: &'static CStr) -> Settings {
    Settings::new(name, None, 5, 16 * KB, PSRAM)
}

impl Build {
    const fn engines(&self) -> Memory {
        if self.large_l2 { PSRAM } else { INTERNAL }
    }

    pub const fn driver(&self, driver: Driver) -> Settings {
        match driver {
            // 5 is ESP-IDF's default for threads. 54 KB deep at the most on the board, in a game
            // with the tutor.
            Driver::App => Settings::new(c"app", FIRST, 5, 80 * KB, INTERNAL),
            Driver::Assets => Settings::new(c"assets", SECOND, 5, 32 * KB, INTERNAL),
            Driver::Ethernet => Settings::new(c"ethernet", FIRST, 5, 6 * KB, INTERNAL),
            Driver::Improv => Settings::new(c"improv", FIRST, 4, 8 * KB, INTERNAL),
            Driver::KernelCheck => Settings::new(c"pie-check", SECOND, 1, 64 * KB, INTERNAL),
            Driver::Microphones => Settings::new(c"microphones", FIRST, 7, 4 * KB, INTERNAL),
            Driver::NetworkCheck => Settings::new(c"emu-net", FIRST, 4, 16 * KB, PSRAM),
            Driver::Radio => Settings::new(c"radio", FIRST, 5, 12 * KB, INTERNAL),
            // Above those who ask it and wait: it answers before they do, instead of taking its turn
            // among them, a tick of 10 ms at a time.
            Driver::Secrets => Settings::new(c"secrets", FIRST, 6, 6 * KB, INTERNAL),
            Driver::Sound => Settings::new(c"sound", FIRST, 7, 8 * KB, INTERNAL),
            Driver::Touch => Settings::new(c"touch", FIRST, 6, 6 * KB, INTERNAL),
            Driver::VintageWorker => Settings::new(c"v5-sub", FIRST, 1, 16 * KB, self.engines()),
        }
    }

    /// The settings of a thread of the application's.
    pub const fn application(&self, class: ThreadClass) -> Settings {
        match class {
            ThreadClass::Battery => Settings::new(c"battery", FIRST, 4, 8 * KB, PSRAM),
            // Maia's weights read and its inference (its buffers are on the heap: 5 KB of stack on
            // the PC with the firmware's optimisation), a vintage machine's emulation and its
            // snapshots, the provisional engine. Above the idle task only.
            ThreadClass::Engine => Settings::new(c"engine", SECOND, 1, 64 * KB, self.engines()),
            // Its construction (its per-thread data on the stack: 375 KB), its searches (910 KB for the
            // deepest line that it may follow, and `femtochess_gaia::STACK` says more), and the
            // endgame tables' probes before them (130 KB).
            ThreadClass::Gaia => Settings {
                children: Some(c"gaia-helper"),
                ..Settings::new(c"gaia", SECOND, 1, self.gaia_stack, PSRAM)
            },
            // `opus-pure`'s decoder keeps its buffers on the stack: 62 KB deep. Above the engines and the threads that take either core at 5 (the
            // services'), which it holds up while it decodes a sentence (some 0.2 s), so that a
            // search does not hold the voice up.
            ThreadClass::Voice => Settings::new(c"voice", SECOND, 6, 96 * KB, PSRAM),
            // A phrase's spectrum (10 KB on the stack), the network's int8 kernels, shakmaty's lists of
            // legal moves. Above the engines: the player waits for it, a tenth of a second or two.
            ThreadClass::VoiceCommands => {
                Settings::new(c"voice-commands", SECOND, 6, 32 * KB, PSRAM)
            }
            // A manifest's Ed25519 signature and its JSON, each file streamed to the card with its
            // SHA-256, over HTTPS (mbedTLS's handshake, some 6 KB more). Under esp-emu, over plain
            // HTTP, 12.8 KB of 16 KB were used (#58); twice that.
            // Let the application acquire the FAT volume between reads of the card inventory.
            ThreadClass::Update => Settings::new(c"update", FIRST, 4, 32 * KB, PSRAM),
            ThreadClass::Web => Settings::new(c"web", FIRST, 5, 48 * KB, PSRAM),
            ThreadClass::Load => Settings::new(c"load", SECOND, 2, 64 * KB, PSRAM),
            // The link's protocol, and the chess that the reader does for some boards (the move
            // debouncer, an occupancy-only board's game: shakmaty's lists of legal moves, 1.6 KB
            // each, two at most at once). Above the application, below the USB drivers' tasks (10,
            // 11).
            ThreadClass::EboardReader => {
                Settings::new(c"board-reader", FIRST, 6, 16 * KB, INTERNAL)
            }
            ThreadClass::Wifi => service(c"wifi"),
            ThreadClass::Computers => service(c"computers"),
            ThreadClass::Pairing => service(c"pairing"),
            ThreadClass::Lichess => service(c"lichess"),
            ThreadClass::LichessStream => service(c"lichess-stream"),
            // Its whole name is longer than FreeRTOS keeps.
            ThreadClass::LichessAnalysis => service(c"lichess-analys"),
        }
    }

    /// Whether every thread that may write the flash has its stack in internal RAM: the board
    /// refuses to be built otherwise.
    pub const fn keeps_the_flash_reachable(&self) -> bool {
        self.driver(Driver::App).reaches_flash() && self.driver(Driver::Secrets).reaches_flash()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: Build = Build {
        gaia_stack: 800 * KB,
        large_l2: true,
    };

    const DRIVERS: [Driver; 12] = [
        Driver::App,
        Driver::Assets,
        Driver::Ethernet,
        Driver::Improv,
        Driver::KernelCheck,
        Driver::Microphones,
        Driver::NetworkCheck,
        Driver::Radio,
        Driver::Secrets,
        Driver::Sound,
        Driver::Touch,
        Driver::VintageWorker,
    ];

    fn all(build: &Build) -> Vec<Settings> {
        let drivers = DRIVERS.iter().map(|&driver| build.driver(driver));
        let application = ThreadClass::ALL.iter().map(|&c| build.application(c));
        drivers.chain(application).collect()
    }

    /// FreeRTOS cuts a task's name at 15 characters.
    #[test]
    fn every_thread_can_be_started_and_told_by_its_name() {
        let threads = all(&BUILD);
        for thread in &threads {
            assert!(thread.name.count_bytes() <= 15, "{thread:?}");
            assert!(thread.stack >= 4 * KB, "{thread:?}");
            assert!(thread.stack.is_multiple_of(16), "{thread:?}");
            let same = threads.iter().filter(|other| other.name == thread.name);
            assert_eq!(same.count(), 1, "{thread:?}");
        }
    }

    #[test]
    fn a_thread_of_the_applications_has_the_name_of_its_class() {
        for class in ThreadClass::ALL {
            let name = BUILD.application(class).name;
            let name = name.to_str().expect("ASCII");
            assert!(class.name().starts_with(name), "{class:?}");
        }
    }

    #[test]
    fn who_may_write_the_flash_reaches_it() {
        for large_l2 in [false, true] {
            let build = Build { large_l2, ..BUILD };
            assert!(build.keeps_the_flash_reachable());
        }
    }

    /// 16 KB each, and as many as Lichess has streams.
    #[test]
    fn the_services_take_no_internal_ram() {
        for class in ThreadClass::ALL {
            let internal = class == ThreadClass::EboardReader;
            let memory = BUILD.application(class).memory;
            assert_eq!(memory == Memory::Internal, internal, "{class:?}");
        }
    }

    #[test]
    fn a_large_l2_leaves_the_engines_no_internal_ram() {
        let small = Build {
            large_l2: false,
            ..BUILD
        };
        let moved = all(&small).into_iter().zip(all(&BUILD));
        let moved = moved.filter(|(small, large)| small != large);
        let names: Vec<_> = moved.map(|(small, _)| small.name).collect();
        assert_eq!(names, [c"v5-sub", c"engine"]);
    }

    #[test]
    fn what_must_not_wait_goes_before_what_may() {
        let driver = |driver| BUILD.driver(driver).priority;
        let of = |class| BUILD.application(class).priority;
        assert!(driver(Driver::Sound) > driver(Driver::Touch));
        assert!(driver(Driver::Touch) > driver(Driver::App));
        assert!(of(ThreadClass::EboardReader) > driver(Driver::App));
        assert!(driver(Driver::App) > of(ThreadClass::Update));
        for asks in [
            driver(Driver::App),
            of(ThreadClass::Wifi),
            of(ThreadClass::Computers),
            of(ThreadClass::Lichess),
        ] {
            assert!(driver(Driver::Secrets) > asks);
        }
        // On the second core, the engines give way to everything.
        assert!(of(ThreadClass::Voice) > of(ThreadClass::Load));
        assert!(of(ThreadClass::Load) > of(ThreadClass::Engine));
        assert_eq!(of(ThreadClass::Engine), of(ThreadClass::Gaia));
        // Below the USB drivers' tasks and NimBLE's.
        assert!(all(&BUILD).iter().all(|thread| thread.priority < 10));
    }
}
