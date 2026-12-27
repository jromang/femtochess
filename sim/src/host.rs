//! The device that the PC is: its parts behind the platform's traits, less what the command line
//! takes away, and what it asks of the application.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use femtochess_app::{Config, Makers, Network, Overrides, Parts, Updates};
use femtochess_audio::Level;
use femtochess_core::eboard::{BoardEvent, BoardRequest};
use femtochess_platform::{AudioOut, BleUart, Capabilities, Microphone, Part, Screen, Secrets};
use femtochess_ui_model::LinkStatus;
use femtochess_update::{Source, Trusted};

use crate::args::Clock;
use crate::microphone::{PcMicrophone, Recording};
use crate::{Args, Error, clock, localnet, net, secrets, speaker, storage, store, threads};
use crate::{update, wifi};

/// The Wi-Fi set-up page's port on the PC (the board uses 80; Lichess's sign-in has 8645).
const WIFI_PORT: u16 = 8646;

/// The folder that stands for the SD card.
pub(crate) struct Card {
    root: PathBuf,
    /// The simulator's own, which nobody named.
    default: bool,
}

impl Card {
    /// The command line's, else the simulator's own, made at its first run.
    pub(crate) fn of(args: &Args, scripted: bool) -> Result<Card, Error> {
        if args.lacks(Part::Card) {
            // No card in the slot: a folder that is not there.
            let none = format!("femtochess-no-card-{}", std::process::id());
            return Ok(Card {
                root: std::env::temp_dir().join(none),
                default: false,
            });
        }
        let own = storage::default_root();
        let root = args.sd.clone().unwrap_or_else(|| own.clone());
        let default = root == own;
        if default {
            #[cfg(feature = "desktop-bundle")]
            crate::bundle::install(&root)?;
            if !scripted {
                std::fs::create_dir_all(&root)?;
            }
        }
        Ok(Card { root, default })
    }
}

/// What the PC asks of the application. The scripted runs are silent unless asked, and look for
/// no release by themselves.
pub(crate) fn config(args: &Args, scripted: bool, card: &Card, link_status: LinkStatus) -> Config {
    Config {
        scripted,
        seed: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64),
        link_status,
        maia_dir: Some(maia_dir()),
        // A custom --sd directory keeps the usual desktop f32 default.
        maia_int8: cfg!(feature = "desktop-bundle") && card.default,
        rom_directory: None,
        list_folder: None,
        makers: Makers::default(),
        overrides: Overrides {
            engine: args.engine.clone(),
            elo: args.elo,
            sounds: args.sounds().or(scripted.then_some(Level::Off)),
            voice: args
                .voice
                .clone()
                .map(|name| Some(name).filter(|name| name != "off")),
            book: args.book.clone(),
            rest_after: None,
            language: args.language,
        },
        updates: Updates {
            source: Source {
                base: args
                    .update_base
                    .clone()
                    .unwrap_or_else(|| femtochess_update::BASE.to_string()),
                trusted: if args.update_test_key {
                    Trusted::ReleaseAndTest
                } else {
                    Trusted::Release
                },
                board: femtochess_update::BOARD.to_string(),
            },
            automatic: !scripted,
        },
        recovery: None,
        web_port: None,
    }
}

pub(crate) fn parts(
    args: &Args,
    scripted: bool,
    card: Card,
    board: Receiver<BoardEvent>,
    board_requests: Sender<BoardRequest>,
) -> Result<Parts, Error> {
    let phone = match args.pegasus().filter(|_| !args.lacks(Part::Ble)) {
        Some(name) => phone(name)?,
        None => None,
    };
    // The firmware's version, remembered across the interactive runs.
    let memory = (!scripted).then(update::SimUpdate::default_memory);
    let space_of = card.root.clone();
    let microphone: Box<dyn Microphone> = match &args.microphone {
        Some(file) => Box::new(Recording::read(file)?),
        None => Box::new(PcMicrophone),
    };
    Ok(Parts {
        capabilities: capabilities(args, phone.is_some()),
        store: Box::new(store::FolderStore::new()),
        clock: Box::new(clock::PcClock::new(args.clock == Clock::Set)),
        uptime: Box::new(Instant::now()),
        secrets: Box::new(|| Box::new(secrets::FileSecrets::new()) as Box<dyn Secrets>),
        threads: Arc::new(threads::StdThreads),
        board: Some(board),
        board_requests: Some(board_requests),
        speaker: Some(Box::new(|| {
            speaker::Speaker::open()
                .map(|s| Box::new(s) as Box<dyn AudioOut>)
                .map_err(std::io::Error::other)
        })),
        microphone: Some(microphone),
        phone,
        network: Some(Network {
            wifi: Some(Box::new(wifi::SimWifi)),
            wifi_port: WIFI_PORT,
            http: Arc::new(net::UreqHttp::new()),
            local: Arc::new(localnet::PcNetwork::new()),
        }),
        free_space: Some(Arc::new(move || update::free_space(&space_of))),
        update: Some(Box::new(update::SimUpdate::new(card.root.clone(), memory))),
        card: card.root,
    })
}

/// The PC has it all, less what the command line takes away; the radio is the
/// PC's network.
fn capabilities(args: &Args, phone: bool) -> Capabilities {
    let mut capabilities = Capabilities {
        screen: Some(Screen {
            width: femtochess_ui::WIDTH as u16,
            height: femtochess_ui::HEIGHT as u16,
            pixel_pitch_um: 99,
            touch: true,
        }),
        eboard: true,
        card: true,
        ble: phone,
        wifi: true,
        audio_out: true,
        microphone: true,
        engine_memory: usize::MAX,
        // The PC holds Maia and Gaia together: the whole tutor (#90).
        maia_and_gaia: true,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get().min(255) as u8),
        failed: args.failed(),
    };
    for part in Part::ALL.into_iter().filter(|&part| args.lacks(part)) {
        capabilities.set(part, false);
    }
    capabilities
}

/// The PC's Bluetooth as a Pegasus board's, under `name`; none when BlueZ does not serve it.
#[cfg(target_os = "linux")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "the other systems refuse the option"
)]
fn phone(name: &str) -> Result<Option<Box<dyn BleUart>>, Error> {
    Ok(match crate::ble::BluezUart::start(name) {
        Ok(uart) => {
            eprintln!("advertising as {name}: connect a phone app to use the board");
            Some(Box::new(uart))
        }
        Err(e) => {
            eprintln!("no Bluetooth: {e}");
            None
        }
    })
}

#[cfg(not(target_os = "linux"))]
fn phone(_: &str) -> Result<Option<Box<dyn BleUart>>, Error> {
    Err(Error::NoBluetooth)
}

/// Where tools/maia3 writes Maia's weights, after the card: `$FEMTOCHESS_MAIA3_DIR`, by default
/// `~/.cache/femtochess` (where the golden tests look too).
fn maia_dir() -> PathBuf {
    std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".cache/femtochess")))
        .unwrap_or_else(storage::data_dir)
}
