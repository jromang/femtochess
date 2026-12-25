//! The network: the C6 module, Wi-Fi, HTTPS, the local network and the network's time, for the
//! application (`femtochess_app::Network`) — the bring-up's step 18.
//!
//! The module is brought up on a thread of its own ([`start`], from step 3 on, once the L3B rail
//! is on), as the factory firmware resets it in a task of its own at the boot, so that its 1.3 s
//! reset and its link overlap the rest of the bring-up: the module reset (`hosted.rs`), the
//! default event loop, the link to the module and both sides' versions, the module's Wi-Fi
//! started in station mode (`wifi.rs`), its MAC, mDNS (`localnet.rs`), SNTP; no scan (2 s and
//! more), which the application asks for when it needs one. After step 17, [`Pending::finish`]
//! waits for it (until [`LINK_WAIT`] after its start at most) and logs step 18.
//!
//! Ethernet starts independently after step 18, even when the C6 failed. Its driver runs
//! on a separate task, so the boot never waits for the PHY, a cable or DHCP.
//!
//! Then, on the same thread once the module's link is up (whether its Wi-Fi started or not),
//! Bluetooth LE (`ble.rs`): the module's controller and NimBLE's host; [`Bluetooth::finish`] waits
//! for it (until [`BLUETOOTH_WAIT`] after the radio's start) and logs step 19.
//!
//! Updating the module's firmware from the card (`firmware/c6-hosted.bin`) is not done: it would
//! be ESP-Hosted's OTA over the same link (`esp_hosted_slave_ota_begin()`, `_write()` in parts
//! read from the card, `_end()`, `_activate()`, then the module reset and the link brought up
//! again), after checking the image's header and version against the module's.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use femtochess_platform::DateTime;
use log::{info, warn};

use crate::ble;
use crate::board;
use crate::clock::BoardClock;
use crate::hosted::{self, Versions};
use crate::https::Https;
use crate::localnet::{self, LocalNet};
use crate::tasks;
use crate::wifi::Radio;

/// How long after its start the module's bring-up may take, before the boot goes on without it:
/// the reset (1.3 s), ESP-Hosted's own wait for the module (its card, a second reset if it does
/// not answer: some 6 s without a module), Wi-Fi's start.
pub(crate) const LINK_WAIT: Duration = Duration::from_secs(12);
/// How long after the radio's start Bluetooth LE's bring-up may take: after Wi-Fi's, the
/// controller's two requests (5 s at most each, when the module does not know them) or NimBLE's
/// sync (5 s at most); a fraction of a second when all goes well.
pub(crate) const BLUETOOTH_WAIT: Duration = Duration::from_secs(20);
/// The radio's thread: what ESP-IDF's and `esp-idf-svc`'s Wi-Fi calls need, a scan's records.
const RADIO_STACK: usize = 12 * 1024;
const STEP: u8 = 18;
const WHAT: &str = "C6 module and Wi-Fi (ESP-Hosted, SDIO slot 1)";

/// The module's link, up.
#[expect(clippy::struct_field_names, reason = "the time the link took")]
struct Link {
    reset_pin: i32,
    /// From the reset's start to the module's first answer.
    link: Duration,
    versions: Versions,
    started: Instant,
}

/// What the module's bring-up found.
struct Up {
    radio: Radio,
    reset_pin: i32,
    /// From the reset's start to the module's first answer.
    link: Duration,
    versions: Versions,
    mac: Option<[u8; 6]>,
    took: Duration,
}

/// The module's bring-up, under way on its thread.
pub(crate) struct Pending {
    sysloop: EspSystemEventLoop,
    outcome: Receiver<Result<Up, String>>,
    bluetooth: Receiver<Result<ble::Up, String>>,
    started: Instant,
}

/// Bluetooth LE's bring-up, under way on the radio's thread after Wi-Fi's.
pub(crate) struct Bluetooth {
    outcome: Receiver<Result<ble::Up, String>>,
    started: Instant,
    /// Why it is not waited for (the module was not up in time).
    skipped: Option<&'static str>,
}

/// Starts the module's bring-up on its own thread; `None` without a thread (logged as step 18).
pub(crate) fn start() -> Option<Pending> {
    let sysloop = EspSystemEventLoop::take()
        .and_then(|loop_| {
            esp_idf_svc::netif::NetifStack::initialize()?;
            Ok(loop_)
        })
        .map_err(|e| board::failed(STEP, WHAT, e))
        .ok()?;
    let events = sysloop.clone();
    let (tx, outcome) = mpsc::channel();
    let (bluetooth_tx, bluetooth) = mpsc::channel();
    let started = Instant::now();
    let spawned = tasks::spawn(
        c"radio",
        Core::Core0,
        5,
        RADIO_STACK,
        Box::new(move || {
            let (up, linked) = match link() {
                Ok(link) => (wifi(link, &events), true),
                Err(e) => (Err(e), false),
            };
            if let Err(mpsc::SendError(late)) = tx.send(up) {
                // The boot went on without the network: the module stays unused. Its driver is
                // not dropped (its drop panics when the module stops answering).
                match late {
                    Ok(up) => {
                        warn!(
                            "radio: the module came up {:?} after the boot went on without it: \
                             Wi-Fi from the next start",
                            up.took
                        );
                        #[expect(clippy::mem_forget, reason = "its drop panics")]
                        std::mem::forget(up);
                    }
                    Err(e) => warn!("radio: {e}"),
                }
            }
            // Without the link, Bluetooth's sender goes: step 19 is skipped.
            if !linked {
                return;
            }
            if let Err(mpsc::SendError(late)) = bluetooth_tx.send(ble::bring_up()) {
                // NimBLE stays up, unused: nothing advertised.
                match late {
                    Ok(up) => warn!(
                        "bluetooth: it came up after the boot went on without it ({up:?}): \
                         Bluetooth from the next start"
                    ),
                    Err(e) => warn!("bluetooth: {e}"),
                }
            }
        }),
    );
    match spawned {
        Ok(_) => Some(Pending {
            sysloop,
            outcome,
            bluetooth,
            started,
        }),
        Err(e) => {
            board::failed(STEP, WHAT, format!("no thread for it: {e}"));
            None
        }
    }
}

/// The module's link, on the radio's thread: its reset, the link,
/// both sides' versions.
fn link() -> Result<Link, String> {
    let started = Instant::now();
    let reset_pin = hosted::reset().map_err(|e| format!("the module's reset: {e}"))?;
    let versions = hosted::connect().map_err(|e| {
        format!(
            "no answer from the module {:.1} s after its reset on GPIO {reset_pin} ({e})",
            started.elapsed().as_secs_f32()
        )
    })?;
    if !versions.compatible() {
        warn!("radio: {versions}");
    }
    Ok(Link {
        reset_pin,
        link: started.elapsed(),
        versions,
        started,
    })
}

/// Start Wi-Fi on the radio thread.
fn wifi(link: Link, sysloop: &EspSystemEventLoop) -> Result<Up, String> {
    let Link {
        reset_pin,
        link,
        versions,
        started,
    } = link;
    let radio = Radio::start(sysloop).map_err(|e| {
        format!(
            "the link is up ({versions}), but the module's Wi-Fi did not start: {e} (no Wi-Fi \
             in the module's firmware, or a version mismatch)"
        )
    })?;
    let mac = radio.mac().ok();
    Ok(Up {
        radio,
        reset_pin,
        link,
        versions,
        mac,
        took: started.elapsed(),
    })
}

/// SNTP (lwIP's, through `esp-idf-svc`): the system's time set at each synchronisation (at once
/// when the station gets an address, `wifi.rs`, then every hour), the seconds sent for the clock.
fn sntp() -> Result<(EspSntp<'static>, Receiver<u64>), String> {
    let (tx, times) = mpsc::channel();
    let sntp = EspSntp::new_with_callback(&SntpConf::default(), move |since_1970| {
        let _ = tx.send(since_1970.as_secs());
    })
    .map_err(|e| e.to_string())?;
    Ok((sntp, times))
}

impl Pending {
    /// Waits for the module's bring-up (until [`LINK_WAIT`] after its start), logs step 18, and
    /// gives the application's network and the network's time; and Bluetooth LE's
    /// bring-up, to wait for next.
    pub(crate) fn finish(self) -> ((femtochess_app::Network, Clock), Bluetooth) {
        let left = LINK_WAIT.saturating_sub(self.started.elapsed());
        let (up, skipped) = match self.outcome.recv_timeout(left) {
            Ok(Ok(up)) => (Some(up), None),
            Ok(Err(e)) => {
                board::failed(STEP, WHAT, format!("{e}; no Wi-Fi"));
                (None, None)
            }
            Err(RecvTimeoutError::Timeout) => {
                board::failed(
                    STEP,
                    WHAT,
                    format!(
                        "not up {} s after its start; the boot goes on without Wi-Fi",
                        LINK_WAIT.as_secs()
                    ),
                );
                (None, Some("the C6 module not up in time (step 18)"))
            }
            Err(RecvTimeoutError::Disconnected) => {
                board::failed(STEP, WHAT, "its thread ended; no Wi-Fi");
                (None, Some("the radio's thread ended (step 18)"))
            }
        };
        let bluetooth = Bluetooth {
            outcome: self.bluetooth,
            started: self.started,
            skipped,
        };
        (network(up, self.sysloop), bluetooth)
    }
}

impl Bluetooth {
    /// Waits for Bluetooth LE's bring-up (until [`BLUETOOTH_WAIT`] after the radio's start) and
    /// logs step 19 (`ble::finish`): Bluetooth LE ready for the application, or nothing.
    pub(crate) fn finish(self) -> Option<ble::Ready> {
        if let Some(why) = self.skipped {
            board::skipped(ble::STEP, ble::WHAT, why);
            return None;
        }
        let left = BLUETOOTH_WAIT.saturating_sub(self.started.elapsed());
        let outcome = match self.outcome.recv_timeout(left) {
            Ok(outcome) => outcome,
            Err(RecvTimeoutError::Timeout) => Err(format!(
                "not up {} s after the radio's start; the boot goes on without it",
                BLUETOOTH_WAIT.as_secs()
            )),
            Err(RecvTimeoutError::Disconnected) => {
                board::skipped(ble::STEP, ble::WHAT, "no link to the C6 module (step 18)");
                return None;
            }
        };
        ble::finish(outcome)
    }
}

unsafe extern "C" {
    fn fc_ethernet_start(driver: *mut esp_idf_svc::sys::esp_eth_handle_t) -> i32;
}

/// One default event loop for both uplinks, including when the C6 is absent.
fn network(up: Option<Up>, sysloop: EspSystemEventLoop) -> (femtochess_app::Network, Clock) {
    let mdns = localnet::start_mdns();
    let sntp = sntp();
    if let Some(up) = &up {
        board::step(STEP, WHAT, describe(up, mdns.is_ok(), sntp.is_ok()));
    }
    if let Err(e) = tasks::spawn(
        c"ethernet",
        Core::Core0,
        5,
        6144,
        Box::new(|| {
            let mut driver = std::ptr::null_mut();
            // SAFETY: single start after network initialization, with a writable handle slot.
            let result = unsafe { fc_ethernet_start(&raw mut driver) };
            if let Some(e) = esp_idf_svc::sys::EspError::from(result) {
                warn!("ethernet: unavailable ({e})");
            }
            #[cfg(feature = "emu-ethernet")]
            {
                crate::emu::ETHERNET.store(driver, std::sync::atomic::Ordering::Release);
            }
        }),
    ) {
        warn!("ethernet: no task ({e})");
    }
    let (sntp, times) = match sntp {
        Ok((sntp, times)) => (Some(sntp), Some(times)),
        Err(_) => (None, None),
    };
    let network = femtochess_app::Network {
        wifi: up.map(|up| Box::new(up.radio) as Box<dyn femtochess_platform::Wifi>),
        wifi_port: femtochess_wifi::service::PORT,
        http: Arc::new(Https),
        local: Arc::new(LocalNet { mdns: mdns.is_ok() }),
    };
    (
        network,
        Clock {
            times,
            _sntp: sntp,
            _sysloop: sysloop,
            synced: false,
        },
    )
}

/// Step 18's line: the module's reset and link, the versions, Wi-Fi, mDNS and SNTP.
fn describe(up: &Up, mdns: bool, sntp: bool) -> String {
    let mac = up.mac.map_or_else(
        || "unknown".into(),
        |m| {
            m.iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(":")
        },
    );
    let mdns = if mdns { "mDNS" } else { "NO mDNS" };
    let sntp = if sntp { "SNTP" } else { "NO SNTP" };
    format!(
        "reset on GPIO {}, the link up {:.1} s after; {}; Wi-Fi started, station MAC {mac}; \
         {mdns}, {sntp}; {:.1} s in all",
        up.reset_pin,
        up.link.as_secs_f32(),
        up.versions,
        up.took.as_secs_f32()
    )
}

/// The network's time, for the board's clock.
pub(crate) struct Clock {
    times: Option<Receiver<u64>>,
    _sntp: Option<EspSntp<'static>>,
    _sysloop: EspSystemEventLoop,
    synced: bool,
}

impl Clock {
    /// Sets the board's clock (the RTC and the system's time, `clock::BoardClock`) from SNTP's
    /// latest synchronisation, if one came since the last call; never blocks.
    pub(crate) fn poll(&mut self, clock: &BoardClock) {
        let Some(seconds) = self.times.as_ref().and_then(|t| t.try_iter().last()) else {
            return;
        };
        let time = DateTime::from_unix(seconds);
        let when = format!(
            "{}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            time.year, time.month, time.day, time.hour, time.minute, time.second
        );
        match clock.set_from_network(seconds) {
            Ok(()) if !self.synced => {
                self.synced = true;
                info!("clock: set from the network's time, {when}");
            }
            Ok(()) => log::debug!("clock: the network's time again, {when}"),
            Err(e) => warn!("clock: the network's time {when} not kept: {e}"),
        }
    }
}
