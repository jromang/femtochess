//! FemtoChess on the desktop: the device's screen in a window, played on an emulated e-board
//! (a second window) or on a real board plugged into the PC: the e-board, a Certabo, a
//! Saitek OSA or a Millennium ChessLink on a serial port, a Chessnut on a USB HID device.
//!
//! The application is the boards' (`femtochess-app`); the simulator is one more board: the PC's
//! parts behind the platform's traits (folders for the SD card, the NVS and the secrets, the sound
//! card, BlueZ, serial ports and the emulated e-board, the windows), the command line and the
//! scripted runs.
//!
//! Usage: `femtochess-sim [--chooser] [--trace-board] [--port /dev/ttyACM0] [--board eboard|certabo|chesslink|chessnut|osa] [--baud RATE]
//! [--snapshots DIR | --capabilities-demo DIR]
//! [--engine NAME] [--elo N] [--without wifi,ble,audio,eboard,card] [--failed wifi,…]
//! [--clock unset] [--language fr] [--update-base URL] [--update-test-key]`
//!
//! The updates (#58): the releases from `--update-base` (a test server; FemtoChess's by default),
//! signed by the release key, or by the test key too with `--update-test-key`. The firmware's
//! install is pretended: logged, and its version remembered for the next run
//! (`~/.local/share/femtochess/firmware-version`, which a simulator of another version ignores).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
mod ble;
#[cfg(feature = "desktop-bundle")]
mod bundle;
mod capabilities_demo;
mod chooser;
mod clock;
mod demo;
mod diagnostics;
mod eboard;
mod links;
mod localnet;
mod net;
mod secrets;
mod speaker;
mod storage;
mod store;
mod threads;
mod update;
mod wifi;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use femtochess_app::{App, Config, Makers, Network, Overrides, Parts};
use femtochess_audio::Level;
use femtochess_core::reader;
use femtochess_eboard_proto::pegasus;
use femtochess_eboard_proto::{BoardEmulator, Field, PieceCode};
use femtochess_platform::{AudioOut, BleUart, BoardKind, Capabilities, Part, Secrets};
use femtochess_ui::DeviceWindow;
use femtochess_ui::platform::{self, SoftwarePlatform};
use femtochess_ui_model::{Language, LinkStatus, Power};
use slint::ComponentHandle;

/// The Wi-Fi set-up page's port on the PC (the board uses 80; Lichess's sign-in has 8645).
const WIFI_PORT: u16 = 8646;

/// Where the pieces come from, and whether to run the scripted demo.
enum Mode {
    Emulated,
    Connected(links::PcBoard, Box<dyn femtochess_platform::BoardLink>),
    /// A real board: on this port (else the first known board plugged in), of this kind (else
    /// as its USB IDs say).
    Real {
        port: Option<String>,
        kind: Option<BoardKind>,
    },
    Snapshots(std::path::PathBuf),
    /// The screens that follow what the device has (with `--without`, `--failed`).
    CapabilitiesDemo(std::path::PathBuf),
}

struct Args {
    baud: Option<u32>,
    trace_board: bool,
    chooser: bool,
    mode: Mode,
    /// The folder standing for the SD card.
    sd: std::path::PathBuf,
    /// `provisional`, a Maia-3 model name (`maia3-5m`, `maia3-23m`; in int8 `maia3-5m-int8`,
    /// #155) or a weights file.
    engine: Option<String>,
    /// Forces the Elo at start-up, over the preferences.
    elo: Option<u32>,
    sounds: Option<Level>,
    /// `--voice NAME|off`, over the preferences.
    #[expect(
        clippy::option_option,
        reason = "asked or not, and what for: a type of its own comes with #285"
    )]
    voice: Option<Option<String>>,
    /// An opening book file, over the preferences.
    book: Option<std::path::PathBuf>,
    /// The name to advertise as a Pegasus board, when the emulation is on.
    ble: Option<String>,
    /// The parts the device is to lack, as a board without them: `--without`.
    without: Vec<Part>,
    /// The parts the device is to have, but which did not start: `--failed`.
    failed: Vec<Part>,
    /// The wall clock starts without a time, as a board's that lost it: `--clock unset`.
    clock_unset: bool,
    /// The screens' language for this run, over the preferences: `--language fr`.
    language: Option<Language>,
    /// Where the releases are: `--update-base URL`.
    update_base: Option<String>,
    /// Releases signed by the test key are taken too: `--update-test-key`.
    update_test_key: bool,
}

const USAGE: &str = "usage: femtochess-sim [--chooser] [--trace-board] [--port /dev/ttyACM0|/dev/hidraw3] [--board eboard|certabo|chesslink|chessnut|osa] [--baud RATE] \
[--snapshots DIR | --capabilities-demo DIR] \
[--without wifi,ble,audio,eboard,card] [--failed wifi,ble,audio,eboard,card] [--clock unset] \
[--engine provisional|maia3-5m|maia3-23m|maia3-5m-int8|FILE.safetensors|gaia|turochamp|microchess|rebel5|mm4|mm5|supercon|fexcelp|amsterd|dallas16|roma16] [--elo 1500] [--sd DIR] [--sounds off|essential|all] \
[--book FILE.bin] [--voice nl-dirkjan|en-m|…|off] [--language en|fr|de|nl|es|it] \
[--ble] [--ble-name NAME] [--update-base URL] [--update-test-key]";

#[expect(clippy::too_many_lines, reason = "to be split by #292")]
fn parse_args() -> Result<Args, String> {
    let mut parsed = Args {
        baud: None,
        trace_board: false,
        chooser: false,
        mode: Mode::Emulated,
        sd: storage::default_root(),
        engine: None,
        elo: None,
        sounds: None,
        voice: None,
        book: None,
        ble: None,
        without: Vec::new(),
        failed: Vec::new(),
        clock_unset: false,
        language: None,
        update_base: None,
        update_test_key: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| USAGE.to_string());
        match flag.as_str() {
            "--chooser" => parsed.chooser = true,
            "--trace-board" => parsed.trace_board = true,
            "--baud" => {
                let baud = value()?
                    .parse()
                    .ok()
                    .filter(|v| links::OSA_RATES.contains(v))
                    .ok_or_else(|| {
                        format!("expected --baud to be one of {:?}", links::OSA_RATES)
                    })?;
                parsed.baud = Some(baud);
            }
            "--port" | "--board" => {
                let value = value()?;
                let (mut port, mut kind) = match std::mem::replace(&mut parsed.mode, Mode::Emulated)
                {
                    Mode::Real { port, kind } => (port, kind),
                    _ => (None, None),
                };
                if flag == "--port" {
                    port = Some(value);
                } else {
                    kind = Some(links::parse_kind(&value).ok_or_else(|| USAGE.to_string())?);
                }
                parsed.mode = Mode::Real { port, kind };
            }
            "--snapshots" => parsed.mode = Mode::Snapshots(value()?.into()),
            "--capabilities-demo" => parsed.mode = Mode::CapabilitiesDemo(value()?.into()),
            "--update-base" => parsed.update_base = Some(value()?),
            "--update-test-key" => parsed.update_test_key = true,
            "--without" => parsed.without.extend(parts(&value()?)?),
            "--failed" => parsed.failed.extend(parts(&value()?)?),
            "--clock" => match value()?.as_str() {
                "unset" => parsed.clock_unset = true,
                "set" => parsed.clock_unset = false,
                _ => return Err(USAGE.to_string()),
            },
            "--language" => {
                parsed.language =
                    Some(Language::from_code(&value()?).ok_or_else(|| USAGE.to_string())?);
            }
            "--engine" => parsed.engine = Some(value()?),
            "--elo" => parsed.elo = Some(value()?.parse().map_err(|_| USAGE.to_string())?),
            "--sd" => parsed.sd = value()?.into(),
            "--book" => parsed.book = Some(value()?.into()),
            "--ble" => parsed.ble = Some(pegasus::DEFAULT_NAME.to_string()),
            "--ble-name" => parsed.ble = Some(value()?),
            "--voice" => {
                parsed.voice = Some(match value()?.as_str() {
                    "off" => None,
                    name => Some(name.to_string()),
                });
            }
            "--sounds" => {
                parsed.sounds = Some(match value()?.as_str() {
                    "off" => Level::Off,
                    "essential" => Level::Essential,
                    "all" => Level::All,
                    _ => return Err(USAGE.to_string()),
                });
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    if parsed.baud.is_some()
        && !matches!(
            parsed.mode,
            Mode::Real {
                kind: Some(BoardKind::SaitekOsa),
                ..
            }
        )
    {
        return Err("--baud requires --board osa".into());
    }
    Ok(parsed)
}

/// The parts a list names: `wifi,ble,audio,eboard,card`.
fn parts(list: &str) -> Result<Vec<Part>, String> {
    list.split(',')
        .map(|name| match name.trim() {
            "wifi" => Ok(Part::Wifi),
            "ble" | "bluetooth" => Ok(Part::Ble),
            "audio" | "sound" => Ok(Part::AudioOut),
            "eboard" => Ok(Part::Eboard),
            "card" => Ok(Part::Card),
            _ => Err(USAGE.to_string()),
        })
        .collect()
}

/// Where tools/maia3 writes Maia's weights, after the card: `$FEMTOCHESS_MAIA3_DIR`, by default
/// `~/.cache/femtochess` (where the golden tests look too).
fn maia_dir() -> std::path::PathBuf {
    std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".cache/femtochess")))
        .unwrap_or_else(storage::data_dir)
}

/// The application's messages and its updates' on the standard error, as they are (the other
/// crates' are not wanted).
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let target = metadata.target();
        (target.starts_with("femtochess_app") || target.starts_with("femtochess_update"))
            && metadata.level() <= log::Level::Info
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
            if record.target() == "femtochess_app" {
                diagnostics::app(&record.args().to_string());
            }
        }
    }

    fn flush(&self) {}
}

static STDERR: Stderr = Stderr;

#[expect(clippy::too_many_lines, reason = "to be split by #292")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if log::set_logger(&STDERR).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    let Args {
        baud,
        trace_board,
        chooser,
        mode,
        sd,
        engine,
        elo,
        sounds,
        voice,
        book,
        ble,
        without,
        failed,
        clock_unset,
        language,
        update_base,
        update_test_key,
    } = parse_args()?;
    // A device that lacks a part, or whose part failed, has none.
    let lacks = |part| without.contains(&part) || failed.contains(&part);
    // No card in the slot: a folder that is not there.
    let sd = if lacks(Part::Card) {
        std::env::temp_dir().join(format!("femtochess-no-card-{}", std::process::id()))
    } else {
        sd
    };
    #[cfg(not(target_os = "linux"))]
    let phone: Option<Box<dyn BleUart>> = if ble.is_some() {
        return Err("--ble requires Linux and BlueZ".into());
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let phone = match ble.filter(|_| !lacks(Part::Ble)) {
        Some(name) => {
            let uuids = ble::UartUuids {
                service: pegasus::SERVICE_UUID.parse()?,
                rx: pegasus::RX_UUID.parse()?,
                tx: pegasus::TX_UUID.parse()?,
            };
            match ble::BluezUart::start(&name, uuids) {
                Ok(uart) => {
                    eprintln!("advertising as {name}: connect a phone app to use the board");
                    Some(Box::new(uart) as Box<dyn BleUart>)
                }
                Err(e) => {
                    eprintln!("no Bluetooth: {e}");
                    None
                }
            }
        }
        None => None,
    };
    // The board's renderer: headless at scale 1 into RGB565 for the scripted runs, whose snapshots
    // are then the board's pixels; in windows on the desktop otherwise.
    let scripted = matches!(mode, Mode::Snapshots(_) | Mode::CapabilitiesDemo(_));
    // The scripted demo is silent unless asked; a missing sound card is not an error.
    let sounds = sounds.or(scripted.then_some(Level::Off));
    if scripted {
        SoftwarePlatform::install()?;
    } else if let Err(e) = slint::BackendSelector::new()
        .renderer_name("software".into())
        .select()
    {
        eprintln!("software renderer: {e}; drawing with the default one");
    }
    let mode = if matches!(mode, Mode::Emulated)
        && (chooser || (cfg!(any(windows, target_os = "macos")) && std::env::args_os().len() == 1))
    {
        let Some(choice) = chooser::choose(trace_board)? else {
            return Ok(());
        };
        choice
    } else {
        if !scripted && let Err(e) = diagnostics::start(trace_board) {
            eprintln!("Cannot start diagnostics: {e}");
        }
        mode
    };
    let default_card = !lacks(Part::Card) && sd == storage::default_root();
    if default_card {
        #[cfg(feature = "desktop-bundle")]
        bundle::install(&sd)?;
        #[cfg(not(feature = "desktop-bundle"))]
        if !scripted {
            std::fs::create_dir_all(&sd)?;
        }
    }
    let device = DeviceWindow::new()?;
    if scripted {
        platform::set_size(device.window(), femtochess_ui::WIDTH, femtochess_ui::HEIGHT);
    }

    let (board_tx, board_events) = mpsc::channel();
    let (requests_tx, requests) = mpsc::channel();
    let mut demo = None;
    let mut capabilities_demo = None;
    let mode = match mode {
        Mode::Real { ref port, kind } => {
            let board = match port {
                Some(path) => links::PcBoard::at(path, kind),
                None => links::PcBoard::find(kind).ok_or(
                    "no known board plugged in: give its port with --port (and its kind with \
                     --board)",
                )?,
            };
            let board = match baud {
                Some(baud) => board.with_osa_baud(baud),
                None => board,
            };
            let link = board.open()?;
            Mode::Connected(board, link)
        }
        other => other,
    };
    // The firmware's version, remembered across the interactive runs; the card's free space.
    let memory = (!scripted).then(update::SimUpdate::default_memory);
    let mut real = None;
    let eboard_window = match mode {
        Mode::Real { .. } => unreachable!(),
        Mode::Connected(board, link) => {
            eprintln!("board on {}: {}", board.path, board.how);
            // Unplugged, the board is looked for again until it is back.
            let again = board.clone();
            reader::spawn_reconnecting(link, move || again.open(), board_tx, requests)?;
            real = Some(board);
            None
        }
        Mode::Emulated | Mode::Snapshots(_) | Mode::CapabilitiesDemo(_) => {
            diagnostics::event("virtual board");
            let emulator = Arc::new(Mutex::new(BoardEmulator::new()));
            let again = emulator.clone();
            reader::spawn_reconnecting(
                Box::new(links::EmulatedLink::new(emulator.clone())),
                move || links::EmulatedLink::open(again.clone()),
                board_tx,
                requests,
            )?;
            if let Mode::Snapshots(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                demo = Some(demo::Demo::new(dir.clone(), emulator.clone()));
            }
            if let Mode::CapabilitiesDemo(dir) = &mode {
                std::fs::create_dir_all(dir)?;
                capabilities_demo = Some(capabilities_demo::CapabilitiesDemo::new(dir.clone()));
            }
            let window = eboard::open(emulator)?;
            if scripted {
                platform::set_size(window.window(), 544, 652);
            }
            Some(window)
        }
    };

    // The PC has it all but a microphone, less what the command line takes away; the radio is
    // the PC's network.
    let mut capabilities = Capabilities {
        screen: Some(femtochess_platform::Screen {
            width: femtochess_ui::WIDTH as u16,
            height: femtochess_ui::HEIGHT as u16,
            pixel_pitch_um: 99,
            touch: true,
        }),
        eboard: true,
        card: true,
        ble: phone.is_some(),
        wifi: true,
        audio_out: true,
        microphone: false,
        engine_memory: usize::MAX,
        // The PC holds Maia and Gaia together: the whole tutor (#90).
        maia_and_gaia: true,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get().min(255) as u8),
        failed: failed.clone(),
    };
    for part in Part::ALL.into_iter().filter(|&part| lacks(part)) {
        capabilities.set(part, false);
    }
    let config = Config {
        scripted,
        seed: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64),
        link_status: match &real {
            Some(board) => LinkStatus::WaitingOn(board.path.clone()),
            None => LinkStatus::Quiet,
        },
        maia_dir: Some(maia_dir()),
        // A custom --sd directory keeps the usual desktop f32 default.
        maia_int8: cfg!(feature = "desktop-bundle") && default_card,
        rom_directory: None,
        list_folder: None,
        makers: Makers::default(),
        overrides: Overrides {
            engine,
            elo,
            sounds,
            voice,
            book,
            rest_after: None,
            language,
        },
        // Looked for by itself as a board does, but in the scripted runs.
        updates: femtochess_app::Updates {
            source: femtochess_update::Source {
                base: update_base.unwrap_or_else(|| femtochess_update::BASE.to_string()),
                trusted: if update_test_key {
                    femtochess_update::Trusted::ReleaseAndTest
                } else {
                    femtochess_update::Trusted::Release
                },
                board: femtochess_update::BOARD.to_string(),
            },
            automatic: !scripted,
        },
        web_port: None,
    };
    let update = update::SimUpdate::new(sd.clone(), memory);
    let space_of = sd.clone();
    let free_space: femtochess_app::FreeSpace = Arc::new(move || update::free_space(&space_of));
    let parts = Parts {
        capabilities,
        card: sd,
        store: Box::new(store::FolderStore::new()),
        clock: Box::new(clock::PcClock::new(!clock_unset)),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(secrets::FileSecrets::new()) as Box<dyn Secrets>),
        threads: Arc::new(threads::StdThreads),
        board: Some(board_events),
        board_requests: Some(requests_tx),
        speaker: Some(Box::new(|| {
            speaker::Speaker::open().map(|s| Box::new(s) as Box<dyn AudioOut>)
        })),
        phone,
        // The computers of the network, for their engines: never in the scripted runs.
        network: Some(Network {
            wifi: Some(Box::new(wifi::SimWifi)),
            wifi_port: WIFI_PORT,
            http: Arc::new(net::UreqHttp::new()),
            local: Arc::new(localnet::PcNetwork::new()),
        }),
        free_space: Some(free_space),
        update: Some(Box::new(update)),
    };
    let app = Rc::new(RefCell::new(App::new(config, parts)?));

    // The screen's touches become the model's commands.
    let screen = femtochess_app::screen(&app, device.clone_strong());

    let timer = slint::Timer::default();
    {
        let app = app.clone();
        let eboard_weak = eboard_window.as_ref().map(slint::ComponentHandle::as_weak);
        timer.start(
            slint::TimerMode::Repeated,
            femtochess_app::TICK,
            move || {
                let mut app = app.borrow_mut();
                app.tick();
                if app.power_due().is_some() {
                    let _ = slint::quit_event_loop();
                }
                app.draw(&screen);
                let device = screen.window();
                if let (Some(demo), Some(eboard)) = (
                    demo.as_mut(),
                    eboard_weak.as_ref().and_then(slint::Weak::upgrade),
                ) && !demo.advance(app.session(), app.ui(), app.now(), device, &eboard)
                {
                    let _ = slint::quit_event_loop();
                }
                if let Some(script) = capabilities_demo.as_mut()
                    && !script.advance(app.now(), device)
                {
                    let _ = slint::quit_event_loop();
                }
            },
        );
    }

    diagnostics::event("simulator ready");
    device.show()?;
    if let Some(w) = &eboard_window {
        w.show()?;
    }
    slint::run_event_loop()?;
    let mut app = app.borrow_mut();
    app.close();
    diagnostics::event("simulator closed");
    // Restarted from the board (or for an update): the simulator starts again, with the same
    // arguments; never a scripted run.
    if !scripted && app.power() == Some(Power::Restart) {
        std::process::Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .spawn()?;
    }
    Ok(())
}
