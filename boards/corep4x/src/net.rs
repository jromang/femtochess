//! The network: the C6 module, Wi-Fi, HTTPS, the local network and the network's time, for the
//! application (`femtochess_app::Network`) — the bring-up's step 18.
//!
//! The module is brought up on a thread of its own ([`start`], from step 3 on, once the L3B rail
//! is on), as the factory firmware resets it in a task of its own at the boot, so that its 1.3 s
//! reset and its link overlap the rest of the bring-up: the module reset (`hosted.rs`), the
//! default event loop, the link to the module and both sides' versions, the module's Wi-Fi
//! started in station mode (`wifi.rs`), its MAC, a scan, mDNS (`localnet.rs`), SNTP. After step
//! 17, [`Pending::finish`] waits for it (until [`LINK_WAIT`] after its start at most) and logs
//! step 18.
//!
//! What fails is logged and the boot goes on without the network: the application gets none,
//! and its [`Capabilities`] say so (no Lichess, no Wi-Fi set-up, no computer of the network). A
//! module that answers after [`LINK_WAIT`] is left unused until the next start.
//!
//! Updating the module's firmware from the card (`firmware/c6-hosted.bin`) is not done: it would
//! be ESP-Hosted's OTA over the same link (`esp_hosted_slave_ota_begin()`, `_write()` in parts
//! read from the card, `_end()`, `_activate()`, then the module reset and the link brought up
//! again), after checking the image's header and version against the module's.
//!
//! [`Capabilities`]: femtochess_platform::Capabilities

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::sntp::{EspSntp, SntpConf};
use femtochess_platform::DateTime;
use log::{info, warn};

use crate::board::{self, Board};
use crate::hosted::{self, Versions};
use crate::https::Https;
use crate::localnet::{self, LocalNet};
use crate::tasks;
use crate::wifi::{Radio, Seen};

/// How long after its start the module's bring-up may take, before the boot goes on without it:
/// the reset (1.3 s), ESP-Hosted's own wait for the module (its card, a second reset if it does
/// not answer: some 6 s without a module), Wi-Fi's start and a scan (2 to 3 s).
pub const LINK_WAIT: Duration = Duration::from_secs(12);
/// The radio's thread: what ESP-IDF's and `esp-idf-svc`'s Wi-Fi calls need, a scan's records.
const RADIO_STACK: usize = 12 * 1024;
const STEP: u8 = 18;
const WHAT: &str = "C6 module and Wi-Fi (ESP-Hosted, SDIO slot 1)";

/// What the module's bring-up found.
struct Up {
    radio: Radio,
    sysloop: EspSystemEventLoop,
    reset_pin: i32,
    /// From the reset's start to the module's first answer.
    link: Duration,
    versions: Versions,
    mac: Option<[u8; 6]>,
    scan: Result<Vec<Seen>, String>,
    mdns: Result<(), String>,
    sntp: Result<(EspSntp<'static>, Receiver<u64>), String>,
    took: Duration,
}

/// The module's bring-up, under way on its thread.
pub struct Pending {
    outcome: Receiver<Result<Up, String>>,
    started: Instant,
}

/// Starts the module's bring-up on its own thread; `None` without a thread (logged as step 18).
pub fn start() -> Option<Pending> {
    let (tx, outcome) = mpsc::channel();
    let started = Instant::now();
    let spawned = tasks::spawn(
        c"radio",
        Core::Core0,
        5,
        RADIO_STACK,
        Box::new(move || {
            let up = bring_up();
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
                        std::mem::forget(up);
                    }
                    Err(e) => warn!("radio: {e}"),
                }
            }
        }),
    );
    match spawned {
        Ok(_) => Some(Pending { outcome, started }),
        Err(e) => {
            board::failed(STEP, WHAT, format!("no thread for it: {e}"));
            None
        }
    }
}

/// The bring-up, on the radio's thread.
fn bring_up() -> Result<Up, String> {
    let started = Instant::now();
    let reset_pin = hosted::reset().map_err(|e| format!("the module's reset: {e}"))?;
    let sysloop =
        EspSystemEventLoop::take().map_err(|e| format!("ESP-IDF's default event loop: {e}"))?;
    let versions = hosted::connect().map_err(|e| {
        format!(
            "no answer from the module {:.1} s after its reset on GPIO {reset_pin} ({e})",
            started.elapsed().as_secs_f32()
        )
    })?;
    let link = started.elapsed();
    if !versions.compatible() {
        warn!("radio: {versions}");
    }
    let mut radio = Radio::start(&sysloop).map_err(|e| {
        format!(
            "the link is up ({versions}), but the module's Wi-Fi did not start: {e} (no Wi-Fi \
             in the module's firmware, or a version mismatch)"
        )
    })?;
    let mac = radio.mac().ok();
    let scan = radio.scan_raw().map_err(|e| e.to_string());
    let mdns = localnet::start_mdns().map_err(|e| e.to_string());
    let sntp = sntp();
    Ok(Up {
        radio,
        sysloop,
        reset_pin,
        link,
        versions,
        mac,
        scan,
        mdns,
        sntp,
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
    /// gives the application's network and the network's time, or nothing.
    pub fn finish(self) -> Option<(femtochess_app::Network, Clock)> {
        let left = LINK_WAIT.saturating_sub(self.started.elapsed());
        let up = match self.outcome.recv_timeout(left) {
            Ok(Ok(up)) => up,
            Ok(Err(e)) => {
                board::failed(STEP, WHAT, format!("{e}; no Wi-Fi"));
                return None;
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
                return None;
            }
            Err(RecvTimeoutError::Disconnected) => {
                board::failed(STEP, WHAT, "its thread ended; no Wi-Fi");
                return None;
            }
        };
        board::step(STEP, WHAT, describe(&up));
        let Up {
            radio,
            sysloop,
            mdns,
            sntp,
            ..
        } = up;
        let (sntp, times) = match sntp {
            Ok((sntp, times)) => (Some(sntp), Some(times)),
            Err(_) => (None, None),
        };
        let network = femtochess_app::Network {
            wifi: Box::new(radio),
            wifi_port: femtochess_wifi::service::PORT,
            http: Arc::new(Https),
            local: Arc::new(LocalNet { mdns: mdns.is_ok() }),
        };
        Some((
            network,
            Clock {
                times,
                _sntp: sntp,
                _sysloop: sysloop,
                synced: false,
            },
        ))
    }
}

/// Step 18's line: the module's reset and link, the versions, Wi-Fi, what the scan saw, mDNS and
/// SNTP. The networks' names are left out of the log.
fn describe(up: &Up) -> String {
    let mac = up
        .mac
        .map(|m| {
            m.iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(":")
        })
        .unwrap_or_else(|| "unknown".into());
    let scan = match &up.scan {
        Ok(seen) => match seen.iter().max_by_key(|s| s.rssi) {
            Some(best) => format!(
                "a scan: {} access points, the strongest at {} dBm on channel {}",
                seen.len(),
                best.rssi,
                best.channel
            ),
            None => "a scan: NOTHING in range (the antenna?)".into(),
        },
        Err(e) => format!("a scan FAILED: {e}"),
    };
    let mdns = match &up.mdns {
        Ok(()) => "mDNS".to_string(),
        Err(e) => format!("NO mDNS ({e})"),
    };
    let sntp = match &up.sntp {
        Ok(_) => "SNTP".to_string(),
        Err(e) => format!("NO SNTP ({e})"),
    };
    format!(
        "reset on GPIO {}, the link up {:.1} s after; {}; Wi-Fi started, station MAC {mac}; \
         {scan}; {mdns}, {sntp}; {:.1} s in all",
        up.reset_pin,
        up.link.as_secs_f32(),
        up.versions,
        up.took.as_secs_f32()
    )
}

/// The network's time, for the board's clock.
pub struct Clock {
    times: Option<Receiver<u64>>,
    _sntp: Option<EspSntp<'static>>,
    _sysloop: EspSystemEventLoop,
    synced: bool,
}

impl Clock {
    /// Sets the board's clock (the RTC and the system's time, `Board::set_clock`) from SNTP's
    /// latest synchronisation, if one came since the last call; never blocks.
    pub fn poll(&mut self, board: &Board) {
        let Some(seconds) = self.times.as_ref().and_then(|t| t.try_iter().last()) else {
            return;
        };
        let time = DateTime::from_unix(seconds);
        let when = format!(
            "{}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
            time.year, time.month, time.day, time.hour, time.minute, time.second
        );
        match board.set_clock(seconds) {
            Ok(()) if !self.synced => {
                self.synced = true;
                info!("clock: set from the network's time, {when}");
            }
            Ok(()) => log::debug!("clock: the network's time again, {when}"),
            Err(e) => warn!("clock: the network's time {when} not kept: {e}"),
        }
    }
}
