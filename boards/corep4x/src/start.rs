//! The application's thread, from the first driver to the interface's loop, a stage after the
//! other: [`run`]. What each starts and in which order is the board's, tried on it: the steps'
//! numbers are the bring-up's (`docs/book/board/bring-up.md`).

use std::cell::RefCell;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::nvs::EspDefaultNvsPartition;
use femtochess_app::{App, Config, OpenSpeaker, Overrides, Parts};
use femtochess_eboard_reader::{BoardEvent, BoardRequest};
use femtochess_platform::battery::BatteryMonitor;
use femtochess_platform::{
    AudioOut, BleUart, Capabilities, Content, Microphone, Part, Recovery, Screen, Secrets,
};
use femtochess_ui::slint::platform::WindowEvent;
use femtochess_ui::slint::{ComponentHandle, Window};
use femtochess_ui::{BootStage, DeviceWindow};
use femtochess_ui_model::{Language, LinkStatus, Power};
use log::{error, info, warn};

use crate::assets::Unpacking;
use crate::audio::{self, Codec, Speaker};
use crate::ble::{self, Boards, Ready};
use crate::board::{self, Board};
#[cfg(feature = "board-bench")]
use crate::board_bench;
use crate::clock::BoardClock;
use crate::crash::{LastCrash, Progress};
use crate::display::Display;
#[cfg(feature = "emu")]
use crate::emu;
#[cfg(any(feature = "emu", feature = "faults"))]
use crate::fault;
use crate::ffi::assets::Unpacked;
use crate::ffi::pie;
use crate::ffi::system;
use crate::ffi::watchdog::Watchdog;
use crate::interface::{Interface, Program};
use crate::nvs::{self, NvsStore};
#[cfg(feature = "pie-check")]
use crate::pie_check;
use crate::tasks::{self, Driver};
use crate::touch::Touch;
use crate::{Error, SD, improv, install, jit, net, recorder, sdcard, sha, update, usb};

/// Log more often under esp-emu, whose runs are short in emulated time.
const REPORT_EVERY: Duration = Duration::from_secs(if cfg!(feature = "emu") { 20 } else { 60 });
/// Before a backlight that did not take its setting is tried again.
const BACKLIGHT_RETRY: Duration = Duration::from_secs(1);
/// Between two drawings of the ROMs' scan.
const SCAN_DRAWN_EVERY: Duration = Duration::from_millis(500);

fn start_hardware(last_crash: Option<&LastCrash>, progress: &mut Progress) -> Result<Start, Error> {
    // The fonts and the engines' tables, unpacked on the other core while the drivers start.
    let mut assets = Unpacking::start()?;
    // The kernels' check runs Gaia's own code at once.
    #[cfg(feature = "pie-check")]
    assets.wait()?;
    // Leave room for Maia beside Gaia with Wi-Fi and the tutor active. The admission
    // check budgets for the same table size (docs/book/board/memory.md).
    #[cfg(packed_assets)]
    if let Err(e) = femtochess_gaia::limit_hash(tasks::HASH_MIB) {
        error!("{e}");
    }
    // Maia's int8 kernels and Gaia's P4-B kernels checked and timed (the `pie-check` feature),
    // before the drivers: nothing needs to be plugged in; and before they are installed, since the
    // check compares them with the Rust references.
    #[cfg(feature = "pie-check")]
    let pie_verdicts = pie_check::kernels();
    install_kernels();

    let start = Start::bring_up(&mut assets, last_crash, progress)?;
    #[cfg(feature = "emu")]
    emu::fail_if_built_to();
    #[cfg(feature = "pie-check")]
    start.check_engines(pie_verdicts);
    #[cfg(feature = "board-bench")]
    board_bench::time_matrix_product();
    Ok(start)
}

/// The application and its loop, on the application's thread: an error, without which it never
/// returns.
pub(crate) fn run(
    console: Option<improv::Console>,
    last_crash: Option<LastCrash>,
    mut progress: Progress,
) -> Result<Infallible, Error> {
    let mut start = start_hardware(last_crash.as_ref(), &mut progress)?;
    #[cfg(feature = "emu-ethernet")]
    emu::check_services(start.partition.clone())?;
    let mut store = start.store()?;
    let record = start.board.card() && recorder::asked(&mut store);
    let clock = start.clock();
    let devices = Devices::start(&mut start, record)?;
    if record {
        devices.record(&start);
    }
    let Devices {
        display: mut screen,
        window,
        lcd,
        touch,
        eboard,
        bluetooth_boards,
        codec,
    } = devices;
    let microphone = microphone(codec.as_ref(), &start.board);
    let speaker = codec.map(|codec| speaker(codec, &start.board));
    #[cfg(feature = "test-sound")]
    let speaker = speaker.and_then(test_sound);
    let mut links = Links::wait(&mut start, eboard.is_some().then_some(&*bluetooth_boards));
    let present = Present {
        lcd,
        touch: touch.is_some(),
        eboard: eboard.is_some(),
        audio_out: speaker.is_some(),
        wifi: links.network.is_some(),
        ble: links.phone.is_some(),
    };
    let capabilities = present.capabilities(&start.board);
    info!("capabilities: {capabilities:?}");
    #[cfg(any(feature = "emu", feature = "board-bench"))]
    tasks::check_threads();
    #[cfg(feature = "emu")]
    links.check();
    #[cfg(feature = "board-bench")]
    benchmark(&start.watchdog, &mut screen, &window)?;

    let config = config(&mut start, last_crash.as_ref(), links.phone.is_some())?;
    #[cfg(any(feature = "emu", feature = "faults"))]
    let mut fault = fault::planned(start.content, start.store()?);
    let parts = parts(
        &start,
        capabilities,
        store,
        clock.clone(),
        eboard,
        Sound {
            speaker,
            microphone,
        },
        &mut links,
    )?;
    let boot = Boot {
        watchdog: &start.watchdog,
        progress: &mut progress,
        #[cfg(any(feature = "emu", feature = "faults"))]
        fault: &fault,
        display: &mut screen,
        window: &window,
        drawn: Instant::now(),
    };
    let app = boot.build(config, parts)?;
    let window = femtochess_app::screen(&app, window);
    let touches = touch.and_then(touches);

    progress.stage("running");
    let interface = Interface {
        display: &mut screen,
        touches: touches.as_ref(),
        watchdog: Some(&start.watchdog),
    };
    let mut running = Running {
        battery: start.board.battery(),
        app,
        screen: window,
        board: &start.board,
        network_clock: links.clock,
        clock,
        console,
        #[cfg(any(feature = "emu", feature = "faults"))]
        fault: &mut fault,
        first: true,
        reported: Instant::now(),
        backlight: lcd.then(Backlight::on),
    };
    power_off(interface.run(&mut running), &start.board)
}

/// What the application is started with, on this board.
fn config(
    start: &mut Start,
    last_crash: Option<&LastCrash>,
    bluetooth: bool,
) -> Result<Config, Error> {
    Ok(Config {
        seed: getrandom::u64()?,
        link_status: LinkStatus::WaitingOnDevice { bluetooth },
        // Maia in int8 (#155): `maia3-5m-int8` from the card, else `maia3-5m` quantized while
        // it is read; the PIE's kernels compute it.
        maia_int8: true,
        makers: femtochess_app::Makers::default().with_memory(tasks::AppThreads),
        rom_directory: Some(sdcard::rom_directory),
        list_folder: Some(sdcard::list_folder),
        updates: updates(),
        overrides: Overrides {
            // The card's preferences, left out with the rest, had it.
            language: last_crash
                .filter(|_| start.content == Content::LeftOut)
                .and_then(LastCrash::language),
            ..Overrides::default()
        },
        recovery: start.recovery.take(),
        ..Config::default()
    })
}

/// The hardware given to the application.
fn parts(
    start: &Start,
    capabilities: Capabilities,
    store: NvsStore,
    clock: BoardClock,
    eboard: Option<EBoard>,
    sound: Sound,
    links: &mut Links,
) -> Result<Parts, Error> {
    let update = update::BoardUpdate::new(start.store()?);
    let secrets = nvs::keep_secrets(start.partition.clone());
    let (events, requests) = eboard.map(|e| (e.events, e.requests)).unzip();
    let card = start.board.card();
    Ok(Parts {
        capabilities,
        card: PathBuf::from(SD),
        store: Box::new(store),
        clock: Box::new(clock),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(move || Box::new(secrets.clone()) as Box<dyn Secrets>),
        threads: Arc::new(tasks::AppThreads),
        board: events,
        board_requests: requests,
        speaker: sound.speaker,
        microphone: sound.microphone,
        phone: links.phone.take(),
        network: links.network.take(),
        free_space: card.then(|| Arc::new(sdcard::free_space) as femtochess_app::FreeSpace),
        update: Some(Box::new(update)),
    })
}

/// The touch panel read on a thread of its own from now on: its touches wait for the loop.
fn touches(touch: Touch) -> Option<Receiver<WindowEvent>> {
    touch
        .read_on_thread()
        .map_err(|e| error!("no thread for the touch panel: {e}"))
        .ok()
}

/// The engines' kernels on the PIE, the JITs, the updates' hashes: what the firmware has faster
/// than its Rust.
fn install_kernels() {
    femtochess_retro::jit68k::install(jit::execute_68k);
    // The secondary CPU only emulates the guest and never writes flash.
    femtochess_retro::eag68k::install_v5_worker(|job| {
        let worker = tasks::spawn(Driver::VintageWorker, job);
        #[cfg(feature = "board-bench")]
        if worker.is_err() {
            println!("BOARDTEST ERROR feagv5 worker unavailable");
        }
        worker
    });
    if !COMPARE_REGIONS {
        femtochess_retro::rv32::install_regions(jit::region::publish);
    }
    // Maia's int8 products on the PIE from now on, at every boot (#155; decided on 2026-12-17: no
    // check at the boot, the `pie-check` feature is the board's diagnostic), before the
    // application builds its engine.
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
}

/// A diagnostic can run the exact same image with and without linked RV32 regions. Registration is
/// one-way, so it runs the baseline first ([`benchmark`]).
const COMPARE_REGIONS: bool = cfg!(feature = "board-bench")
    && matches!(option_env!("FEMTOCHESS_BENCH_COMPARE_REGIONS"), Some(one) if matches!(one.as_bytes(), b"1"));

#[cfg(feature = "board-bench")]
fn benchmark(
    watchdog: &Watchdog,
    display: &mut Display,
    window: &DeviceWindow,
) -> Result<(), Error> {
    if COMPARE_REGIONS {
        println!("P4REGIONS OFF");
        watchdog.paused(|| board_bench::run(display, window))?;
        femtochess_retro::rv32::install_regions(jit::region::publish);
        println!("P4REGIONS ON");
    }
    watchdog.paused(|| board_bench::run(display, window))
}

/// The board brought up, with nothing left to install at this start.
struct Start {
    partition: EspDefaultNvsPartition,
    board: Board,
    /// The C6 module's bring-up, under way since step 3.
    radio: Option<net::Pending>,
    /// What the application does with the card.
    content: Content,
    /// What it says of the crash before this start.
    recovery: Option<Recovery>,
    watchdog: Watchdog,
    fonts: Unpacked,
}

impl Start {
    /// Steps 1 to 14, and from 3 on the C6 module's on its own thread (18); then the install mode
    /// (#58), when an install was asked for or the starts before this one crashed: it does not
    /// return when something installs, and the radio waits until it is known.
    fn bring_up(
        assets: &mut Unpacking,
        last_crash: Option<&LastCrash>,
        progress: &mut Progress,
    ) -> Result<Start, Error> {
        // The NVS, before the drivers: the install mode's and the rescue's (#58) count of the
        // failed starts, and the install asked for.
        let partition = EspDefaultNvsPartition::take()?;
        let mut install_store = NvsStore::open(partition.clone())?;
        let early = install::early(&mut install_store);
        let mut radio = None;
        let may_install = early.may_install();
        // From here on every wait is bounded: longer, it hangs. (The kernels' check before takes
        // its time.)
        let watchdog = Watchdog::watch()?;
        progress.stage("the bring-up");
        let mut board = board::bring_up(|| {
            if !may_install {
                radio = net::start();
            }
        });
        let fonts = assets.wait()?;
        tasks::report("bring-up");
        watchdog.feed();
        if !board.card() {
            warn!("no SD card at {SD}: no Maia, no Gaia, no books, voices nor ROMs; nothing saved");
        }
        // The crash before this start, on the card before anything else may crash.
        let recovery = last_crash
            .map(|crash| crash.save(board.card(), early.failed_starts(), early.content()));
        if may_install {
            progress.stage("the install mode");
            install::run(&early, &mut board, &mut install_store, &watchdog, fonts);
            radio = net::start();
        }
        progress.stage("the drivers' start");
        Ok(Start {
            partition,
            board,
            radio,
            content: early.content(),
            recovery,
            watchdog,
            fonts,
        })
    }

    /// Maia's passes with the board's kernels and with Rust's, with its int8 weights on the card, and
    /// the check's verdict; then Gaia's evaluations and searches, with its network on the card. The
    /// board's kernels stay installed whatever they say.
    #[cfg(feature = "pie-check")]
    fn check_engines(&self, kernels: pie_check::Verdicts) {
        self.watchdog.paused(|| {
            pie_check::maia(std::path::Path::new(SD), kernels.maia);
            pie_check::gaia(std::path::Path::new(SD), kernels.gaia);
        });
    }

    /// The wall clock: the system's time, the RTC's, and whether it was set by hand (the NVS).
    fn clock(&self) -> BoardClock {
        let store = self.store().map_err(|e| warn!("the clock's NVS: {e}"));
        BoardClock::new(self.board.clock(), store.ok())
    }

    /// The NVS's store of the game in progress and of the firmware's own keys, opened again.
    fn store(&self) -> std::io::Result<NvsStore> {
        NvsStore::open(self.partition.clone())
    }
}

/// The e-board's reader, on its thread.
struct EBoard {
    events: Receiver<BoardEvent>,
    requests: Sender<BoardRequest>,
}

impl EBoard {
    /// Step 16: the USB host, then the reader. It looks for Bluetooth boards too, once `bluetooth`
    /// has them (step 19).
    fn start(board: &Board, bluetooth: &Arc<OnceLock<Boards>>) -> Option<EBoard> {
        let host = usb::bring_up(board)?;
        EBoard::read_by(|events, requests| {
            let bluetooth = Arc::clone(bluetooth);
            usb::spawn_reader(&host, board.voltmeter(), bluetooth, events, requests)
        })
    }

    fn read_by(
        spawn: impl FnOnce(
            Sender<BoardEvent>,
            Receiver<BoardRequest>,
        ) -> std::io::Result<JoinHandle<()>>,
    ) -> Option<EBoard> {
        let (events_tx, events) = mpsc::channel();
        let (requests, requests_rx) = mpsc::channel();
        match spawn(events_tx, requests_rx) {
            Ok(_) => Some(EBoard { events, requests }),
            Err(e) => {
                error!("no thread for the e-board's reader: {e}");
                None
            }
        }
    }
}

/// What the board has on it, but its radio: the last steps of the bring-up.
struct Devices {
    display: Display,
    window: DeviceWindow,
    /// The LCD started: without it, the screen is drawn in memory.
    lcd: bool,
    touch: Option<Touch>,
    eboard: Option<EBoard>,
    /// For the e-board's reader, once Bluetooth LE is up.
    bluetooth_boards: Arc<OnceLock<Boards>>,
    codec: Option<Codec>,
}

impl Devices {
    /// Steps 15 to 17: the first screen, the USB host and the e-board's reader, the sound's codec
    /// and its I2S, with the microphones' when they `record`, or when the card has what understands
    /// the voice commands.
    fn start(start: &mut Start, record: bool) -> Result<Devices, Error> {
        let lcd = start.board.take_lcd();
        let touch = start.board.take_touch();
        let lcd_started = lcd.is_some();
        let (display, window) = Display::start(lcd, &start.board, start.fonts)
            .map_err(|e| format!("the screen: {e}"))?;
        let bluetooth_boards = Arc::new(OnceLock::new());
        let eboard = EBoard::start(&start.board, &bluetooth_boards);
        let understands = || {
            let mut languages = Language::ALL.into_iter();
            languages.any(|l| {
                Path::new(SD)
                    .join(femtochess_voice_commands::path(l))
                    .exists()
            })
        };
        let microphones = record || start.board.card() && understands();
        let codec = audio::bring_up(&start.board, microphones);
        Ok(Devices {
            display,
            window,
            lcd: lcd_started,
            touch,
            eboard,
            bluetooth_boards,
            codec,
        })
    }

    /// The voice recorder in the application's place (#104), which starts again after it.
    fn record(mut self, start: &Start) -> ! {
        let touches = self.touch.and_then(touches);
        let mut power = Power::Restart;
        if let (Some(codec), Some(touches)) = (self.codec, &touches) {
            let language = sdcard::language();
            let recorded = start.watchdog.paused(|| {
                recorder::run(
                    codec,
                    &start.board,
                    touches,
                    &mut self.display,
                    &self.window,
                    language,
                )
            });
            match recorded {
                Ok(asked) => power = asked,
                Err(e) => error!("the voice recorder: {e}"),
            }
        }
        power_off(power, &start.board)
    }
}

/// What plays, and what hears.
struct Sound {
    speaker: Option<OpenSpeaker>,
    microphone: Option<Box<dyn Microphone>>,
}

/// The microphones, when the codec started with them.
fn microphone(codec: Option<&Codec>, board: &Board) -> Option<Box<dyn Microphone>> {
    codec.filter(|codec| codec.hears())?;
    let bus = board.i2c()?;
    Some(Box::new(audio::OnDemand { bus }))
}

/// Opens the loudspeaker, its thread with it: when the application's sounds are on.
fn speaker(codec: Codec, board: &Board) -> OpenSpeaker {
    let amplifier = board.amplifier();
    Box::new(move || {
        Speaker::start(codec, amplifier)
            .map(|speaker| Box::new(speaker) as Box<dyn AudioOut>)
            .map_err(|e| std::io::Error::new(e.kind(), format!("no thread for the sound: {e}")))
    })
}

/// What goes through the C6 module, waited for.
struct Links {
    network: Option<femtochess_app::Network>,
    clock: Option<net::Clock>,
    phone: Option<Box<dyn BleUart>>,
}

impl Links {
    /// Steps 18 and 19: Wi-Fi, then Bluetooth LE on the same module, whose e-boards go to `boards`,
    /// for the reader that looks for them while no board is connected.
    fn wait(start: &mut Start, boards: Option<&OnceLock<Boards>>) -> Links {
        start.watchdog.feed();
        let (network, clock, bluetooth) = match start.radio.take().map(net::Pending::finish) {
            Some(((network, clock), bluetooth)) => (Some(network), Some(clock), Some(bluetooth)),
            None => (None, None, None),
        };
        tasks::report_live("network");
        // Built for esp-emu: the releases' dataset served by the test server.
        #[cfg(feature = "emu")]
        let network = network.map(emu::mirror_releases);
        start.watchdog.feed();
        let ready = match bluetooth {
            Some(bluetooth) => bluetooth.finish(),
            None => {
                board::skipped(ble::STEP, ble::WHAT, "no radio's thread (step 18)");
                None
            }
        };
        let phone = ready.map(
            |Ready {
                 uart,
                 boards: found,
             }| {
                if let Some(boards) = boards {
                    let _ = boards.set(found);
                }
                tasks::report_live("bluetooth");
                Box::new(uart) as Box<dyn BleUart>
            },
        );
        Links {
            network,
            clock,
            phone,
        }
    }
}

#[cfg(feature = "emu")]
impl Links {
    fn check(&self) {
        if let Some(network) = &self.network
            && let Err(e) = emu::spawn_network_check(network.http.clone(), network.local.clone())
        {
            warn!("emu: no thread for the network's check: {e}");
        }
    }
}

/// What started, of what the board has.
struct Present {
    lcd: bool,
    touch: bool,
    eboard: bool,
    audio_out: bool,
    wifi: bool,
    ble: bool,
}

impl Present {
    /// What the board offers today: the screen and its touch panel when they started, the e-board's
    /// link when the USB host started (a board missing is then lost, as one unplugged), the
    /// loudspeaker when the codec answered and its I2S started, the card when it is mounted,
    /// networking through the C6 station or the P4 Ethernet port, Bluetooth LE when NimBLE is in
    /// sync with the module's controller, two cores, the PSRAM left, Maia and Gaia together, the
    /// microphones with the loudspeaker. Of these, the e-board's link, Wi-Fi, Bluetooth and the
    /// loudspeaker are on the board (the C6 module with it): missing, they failed at the start (the
    /// card is not: an empty slot is no failure).
    fn capabilities(&self, board: &Board) -> Capabilities {
        Capabilities {
            screen: self.lcd.then_some(Screen {
                width: femtochess_ui::WIDTH as u16,
                height: femtochess_ui::HEIGHT as u16,
                pixel_pitch_um: 99,
                touch: self.touch,
            }),
            eboard: self.eboard,
            card: board.card(),
            ble: self.ble,
            wifi: self.wifi,
            audio_out: self.audio_out,
            // The ES7210 on the ES8311's I2S port (#104): the voice recorder and the voice commands
            // find out whether it answers.
            microphone: self.audio_out,
            engine_memory: tasks::free_psram(),
            // Maia in int8 on the PIE (#155: 5.1 MiB of weights, 0.9 MiB of workspace) and Gaia
            // (its 8 MB table, its search's data, its network and its stack: some 16.4 MiB) fit in
            // the PSRAM together, with the screen's frames, the network's and the voice's buffers
            // (`docs/book/board/memory.md`, "The engines: memory, stacks and load times", measured
            // under esp-emu): the tutor is whole (#90), and a hint or an analysis against Maia
            // leaves Maia in memory.
            maia_and_gaia: true,
            cores: 2,
            failed: [
                (Part::Eboard, self.eboard),
                (Part::Wifi, self.wifi),
                (Part::Ble, self.ble),
                (Part::AudioOut, self.audio_out),
            ]
            .into_iter()
            .filter(|&(_, up)| !up)
            .map(|(part, _)| part)
            .collect(),
        }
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

/// The screen while the application is built.
struct Boot<'a> {
    watchdog: &'a Watchdog,
    progress: &'a mut Progress,
    #[cfg(any(feature = "emu", feature = "faults"))]
    fault: &'a fault::Planned,
    display: &'a mut Display,
    window: &'a DeviceWindow,
    drawn: Instant,
}

impl Boot<'_> {
    /// Builds the application: the card read, its engine, the network's services.
    fn build(mut self, config: Config, parts: Parts) -> Result<Rc<RefCell<App>>, Error> {
        let app = App::new_with_progress(config, parts, |stage, lang| self.show(stage, lang))?;
        self.watchdog.feed();
        let timings = app.timings();
        info!(
            "the application started in {:?}, its engine built in {:?}",
            timings.start, timings.engine
        );
        tasks::report_live("started");
        Ok(Rc::new(RefCell::new(app)))
    }

    /// Drawing after each individual ROM would slow down the scan. Show every stage,
    /// the first and last counts, and at most two intermediate updates a second.
    fn show(&mut self, stage: BootStage, lang: Language) {
        self.watchdog.feed();
        self.progress.language(lang);
        self.progress.stage(match stage {
            BootStage::Hardware => "starting the application",
            BootStage::Tables => "reading the endgame tables",
            BootStage::Engine => "building the engine",
            BootStage::Roms { .. } => "reading the ROMs",
            BootStage::Openings => "reading the openings",
        });
        #[cfg(any(feature = "emu", feature = "faults"))]
        if matches!(stage, BootStage::Roms { .. }) {
            self.fault.read_roms();
        }
        if let BootStage::Roms { checked, total } = stage
            && checked > 0
            && checked < total
            && self.drawn.elapsed() < SCAN_DRAWN_EVERY
        {
            return;
        }
        self.window.show_boot(stage, lang);
        self.display.refresh(self.window.window());
        self.drawn = Instant::now();
    }
}

/// The backlight, which the screen saver switches.
struct Backlight {
    /// What it was last set to: `None` after a setting that failed, which may have changed it.
    brightness: Option<u8>,
    retry_at: Instant,
}

impl Backlight {
    /// As the first screen left it.
    fn on() -> Backlight {
        Backlight {
            brightness: Some(100),
            retry_at: Instant::now(),
        }
    }

    fn set(&mut self, brightness: u8, board: &Board, now: Instant) {
        if self.brightness == Some(brightness) || now < self.retry_at {
            return;
        }
        match board.set_backlight(brightness) {
            Ok(()) => self.brightness = Some(brightness),
            Err(e) => {
                // A partial I²C write may have changed the brightness.
                self.brightness = None;
                self.retry_at = now + BACKLIGHT_RETRY;
                warn!("screen saver: backlight: {e}");
            }
        }
    }
}

/// The application, running.
struct Running<'a> {
    battery: Option<board::battery::PowerMonitor>,
    app: Rc<RefCell<App>>,
    screen: femtochess_ui::Screen,
    board: &'a Board,
    network_clock: Option<net::Clock>,
    clock: BoardClock,
    console: Option<improv::Console>,
    #[cfg(any(feature = "emu", feature = "faults"))]
    fault: &'a mut fault::Planned,
    /// No screen is drawn yet.
    first: bool,
    reported: Instant,
    /// `None` without an LCD.
    backlight: Option<Backlight>,
}

impl Program for Running<'_> {
    fn window(&self) -> &Window {
        self.screen.window().window()
    }

    #[cfg(any(feature = "emu", feature = "faults"))]
    fn begin(&mut self) {
        self.fault.happen();
    }

    fn touched(&mut self) {
        self.app.borrow_mut().touch_activity();
    }

    fn turn(&mut self) -> Option<Power> {
        let mut app = self.app.borrow_mut();
        if let Some(battery) = &mut self.battery {
            let reading = battery.latest(app.charge_light());
            app.set_battery(reading);
        }
        app.tick();
        if let Some(network) = &mut self.network_clock {
            network.poll(&self.clock);
        }
        if let Some(console) = &mut self.console {
            console.tick(&app);
        }
        let power = app.power_due()?;
        app.close();
        Some(power)
    }

    fn show(&mut self) {
        self.app.borrow().draw(&self.screen);
    }

    fn drawn(&mut self, took: Duration) {
        if self.first {
            self.first = false;
            info!("the first screen drawn in {took:?}");
            tasks::report_live("first screen");
        }
    }

    fn end(&mut self, began: Instant) {
        if let Some(backlight) = &mut self.backlight {
            backlight.set(self.app.borrow().brightness(), self.board, began);
        }
        if self.reported.elapsed() >= REPORT_EVERY {
            self.reported = Instant::now();
            tasks::report_live("running");
        }
    }

    fn rest(&self, spent: Duration) -> Duration {
        femtochess_app::TICK.saturating_sub(spent)
    }
}

/// The diagnostic runs before the first screen. The application reuses the same loudspeaker.
#[cfg(feature = "test-sound")]
fn test_sound(open: OpenSpeaker) -> Option<OpenSpeaker> {
    match open() {
        Ok(mut speaker) => {
            info!("sound: the test sound played (an A, 440 Hz, 600 ms)");
            let (mut tone, playback) = femtochess_audio::mixer::mixer();
            tone.cue(audio::test_tone().into());
            speaker.play(Box::new(playback));
            if let Some(pack) = option_env!("FEMTOCHESS_TEST_VOICE") {
                use femtochess_platform::{ThreadClass, Threads};

                // Opus needs the voice worker's stack even for a short diagnostic.
                let clips = tone.sentence(TEST_REPEATS);
                let decode = move || {
                    if let Err(e) = test_voice(pack, clips) {
                        error!("sound: test voice: {e}");
                    }
                };
                if let Err(e) = tasks::AppThreads.spawn(ThreadClass::Voice, Box::new(decode)) {
                    error!("sound: starting test voice: {e}");
                }
            }
            let deadline = Instant::now() + Duration::from_secs(8);
            while tone.busy() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if tone.busy() {
                error!("sound: test playback timed out");
            } else {
                info!("sound: test playback finished");
            }
            Some(Box::new(move || Ok(speaker)))
        }
        Err(e) => {
            error!("sound: {e}");
            None
        }
    }
}

#[cfg(feature = "test-sound")]
const TEST_REPEATS: usize = 2;

#[cfg(feature = "test-sound")]
fn test_voice(pack: &str, mut clips: femtochess_audio::mixer::Clips) -> Result<(), Error> {
    let files = femtochess_app::FolderFiles::new(SD.into());
    let mut voice = femtochess_app::open_voice(&files, pack)?()?;
    let ids = femtochess_audio::voice::sample();
    for trial in 1..=TEST_REPEATS {
        let start = Instant::now();
        let samples = voice
            .sentence(&ids, audio::RATE)?
            .ok_or_else(|| std::io::Error::other("incomplete test voice"))?;
        let micros = start.elapsed().as_micros();
        info!(
            "sound: sentence {trial}, {} samples in {micros} us",
            samples.len()
        );
        clips.push(samples);
    }
    Ok(())
}

/// Switches the board off or restarts it, the amplifier off first (against a pop as the codec's
/// clocks stop).
fn power_off(power: Power, board: &Board) -> ! {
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
            system::deep_sleep()
        }
    }
}
