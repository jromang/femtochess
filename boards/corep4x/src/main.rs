//! FemtoChess on the M5Stack CoreP4X: the whole application (`femtochess-app`, the simulator's)
//! and the board's drivers.
//!
//! At boot: Improv Serial on the USB console (`improv.rs`); the free heap; the updates' SHA-256
//! and Ed25519's SHA-512 on the SHA accelerator (`sha.rs`, #203); the board's bring-up
//! (`board.rs`: the I2C bus, the power management chip and the I/O expander, the rails, the SD
//! card, the clock and the system's time from it, the LCD and the touch panel), each step logged,
//! the C6 module and Wi-Fi started on a thread of their own once their rail is on (`net.rs`); the
//! install mode (`install.rs`, #58), when the application asked for a new firmware's install or
//! the starts before this one crashed: the radio then waits, and the new firmware is written over
//! the running one, the board restarting; the network's blocked matrix product timed (#52); the screen's drawing checked and its first frame
//! shown, then the backlight (`display.rs`); the USB host for the e-board and the e-board's
//! reader (`usb.rs`); the sound's codec (`audio.rs`, and its thread when the application opens
//! the loudspeaker); the C6 module's outcome (step 18: Wi-Fi, HTTPS, the local network, SNTP) and
//! Bluetooth LE's on the same module (step 19, `ble.rs`: the Pegasus emulation for phone apps,
//! Chessnut boards for the e-board's reader); then the application, on its own thread
//! ([`tasks`]): the card read, the engine of the preferences built, the game in progress from the
//! NVS, the network's services. Its loop then gives the touches to the window (read on a thread of
//! their own, `touch.rs`), feeds the session, draws the screen when it changed, sets the clock from
//! the network's time, carries Improv's requests and logs memory use every
//! [`REPORT_EVERY`]. Maia's int8 kernels and Gaia's P4-B kernels on the PIE (`pie.rs`) are installed
//! at the start of the application's thread, at every boot: Maia runs in int8 on the board (#155),
//! beside Gaia, whose network's accumulators and head run on the PIE (#83). Built with the
//! `pie-check` feature, they are first checked against their references and timed, before the
//! bring-up, and Maia's forward passes, Gaia's evaluations and searches after it (`pie_check.rs`).
//!
//! What the board lacks is declared absent ([`capabilities`]), and the application does without.
//! The microphones serve the voice recorder (`recorder.rs`, #104), which runs in the application's
//! place when the settings asked for it, the board restarted. What it has but did not start is declared failed, and the
//! screens grey what needs it with the reason (the radio module or the sound chip that did not
//! start…); the preferences that need it are kept for the next start. Without the C6 module (its
//! link or Wi-Fi failed), Ethernet still serves the network. Without Bluetooth (its
//! firmware without it, or NimBLE not in sync
//! with it) no Pegasus emulation and no Bluetooth boards. Without the USB host (its start failed)
//! there is no e-board link, neither on the USB port nor over Bluetooth: the board is lost from the
//! start. Without the LCD (its set-up failed) the screen is drawn into memory, and without the
//! touch panel no touch reaches it; without the codec (its set-up failed) the application is
//! silent; without the card (none in the slot, or it failed to mount), the provisional engine plays
//! with the default preferences and nothing is saved.

// Built for esp-emu, the USB e-board's reader and the Bluetooth boards it looks for are left out
// (`emu.rs`): their code stays, unused.
#![cfg_attr(feature = "emu", allow(dead_code))]

#[cfg(packed_assets)]
mod assets;
mod audio;
mod ble;
mod board;
#[cfg(feature = "board-bench")]
mod board_bench;
mod chips;
mod clock;
mod crash;
mod display;
#[cfg(feature = "emu")]
mod emu;
#[cfg(any(feature = "emu", feature = "faults"))]
mod fault;
mod heap;
mod hosted;
mod https;
mod i2c;
mod improv;
mod install;
mod jit;
mod lcd;
mod localnet;
mod net;
mod nvs;
mod pie;
#[cfg(feature = "pie-check")]
mod pie_check;
mod recorder;
mod sdcard;
mod sha;
mod tasks;
mod touch;
mod update;
mod usb;
mod watchdog;
mod wifi;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use femtochess_app::{App, Config, OpenSpeaker, Overrides, Parts};
#[cfg(feature = "board-bench")]
use femtochess_nn::Packed;
use femtochess_platform::{AudioOut, BleUart, Capabilities, Content, Part, Screen, Secrets};
use femtochess_ui::slint::{self, ComponentHandle};
use femtochess_ui_model::{LinkStatus, Power};
use log::{error, info, warn};

/// Where the SD card is mounted.
const SD: &str = "/sdcard";
/// Log more often under esp-emu, whose runs are short in emulated time.
const REPORT_EVERY: Duration = Duration::from_secs(if cfg!(feature = "emu") { 20 } else { 60 });

type Error = Box<dyn std::error::Error>;

/// Rust's allocations in PSRAM first, the internal RAM left to the stacks and the drivers.
#[global_allocator]
static HEAP: heap::PsramFirst = heap::PsramFirst;

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    unsafe extern "C" {
        fn femto_cache_start() -> i32;
    }
    // SAFETY: both FreeRTOS schedulers are running. Only the main task
    // performs the handover from the boot arbiter to the monitored one.
    match unsafe { femto_cache_start() } {
        2 => info!("L1 data cache: boot mode 0, mode 2 with both stall monitors enabled"),
        0 => info!("L1 data cache: staying in mode 0"),
        _ => warn!("L1 data cache: unexpected boot mode, requested mode 0"),
    }
    info!("FemtoChess {} on the CoreP4X", update::VERSION);
    #[cfg(any(feature = "emu", feature = "faults"))]
    fault::announce();
    let (last_crash, progress) = crash::open();
    heap::log_failures();
    // The installer's questions over USB answered from the start.
    let console = improv::start();
    tasks::report("boot");
    // The application on the first core, with a stack of its own size (the main task's is set
    // by ESP-IDF's configuration).
    let app = tasks::spawn(
        c"app",
        Core::Core0,
        5,
        tasks::APP_STACK,
        Box::new(move || {
            // Without the application the screen would stay as it is until the power goes: a crash
            // tells why, and the next start may do better.
            if let Err(e) = run(console, last_crash, progress) {
                crash::stop(&e);
            }
        }),
    );
    match app {
        Ok(thread) => {
            let _ = thread.join();
        }
        Err(e) => error!("no thread for the application: {e}"),
    }
}

/// What the board offers today: the screen and its touch panel when they started, the e-board's
/// link when the USB host started (a board missing is then lost, as one unplugged), the
/// loudspeaker when the codec answered and its I2S started, the card when it is mounted, networking
/// through the C6 station or the P4 Ethernet port,
/// Bluetooth LE when NimBLE is in sync with the module's controller, two cores, the PSRAM left,
/// Maia and Gaia together, the microphones with the loudspeaker. Of these, the e-board's link, Wi-Fi,
/// Bluetooth and the loudspeaker are on the board (the C6 module with it): missing, they failed at
/// the start (the card is not: an empty slot is no failure).
#[expect(clippy::fn_params_excessive_bools, reason = "named by #304")]
fn capabilities(
    board: &board::Board,
    screen: bool,
    touch: bool,
    eboard: bool,
    audio_out: bool,
    wifi: bool,
    ble: bool,
) -> Capabilities {
    Capabilities {
        screen: screen.then_some(Screen {
            width: femtochess_ui::WIDTH as u16,
            height: femtochess_ui::HEIGHT as u16,
            pixel_pitch_um: 99,
            touch,
        }),
        eboard,
        card: board.card(),
        ble,
        wifi,
        audio_out,
        // The ES7210 on the ES8311's I2S port (#104): used by the voice recorder alone, which finds
        // out whether it answers.
        microphone: audio_out,
        engine_memory: tasks::free_psram(),
        // Maia in int8 on the PIE (#155: 5.1 MiB of weights, 0.9 MiB of workspace) and Gaia (its
        // 8 MB table, its search's data, its network and its stack: some 16.4 MiB) fit in the
        // PSRAM together, with the screen's frames, the network's and the voice's buffers
        // (`docs/book/board/memory.md`, "The engines: memory, stacks and load times", measured
        // under esp-emu): the tutor is whole (#90), and a hint or an analysis against Maia leaves
        // Maia in memory.
        maia_and_gaia: true,
        cores: 2,
        failed: [
            (Part::Eboard, eboard),
            (Part::Wifi, wifi),
            (Part::Ble, ble),
            (Part::AudioOut, audio_out),
        ]
        .into_iter()
        .filter(|&(_, up)| !up)
        .map(|(part, _)| part)
        .collect(),
    }
}

/// Where the releases come from (#58): FemtoChess's, signed by the release key; built for
/// esp-emu, a test server on the PC that runs the emulator, in plain HTTP, whose releases the test
/// key signs (`emu.rs`).
fn updates() -> femtochess_app::Updates {
    #[cfg(feature = "emu")]
    let source = femtochess_update::Source {
        base: emu::UPDATES.to_string(),
        trusted: update::TRUSTED,
        board: femtochess_update::BOARD.to_string(),
    };
    #[cfg(not(feature = "emu"))]
    let source = femtochess_update::Source::default();
    femtochess_app::Updates {
        source,
        automatic: true,
    }
}

/// The application and its loop, on the application's thread.
#[expect(clippy::too_many_lines, reason = "to be split by #304")]
fn run(
    mut console: Option<improv::Console>,
    last_crash: Option<crash::LastCrash>,
    mut progress: crash::Progress,
) -> Result<(), Error> {
    // The fonts and the engines' tables, unpacked on the other core while the drivers start.
    #[cfg(packed_assets)]
    let assets = tasks::spawn(
        c"assets",
        Core::Core1,
        5,
        32 * 1024,
        // SAFETY: called once, here. The data are the fonts' glyphs and the tables of Gaia's and
        // shakmaty's move generators and of the 68000's decoders (pack.py): no driver reads them,
        // no engine and no screen starts before this thread is joined, after the bring-up.
        Box::new(|| unsafe { assets::restore() }),
    )?;
    // The kernels' check runs Gaia's own code at once.
    #[cfg(all(packed_assets, feature = "pie-check"))]
    let assets = {
        assets
            .join()
            .map_err(|_| "the fonts and tables not unpacked")?;
        std::thread::spawn(|| ())
    };
    #[cfg(packed_assets)]
    {
        // Keep room for Maia alongside Gaia, including the 2 MiB JIT arena.
        if let Err(e) = femtochess_gaia::limit_hash(4) {
            error!("{e}");
        }
    }
    // Maia's int8 kernels and Gaia's P4-B kernels checked and timed (the `pie-check` feature),
    // before the drivers: nothing needs to be plugged in; and before they are installed, since the
    // check compares them with the Rust references.
    #[cfg(feature = "pie-check")]
    let pie_verdicts = pie_check::kernels();
    // Maia's int8 products on the PIE from now on, at every boot (#155; decided on 2026-12-17: no
    // check at the boot, the `pie-check` feature is the board's diagnostic), before the
    // application builds its engine.
    femtochess_retro::jit68k::install(jit::execute_68k);
    femtochess_retro::eag68k::install_v5_worker(|job| {
        // A 256 KiB L2 takes another 128 KiB from the internal heap.
        // The secondary CPU only emulates the guest and never writes
        // flash. Both engine stacks use PSRAM with this cache setting.
        #[cfg(esp_idf_cache_l2_cache_256kb)]
        let spawn = tasks::spawn_in_psram;
        #[cfg(not(esp_idf_cache_l2_cache_256kb))]
        let spawn = tasks::spawn;
        let worker = spawn(
            c"v5-sub",
            esp_idf_svc::hal::cpu::Core::Core0,
            1,
            16 * 1024,
            job,
        );
        #[cfg(feature = "board-bench")]
        if worker.is_err() {
            println!("BOARDTEST ERROR feagv5 worker unavailable");
        }
        worker
    });
    // A diagnostic can run the exact same image with and without linked
    // RV32 regions. Registration is one-way, so run the baseline first.
    let compare_regions = cfg!(feature = "board-bench")
        && option_env!("FEMTOCHESS_BENCH_COMPARE_REGIONS") == Some("1");
    if !compare_regions {
        femtochess_retro::rv32::install_regions(jit::region::publish);
    }
    femtochess_nn::int8::install(Some(pie::KERNELS));
    info!("Maia's int8 kernels on the PIE installed (#155)");
    // Gaia's P4-B kernels on the PIE from now on too, at every boot, through gaiachess's hook
    // (#83): every Gaia the application builds evaluates with them.
    femtochess_gaia::kernels::install(Some(&pie::GAIA_KERNELS));
    info!("Gaia's P4-B kernels on the PIE installed (#83)");
    // The updates' SHA-256 and Ed25519's SHA-512 on the SHA accelerator (#203), before the install
    // mode checks anything; built for esp-emu or with `pie-check`, its known answers checked and
    // timed first.
    femtochess_sdpack::hash::install(sha::hashes());
    // The NVS, before the drivers: the install mode's and the rescue's (#58) count of the failed
    // starts, and the install asked for.
    let partition = EspDefaultNvsPartition::take()?;
    let mut install_store = nvs::NvsStore::open(partition.clone())?;
    let early = install::early(&mut install_store);
    // 1 to 14, and from 3 on the C6 module's bring-up on its own thread (18); the radio waits
    // while an install may run.
    let mut radio = None;
    let may_install = early.may_install();
    // From here on every wait is bounded: longer, it hangs. (The kernels' check before takes its
    // time.)
    let watchdog = watchdog::Watchdog::watch()?;
    progress.stage("the bring-up");
    let mut board = board::bring_up(|| {
        if !may_install {
            radio = net::start();
        }
    });
    #[cfg(packed_assets)]
    assets
        .join()
        .map_err(|_| "the fonts and tables not unpacked")?;
    tasks::report("bring-up");
    watchdog.feed();
    if !board.card() {
        warn!("no SD card at {SD}: no Maia, no Gaia, no books, voices nor ROMs; nothing saved");
    }
    // The crash before this start, on the card before anything else may crash.
    let recovery = last_crash
        .as_ref()
        .map(|crash| crash.save(board.card(), early.failed_starts(), early.content()));
    // The install mode (#58): returns when nothing installs at this start.
    if may_install {
        progress.stage("the install mode");
        install::run(&early, &mut board, &mut install_store, &watchdog);
        radio = net::start();
    }
    progress.stage("the drivers' start");
    drop(install_store);
    // Built for esp-emu to fail at every start (the rescue's test), it fails here.
    #[cfg(feature = "emu")]
    emu::fail_if_built_to();
    // Maia's passes with the board's kernels and with Rust's, with its int8 weights on the card,
    // and the check's verdict; the board's kernels stay installed whatever it says.
    #[cfg(feature = "pie-check")]
    watchdog.paused(|| pie_check::maia(std::path::Path::new(SD), pie_verdicts.maia));
    // Gaia's evaluations and searches with the board's kernels and with Rust's, with its network
    // on the card; its kernels stay installed whatever the check says.
    #[cfg(feature = "pie-check")]
    watchdog.paused(|| pie_check::gaia(std::path::Path::new(SD), pie_verdicts.gaia));
    #[cfg(feature = "board-bench")]
    time_matrix_product();
    let mut store = nvs::NvsStore::open(partition.clone())?;
    let recorder = board.card() && recorder::asked(&mut store);
    // The wall clock: the system's time, the RTC's, and whether it was set by hand (the NVS).
    let wall = clock::BoardClock::new(
        board.clock(),
        nvs::NvsStore::open(partition.clone())
            .map_err(|e| warn!("the clock's NVS: {e}"))
            .ok(),
    );
    let lcd = board.take_lcd();
    let touch = board.take_touch();
    let lcd_started = lcd.is_some();
    let (mut display, window) =
        display::Display::start(lcd, &board).map_err(|e| format!("the screen: {e}"))?;
    // 16. The USB host, then the e-board's reader on its own thread; it looks for Bluetooth boards
    // too once Bluetooth LE is up (step 19).
    let (board_tx, board_rx) = mpsc::channel();
    let (requests_tx, requests_rx) = mpsc::channel();
    let bluetooth_boards = Arc::new(OnceLock::new());
    #[cfg_attr(feature = "emu", allow(unused_variables))]
    let usb = usb::bring_up(&board);
    // Built for esp-emu: the e-board on UART1, esp-emu's USB being a device only.
    #[cfg(feature = "emu")]
    let eboard = match emu::spawn_reader(board_tx, requests_rx) {
        Ok(_) => true,
        Err(e) => {
            error!("no thread for the e-board's reader: {e}");
            false
        }
    };
    #[cfg(not(feature = "emu"))]
    let eboard = match usb {
        Some(host) => match usb::spawn_reader(
            &host,
            board.voltmeter(),
            Arc::clone(&bluetooth_boards),
            board_tx,
            requests_rx,
        ) {
            Ok(_) => true,
            Err(e) => {
                error!("no thread for the e-board's reader: {e}");
                false
            }
        },
        None => false,
    };
    // 17. The sound's codec and its I2S; the loudspeaker's thread when the application opens it
    // (when its sounds are on).
    let codec = audio::bring_up(&board, recorder);
    if recorder {
        // The voice recorder in the application's place (#104), which starts again after it.
        let touches = touch.and_then(|touch| touch.read_on_thread().ok());
        let language = card_language();
        if let (Some(codec), Some(touches)) = (codec, &touches)
            && let Err(e) = watchdog
                .paused(|| recorder::run(codec, &board, touches, &mut display, &window, language))
        {
            error!("the voice recorder: {e}");
        }
        power_off(Power::Restart, &board);
    }
    let speaker = codec.map(|codec| {
        let amplifier = board.amplifier();
        Box::new(move || {
            audio::Speaker::start(codec, amplifier)
                .map(|speaker| Box::new(speaker) as Box<dyn AudioOut>)
                .map_err(|e| format!("no thread for the sound: {e}"))
        }) as OpenSpeaker
    });
    #[cfg(feature = "test-sound")]
    let speaker = speaker.and_then(test_sound);
    // 18. The C6 module and Wi-Fi, waited for.
    watchdog.feed();
    let (network, mut clock, bluetooth) = match radio.map(net::Pending::finish) {
        Some(((network, clock), bluetooth)) => (Some(network), Some(clock), Some(bluetooth)),
        None => (None, None, None),
    };
    tasks::report_live("network");
    // Built for esp-emu: the releases' dataset served by the test server.
    #[cfg(feature = "emu")]
    let network = network.map(emu::mirror_releases);
    // 19. Bluetooth LE on the same module, waited for.
    watchdog.feed();
    let bluetooth = match bluetooth {
        Some(bluetooth) => bluetooth.finish(),
        None => {
            board::skipped(ble::STEP, ble::WHAT, "no radio's thread (step 18)");
            None
        }
    };
    let phone = bluetooth.map(|ready| {
        if eboard {
            // Bluetooth boards for the e-board's reader, looked for while no board is connected.
            let _ = bluetooth_boards.set(ready.boards);
        }
        tasks::report_live("bluetooth");
        Box::new(ready.uart) as Box<dyn BleUart>
    });
    let capabilities = capabilities(
        &board,
        lcd_started,
        touch.is_some(),
        eboard,
        speaker.is_some(),
        network.is_some(),
        phone.is_some(),
    );
    info!("capabilities: {capabilities:?}");
    #[cfg(feature = "emu")]
    if let Some(network) = &network
        && let Err(e) = emu::spawn_network_check(network.http.clone(), network.local.clone())
    {
        warn!("emu: no thread for the network's check: {e}");
    }
    #[cfg(feature = "board-bench")]
    {
        if compare_regions {
            println!("P4REGIONS OFF");
            watchdog.paused(|| board_bench::run(&mut display, &window))?;
            femtochess_retro::rv32::install_regions(jit::region::publish);
            println!("P4REGIONS ON");
        }
        watchdog.paused(|| board_bench::run(&mut display, &window))?;
    }
    let config = Config {
        seed: getrandom::u64()?,
        link_status: LinkStatus::WaitingOnDevice {
            bluetooth: phone.is_some(),
        },
        // Maia in int8 (#155): `maia3-5m-int8` from the card, else `maia3-5m` quantized while
        // it is read; the PIE's kernels compute it.
        maia_int8: true,
        rom_directory: Some(sdcard::rom_directory),
        list_folder: Some(sdcard::list_folder),
        updates: updates(),
        overrides: Overrides {
            // The card's preferences, left out with the rest, had it.
            language: last_crash
                .as_ref()
                .filter(|_| early.content() == Content::LeftOut)
                .and_then(crash::LastCrash::language),
            ..Overrides::default()
        },
        recovery,
        ..Config::default()
    };
    #[cfg(any(feature = "emu", feature = "faults"))]
    let mut fault = fault::planned(early.content(), nvs::NvsStore::open(partition.clone())?);
    let board_update = update::BoardUpdate::new(nvs::NvsStore::open(partition.clone())?);
    let parts = Parts {
        capabilities,
        card: PathBuf::from(SD),
        store: Box::new(store),
        clock: Box::new(wall.clone()),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(move || {
            Box::new(nvs::NvsSecrets::open(partition.clone())) as Box<dyn Secrets>
        }),
        threads: Arc::new(tasks::AppThreads),
        board: eboard.then_some(board_rx),
        board_requests: eboard.then_some(requests_tx),
        speaker,
        phone,
        network,
        free_space: board
            .card()
            .then(|| Arc::new(sdcard::free_space) as femtochess_app::FreeSpace),
        update: Some(Box::new(board_update)),
    };
    // Drawing after each individual ROM would slow down the scan. Show every stage,
    // the first and last counts, and at most two intermediate updates a second.
    let mut last_draw = Instant::now();
    let app = App::new_with_progress(config, parts, |stage, lang| {
        watchdog.feed();
        progress.language(lang);
        progress.stage(match stage {
            femtochess_ui::BootStage::Hardware => "starting the application",
            femtochess_ui::BootStage::Tables => "reading the endgame tables",
            femtochess_ui::BootStage::Engine => "building the engine",
            femtochess_ui::BootStage::Roms { .. } => "reading the ROMs",
            femtochess_ui::BootStage::Openings => "reading the openings",
        });
        #[cfg(any(feature = "emu", feature = "faults"))]
        if matches!(stage, femtochess_ui::BootStage::Roms { .. }) {
            fault.read_roms();
        }
        if let femtochess_ui::BootStage::Roms { checked, total } = stage
            && checked > 0
            && checked < total
            && last_draw.elapsed() < Duration::from_millis(500)
        {
            return;
        }
        window.show_boot(stage, lang);
        display.refresh(window.window());
        last_draw = Instant::now();
    })?;
    watchdog.feed();
    let app = Rc::new(RefCell::new(app));
    let timings = app.borrow().timings();
    info!(
        "the application started in {:?}, its engine built in {:?}",
        timings.start, timings.engine
    );
    tasks::report_live("started");
    let screen = femtochess_app::screen(&app, window);
    // The touch panel read on a thread of its own from now on: its touches wait for the loop.
    let touches = touch.and_then(|touch| {
        touch
            .read_on_thread()
            .map_err(|e| error!("no thread for the touch panel: {e}"))
            .ok()
    });

    progress.stage("running");
    let mut first = true;
    let mut reported = Instant::now();
    let mut touching = false;
    let mut backlight_off = Some(false);
    let mut retry_at = Instant::now();
    loop {
        let tick = Instant::now();
        watchdog.feed();
        #[cfg(any(feature = "emu", feature = "faults"))]
        fault.happen();
        slint::platform::update_timers_and_animations();
        // The touches read since the last tick, outside any borrow of the application (their
        // callbacks borrow it).
        if let Some(touches) = touches.as_ref() {
            let mut active = touching;
            for event in touches.try_iter() {
                use slint::platform::WindowEvent;
                touching = matches!(
                    event,
                    WindowEvent::PointerPressed { .. } | WindowEvent::PointerMoved { .. }
                );
                active |= touching;
                screen.window().window().dispatch_event(event);
            }
            if active {
                app.borrow_mut().touch_activity();
            }
        }
        app.borrow_mut().tick();
        if let Some(clock) = clock.as_mut() {
            clock.poll(&wall);
        }
        if let Some(console) = console.as_mut() {
            console.tick(&app.borrow());
        }
        let due = app.borrow().power_due();
        if let Some(power) = due {
            app.borrow_mut().close();
            power_off(power, &board);
        }
        app.borrow().draw(&screen);
        if let Some(took) = display.refresh(screen.window().window())
            && first
        {
            first = false;
            info!("the first screen drawn in {took:?}");
            tasks::report_live("first screen");
        }
        let off = app.borrow().ui().screen_off();
        if lcd_started && backlight_off != Some(off) && tick >= retry_at {
            match board.set_backlight(if off { 0 } else { 100 }) {
                Ok(()) => backlight_off = Some(off),
                Err(e) => {
                    // A partial I²C write may have changed the brightness.
                    backlight_off = None;
                    retry_at = tick + Duration::from_secs(1);
                    warn!("screen saver: backlight: {e}");
                }
            }
        }
        if reported.elapsed() >= REPORT_EVERY {
            reported = Instant::now();
            tasks::report_live("running");
        }
        std::thread::sleep(femtochess_app::TICK.saturating_sub(tick.elapsed()));
    }
}

/// The language of the card's preferences: the voice recorder's.
fn card_language() -> femtochess_ui_model::Language {
    let path = PathBuf::from(SD).join(femtochess_core::preferences::PATH);
    let text = std::fs::read_to_string(path).unwrap_or_default();
    femtochess_ui_model::language_of(&femtochess_core::preferences::Preferences::from_toml(&text).0)
}

/// Opens the loudspeaker at the boot and plays the test sound (`audio::test_tone`), waiting for
/// its end (about 1.2 s, the codec's settling included): the application then gets that
/// loudspeaker, and its own sounds take it over.
#[cfg(feature = "test-sound")]
fn test_sound(open: OpenSpeaker) -> Option<OpenSpeaker> {
    match open() {
        Ok(mut speaker) => {
            info!("sound: the test sound played (an A, 440 Hz, 600 ms)");
            let (mut tone, playback) = femtochess_audio::mixer::mixer();
            tone.cue(audio::test_tone().into());
            speaker.play(Box::new(playback));
            let deadline = Instant::now() + Duration::from_secs(3);
            while tone.busy() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            Some(Box::new(move || Ok(speaker)))
        }
        Err(e) => {
            error!("sound: {e}");
            None
        }
    }
}

/// Switches the board off or restarts it, the amplifier off first (against a pop as the codec's
/// clocks stop).
fn power_off(power: Power, board: &board::Board) -> ! {
    if let Some(amplifier) = board.amplifier()
        && let Err(e) = amplifier.set(false)
    {
        warn!("the amplifier not switched off: {e}");
    }
    match power {
        Power::Restart => {
            info!("restarting");
            esp_idf_svc::hal::reset::restart()
        }
        // The M5PM1 power management chip cuts the power; when it cannot (not started, or the
        // power kept by the USB-C input), the board sleeps, with no way to wake up but its
        // buttons.
        Power::Off => {
            info!("switching off");
            if board.power_off() {
                std::thread::sleep(Duration::from_secs(1));
                warn!("still powered a second after the power management chip's power off");
            }
            // SAFETY: ESP-IDF's deep sleep, from a task, with no wake-up source set: it does not
            // return.
            unsafe { esp_idf_svc::sys::esp_deep_sleep_start() }
        }
    }
}

/// The blocked product of the network's layers: 64 tokens × 256 inputs × 256 outputs (#52).
/// It takes 1.3 s: not at a normal start.
#[cfg(feature = "board-bench")]
fn time_matrix_product() {
    let (rows, inputs, out) = (64, 256, 256);
    let weights: Vec<f32> = (0..out * inputs).map(|i| (i % 7) as f32 * 0.01).collect();
    let layer = Packed::new(&weights, out, None);
    let x: Vec<f32> = (0..rows * inputs).map(|i| (i % 5) as f32 * 0.1).collect();
    let mut y = vec![0.0; rows * out];
    let start = Instant::now();
    let runs = 10;
    for _ in 0..runs {
        layer.apply(&x, &mut y);
    }
    let each = start.elapsed() / runs;
    let macs = (rows * inputs * out) as f64;
    info!(
        "GEMM {rows}×{inputs}×{out}: {each:?} ({:.2} multiply-adds per cycle at 400 MHz)",
        macs / (each.as_secs_f64() * 400e6)
    );
}
