//! Improv Serial on the USB console (`femtochess_wifi::improv`): right after flashing, the
//! installer's page (ESP Web Tools) offers to set Wi-Fi up over the same cable, the USB-C debug
//! port's USB-Serial-JTAG, whose output is the console's (ESP-IDF's secondary console).
//!
//! ESP-IDF's USB-Serial-JTAG driver is installed for the console's input, and the console's
//! output goes through it too (its VFS switched to the driver: a log line still never blocks
//! when no computer reads, the driver drops what it cannot send after 50 ms). A thread of its own
//! ([`start`], at the very start, so that the installer's first questions find an answer while
//! the board is still coming up) reads the console, answers what needs no Wi-Fi (the board's
//! state, its firmware), and passes the rest on: [`Console::tick`], from the application's loop,
//! hands the requests to the Wi-Fi service and its news back. Packets are written whole
//! (one write to the driver's buffer, which log lines cannot split), each after a newline, so
//! that one always starts a line as Improv's reader expects, and without ESP-IDF's console's
//! translation of `\n` into `\r\n` (a packet's bytes may be 0x0A).

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::sys::{self, esp};
use femtochess_app::App;
use femtochess_platform::WifiNetwork;
use femtochess_wifi::improv::{Action, DeviceInfo, Improv};
use femtochess_wifi::service::{Request, State};
use log::{info, warn};

use crate::tasks;

/// The driver's buffers: received (a packet is 266 bytes at most), sent (a list of networks).
const RECEIVE_BUFFER: u32 = 512;
const SEND_BUFFER: u32 = 2048;
/// How long a read waits for the console, between looks at the news.
const READ_WAIT: Duration = Duration::from_millis(50);
/// How long a reply may wait for room in the driver's buffer (no computer reading: dropped).
const WRITE_WAIT: Duration = Duration::from_millis(200);
const IMPROV_STACK: usize = 8 * 1024;

/// What the application's side tells the console's thread.
enum News {
    Wifi(State),
    Networks(Vec<WifiNetwork>),
}

/// The application's side of Improv: the installer's requests in, the Wi-Fi's news out.
pub(crate) struct Console {
    actions: Receiver<Action>,
    news: Sender<News>,
    /// The Wi-Fi's state last told.
    told: Option<State>,
}

/// Installs the console's driver and starts reading it on a thread of its own; `None` (logged)
/// when either fails: the board then has no Improv, the rest works.
pub(crate) fn start() -> Option<Console> {
    let mut config = sys::usb_serial_jtag_driver_config_t {
        tx_buffer_size: SEND_BUFFER,
        rx_buffer_size: RECEIVE_BUFFER,
    };
    // SAFETY: installed once, at the start, before any other task reads the console.
    if let Err(e) = esp!(unsafe { sys::usb_serial_jtag_driver_install(&raw mut config) }) {
        warn!("improv: no USB-Serial-JTAG driver ({e}): no Wi-Fi set-up from the installer");
        return None;
    }
    // SAFETY: switches the console's USB-Serial-JTAG output to the driver just installed.
    unsafe { sys::usb_serial_jtag_vfs_use_driver() };
    let (actions_tx, actions) = mpsc::channel();
    let (news, news_rx) = mpsc::channel();
    let spawned = tasks::spawn(
        c"improv",
        Core::Core0,
        4,
        IMPROV_STACK,
        Box::new(move || serve(&actions_tx, &news_rx)),
    );
    match spawned {
        Ok(_) => {
            info!("improv: Improv Serial on the USB console (USB-Serial-JTAG), for the installer");
            Some(Console {
                actions,
                news,
                told: None,
            })
        }
        Err(e) => {
            warn!("improv: no thread ({e}): no Wi-Fi set-up from the installer");
            None
        }
    }
}

/// The console's thread: what the installer sends, answered or passed on; the news written.
fn serve(actions: &Sender<Action>, news: &Receiver<News>) {
    let info = DeviceInfo {
        firmware: "FemtoChess".into(),
        // The version the board says it runs (under esp-emu, the one given at build time).
        version: crate::update::VERSION.into(),
        chip: "ESP32-P4".into(),
        name: "FemtoChess".into(),
    };
    let mut improv = Improv::new(info, &State::Starting);
    let wait = ticks(READ_WAIT);
    let mut buf = [0u8; 64];
    loop {
        // SAFETY: the driver is installed; it writes at most `buf.len()` bytes.
        let n = unsafe {
            sys::usb_serial_jtag_read_bytes(buf.as_mut_ptr().cast(), buf.len() as u32, wait)
        };
        if n > 0 {
            let out = improv.receive(&buf[..n as usize]);
            write(&out.reply);
            for action in out.actions {
                let _ = actions.send(action);
            }
        }
        for news in news.try_iter() {
            let reply = match news {
                News::Wifi(state) => improv.on_wifi(&state),
                News::Networks(networks) => improv.on_networks(&networks),
            };
            write(&reply);
        }
    }
}

/// Writes packets to the console, whole, after a newline.
fn write(packets: &[u8]) {
    if packets.is_empty() {
        return;
    }
    let mut bytes = Vec::with_capacity(packets.len() + 1);
    bytes.push(b'\n');
    bytes.extend_from_slice(packets);
    // SAFETY: the driver is installed; it copies `bytes` into its buffer whole, or not at all
    // within the wait.
    unsafe {
        sys::usb_serial_jtag_write_bytes(bytes.as_ptr().cast(), bytes.len(), ticks(WRITE_WAIT))
    };
}

/// `duration` in FreeRTOS ticks (at least one).
fn ticks(duration: Duration) -> u32 {
    (duration.as_millis() as u32 * sys::configTICK_RATE_HZ / 1000).max(1)
}

impl Console {
    /// From the application's loop: the installer's requests to the Wi-Fi service (or, without
    /// Wi-Fi, their failure), and the service's news to the installer.
    pub(crate) fn tick(&mut self, app: &App) {
        let service = app.wifi();
        while let Ok(action) = self.actions.try_recv() {
            match (service, action) {
                (Some(service), Action::Join { ssid, password }) => {
                    service.send(Request::Join { ssid, password });
                }
                (Some(service), Action::Scan) => service.send(Request::Scan),
                (None, Action::Join { .. }) => {
                    let _ = self.news.send(News::Wifi(State::Offline { failed: None }));
                }
                (None, Action::Scan) => {
                    let _ = self.news.send(News::Networks(Vec::new()));
                }
            }
        }
        let state = app.ui().wifi();
        if self.told.as_ref() != Some(state) {
            self.told = Some(state.clone());
            let _ = self.news.send(News::Wifi(state.clone()));
        }
        if let Some(networks) = service.and_then(femtochess_wifi::service::Service::networks) {
            let _ = self.news.send(News::Networks(networks));
        }
    }
}
