//! The board's threads, by class: which core, which priority, how large a stack, and where.
//!
//! The first core is the application's, with the drivers and the network's services. The second is
//! the engines': one at work keeps it busy, and its idle task does not run then. The sizes are
//! guesses until the board tells its stacks' high-water marks.
//!
//! A stack in PSRAM costs nothing of the scarce internal RAM, but its thread never writes the flash:
//! ESP-IDF turns the caches off meanwhile, and the stack goes with them. The board checks it before
//! each write.

use std::ffi::CStr;

use femtochess_platform::{
    ENGINE_THREAD, GAIA_THREAD, LOAD_THREAD, UPDATE_THREAD, VOICE_THREAD, WEB_THREAD,
};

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

/// A thread of the firmware's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// The screen, the session, the card, the small engines built: Slint's drawing, a machine's ROM
    /// unpacked. The only one of these that writes the flash: the NVS, a new firmware.
    App,
    /// The fonts and tables unpacked while the drivers start, then gone.
    Assets,
    /// The e-board's link, over USB or Bluetooth, and its protocol; the chess that the reader does
    /// for some boards (the move debouncer, an occupancy-only board's game: shakmaty's lists of
    /// legal moves, 1.6 KB each, two at most at once). Above the application, below the USB
    /// drivers' tasks (10, 11).
    BoardReader,
    /// Maia's weights read and its inference (its buffers are on the heap: 5 KB of stack on the PC
    /// with the firmware's optimisation), a vintage machine's emulation and its snapshots, the
    /// provisional engine. Above the idle task only.
    Engine,
    /// The Ethernet port's start, then gone.
    Ethernet,
    /// Gaia built (its per-thread data on the stack) and its searches (466 KB and up to 320 KB
    /// measured, 735 KB for the deepest search it allows), and the endgame tables' probes before
    /// them (130 KB, on the PC with the firmware's optimisation). The threads that it starts (each
    /// search's helper, gaiachess's reporter) take its core, its priority and its memory.
    Gaia,
    /// Improv Serial on the USB console.
    Improv,
    /// The `pie-check` build alone: the engines' kernels checked on the engines' core.
    KernelCheck,
    /// The openings' names read during the start, then gone.
    Load,
    /// The microphones read, for the voice recorder.
    Microphones,
    /// The emulator's build alone: one request and one query. In PSRAM: a board has no such thread,
    /// and its services find the internal RAM that this one would take from theirs.
    NetworkCheck,
    /// The C6 module, Wi-Fi and Bluetooth LE brought up, then gone: what ESP-IDF's and
    /// `esp-idf-svc`'s Wi-Fi calls need, a scan's records.
    Radio,
    /// The samples to the codec (a chunk of frames, 2 KB, and of samples, 0.5 KB), the amplifier.
    /// Above the application and the e-board's reader, below the USB drivers' tasks, so that the
    /// application's drawing does not starve the codec of samples (the DMA holds 64 ms).
    Sound,
    /// The touch panel read, its touches queued for the application: above it, so that the panel is
    /// read while the application works. The I2C driver's transactions, the log.
    Touch,
    /// The releases checked and downloaded: a manifest's Ed25519 signature and its JSON, each file
    /// streamed to the card with its SHA-256, over HTTPS (mbedTLS's handshake, some 6 KB more).
    /// Under esp-emu, over plain HTTP, 12.8 KB of 16 KB were used (#58); twice that.
    Update,
    /// The second processor of a vintage machine, beside its engine.
    VintageWorker,
    /// The voice's clips decoded: `opus-pure`'s decoder keeps its buffers on the stack, 37 KB deep
    /// on the PC with the firmware's optimisation (`opt-level = "s"`, fat LTO; 41 to 53 KB with
    /// others), and a margin. Above the engines and the threads that ESP-IDF places on either core
    /// at 5 (the services'), which it holds up while it decodes a sentence (some 0.2 s), so that a
    /// search does not hold the voice up.
    Voice,
    /// The local browser service.
    Web,
}

/// What a thread is started with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub name: &'static CStr,
    pub core: Core,
    pub priority: u8,
    /// In bytes.
    pub stack: usize,
    pub memory: Memory,
    /// The name of the threads that this one starts, which take its core, its priority and its
    /// memory, their stacks of their own sizes.
    pub children: Option<&'static CStr>,
}

impl Settings {
    /// Whether the thread may write the flash.
    pub const fn may_write_flash(&self) -> bool {
        matches!(self.memory, Memory::Internal)
    }
}

impl Class {
    pub const ALL: [Class; 18] = [
        Class::App,
        Class::Assets,
        Class::BoardReader,
        Class::Engine,
        Class::Ethernet,
        Class::Gaia,
        Class::Improv,
        Class::KernelCheck,
        Class::Load,
        Class::Microphones,
        Class::NetworkCheck,
        Class::Radio,
        Class::Sound,
        Class::Touch,
        Class::Update,
        Class::VintageWorker,
        Class::Voice,
        Class::Web,
    ];

    /// The class of the thread that the application calls `name` ([`femtochess_platform::Threads`]).
    pub fn named(name: &str) -> Option<Class> {
        Some(match name {
            ENGINE_THREAD => Class::Engine,
            GAIA_THREAD => Class::Gaia,
            LOAD_THREAD => Class::Load,
            UPDATE_THREAD => Class::Update,
            VOICE_THREAD => Class::Voice,
            WEB_THREAD => Class::Web,
            _ => return None,
        })
    }

    pub const fn settings(self, build: &Build) -> Settings {
        use Core::{First, Second};
        use Memory::{Internal, Psram};
        let engines = if build.large_l2 { Psram } else { Internal };
        let (name, core, priority, stack, memory) = match self {
            // 5 is ESP-IDF's default for threads.
            Class::App => (c"app", First, 5, 96 * KB, Internal),
            Class::Assets => (c"assets", Second, 5, 32 * KB, Internal),
            Class::BoardReader => (c"board-reader", First, 6, 16 * KB, Internal),
            Class::Engine => (c"engine", Second, 1, 64 * KB, engines),
            Class::Ethernet => (c"ethernet", First, 5, 6 * KB, Internal),
            Class::Gaia => (c"gaia", Second, 1, build.gaia_stack, Psram),
            Class::Improv => (c"improv", First, 4, 8 * KB, Internal),
            Class::KernelCheck => (c"pie-check", Second, 1, 64 * KB, Internal),
            Class::Load => (c"load", Second, 2, 64 * KB, Psram),
            Class::Microphones => (c"microphones", First, 7, 4 * KB, Internal),
            Class::NetworkCheck => (c"emu-net", First, 4, 16 * KB, Psram),
            Class::Radio => (c"radio", First, 5, 12 * KB, Internal),
            Class::Sound => (c"sound", First, 7, 8 * KB, Internal),
            Class::Touch => (c"touch", First, 6, 6 * KB, Internal),
            Class::Update => (c"update", First, 5, 32 * KB, Psram),
            Class::VintageWorker => (c"v5-sub", First, 1, 16 * KB, engines),
            Class::Voice => (c"voice", Second, 6, 64 * KB, Psram),
            Class::Web => (c"web", First, 5, 48 * KB, Psram),
        };
        Settings {
            name,
            core,
            priority,
            stack,
            memory,
            children: match self {
                Class::Gaia => Some(c"gaia-helper"),
                _ => None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILD: Build = Build {
        gaia_stack: 800 * KB,
        large_l2: true,
    };

    fn of(class: Class) -> Settings {
        class.settings(&BUILD)
    }

    /// FreeRTOS cuts a task's name at 15 characters, and std refuses a stack that is not of 16
    /// bytes' multiple.
    #[test]
    fn every_class_can_be_started() {
        for class in Class::ALL {
            let settings = of(class);
            assert!(settings.name.count_bytes() <= 15, "{class:?}");
            assert!(settings.stack >= 4 * KB, "{class:?}");
            assert!(settings.stack.is_multiple_of(16), "{class:?}");
            assert!((1..25).contains(&settings.priority), "{class:?}");
            let same = Class::ALL.map(of).map(|s| s.name);
            let same = same.iter().filter(|name| **name == settings.name);
            assert_eq!(same.count(), 1, "{class:?}");
        }
    }

    #[test]
    fn the_thread_that_writes_the_flash_has_its_stack_in_internal_ram() {
        assert!(of(Class::App).may_write_flash());
        for class in [Class::Gaia, Class::Voice, Class::Update, Class::Web] {
            assert!(!of(class).may_write_flash(), "{class:?}");
        }
    }

    #[test]
    fn a_large_l2_leaves_the_engines_no_internal_ram() {
        for class in Class::ALL {
            let small = class.settings(&Build {
                large_l2: false,
                ..BUILD
            });
            let moves = matches!(class, Class::Engine | Class::VintageWorker);
            assert_eq!(small != of(class), moves, "{class:?}");
        }
    }

    #[test]
    fn what_must_not_wait_goes_before_what_may() {
        let priority = |class| of(class).priority;
        assert!(priority(Class::Sound) > priority(Class::Touch));
        assert!(priority(Class::Touch) > priority(Class::App));
        assert!(priority(Class::BoardReader) > priority(Class::App));
        // On the second core, the engines give way to everything.
        assert!(priority(Class::Voice) > priority(Class::Load));
        assert!(priority(Class::Load) > priority(Class::Engine));
        assert_eq!(priority(Class::Engine), priority(Class::Gaia));
        // Below the USB drivers' tasks and NimBLE's.
        assert!(Class::ALL.iter().all(|&class| priority(class) < 10));
    }

    #[test]
    fn the_applications_threads_have_a_class() {
        for (name, class) in [
            (ENGINE_THREAD, Class::Engine),
            (GAIA_THREAD, Class::Gaia),
            (LOAD_THREAD, Class::Load),
            (UPDATE_THREAD, Class::Update),
            (VOICE_THREAD, Class::Voice),
            (WEB_THREAD, Class::Web),
        ] {
            assert_eq!(Class::named(name), Some(class));
            assert_eq!(of(class).name.to_str(), Ok(name));
        }
        assert_eq!(Class::named("another"), None);
    }

    #[test]
    fn gaia_alone_has_children() {
        for class in Class::ALL {
            assert_eq!(of(class).children.is_some(), class == Class::Gaia);
        }
    }
}
