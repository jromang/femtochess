//! Wi-Fi through the C6 module ([`platform::Wifi`]): ESP-IDF's standard `esp_wifi` API, which
//! `esp_wifi_remote` forwards to the module over ESP-Hosted, with `esp-idf-svc`'s driver and
//! network interfaces, as github.com/lilidm-lab/ESP32-P4-JC4880P443C does on another P4 board.
//!
//! - The **station** joins the networks the application's Wi-Fi service asks for
//!   (`femtochess_wifi::service`: the remembered ones at the boot, again when one drops, the one a
//!   phone chose); [`Radio::connect`] waits for an address or for the reason the module gives up.
//!   The module keeps nothing: its driver runs without its NVS (the networks are the
//!   application's secrets, the `wifi` key, in our NVS), so it never joins one by itself.
//! - The **access point** for the set-up, `FemtoChess-XXXX` in WPA2, at 192.168.4.1, whose DHCP
//!   server gives the board itself as the phones' DNS (the captive page, `femtochess_wifi::dns`);
//!   alongside the station (APSTA): on the station's channel while it is joined (the radio has
//!   one channel), else on [`AP_CHANNEL`].
//!
//! Power saving stays ESP-IDF's default (the modem sleeps between beacons): Bluetooth LE on the
//! same module (#51) needs it.

use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::{EspSubscription, EspSystemEventLoop, System};
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::ipv4;
use esp_idf_svc::netif::{EspNetif, IpEvent, NetifConfiguration};
use esp_idf_svc::sys::{self, EspError, esp, wifi_config_t};
use esp_idf_svc::wifi::{EspWifi, WifiDriver, WifiEvent};
use femtochess_board_logic::wifi::{failure, reason};
use femtochess_platform::{Wifi, WifiFailure, WifiNetwork};
use log::{info, warn};

/// The board's own network's address, its DHCP server's, and the phones' DNS.
pub(crate) const AP_ADDRESS: Ipv4Addr = Ipv4Addr::new(192, 168, 4, 1);
/// Its channel when the station is on no network.
const AP_CHANNEL: u8 = 1;
/// Phones at once on the board's own network.
const AP_MAX_STATIONS: u8 = 4;
/// The name the board gives itself to the networks' DHCP servers.
const HOSTNAME: &str = "femtochess";
/// How long joining may take: the module's scan, its association and handshake, then DHCP.
const JOIN_TIMEOUT: Duration = Duration::from_secs(25);
/// How long the module may take to leave a network, or to start or stop its access point.
const SWITCH_TIMEOUT: Duration = Duration::from_secs(3);
/// Scans that fail (the module busy joining) are tried again this many times.
const SCAN_TRIES: u32 = 3;

/// What the module reports, through ESP-IDF's event loop.
#[derive(Clone, Copy, Debug)]
enum Event {
    Joined,
    Left(u16),
    Address(Ipv4Addr),
    ApStarted,
    ApStopped,
}

/// The module's Wi-Fi, started in station mode.
pub(crate) struct Radio {
    wifi: EspWifi<'static>,
    events: Receiver<Event>,
    _subscriptions: [EspSubscription<'static, System>; 2],
    /// The network joined, or being joined.
    joined: Option<String>,
    /// The access point is on.
    access_point: bool,
}

impl Radio {
    /// Starts the module's Wi-Fi: its driver (`esp_wifi_init`, forwarded to the module), the
    /// station's and the access point's network interfaces, station mode. On an error the
    /// driver is not dropped (its drop panics when the module does not answer): it stays, unused.
    pub(crate) fn start(sysloop: &EspSystemEventLoop) -> Result<Radio, EspError> {
        // SAFETY: the modem is a marker for the Wi-Fi driver, taken nowhere else (the firmware
        // never takes the peripherals); on the CoreP4X it stands for the C6 module.
        let modem = unsafe { esp_idf_svc::hal::modem::Modem::steal() };
        // No NVS: the module keeps no network of its own.
        let driver = WifiDriver::new(modem, sysloop.clone(), None)?;
        let sta = NetifConfiguration {
            ip_configuration: Some(ipv4::Configuration::Client(
                ipv4::ClientConfiguration::DHCP(ipv4::DHCPClientSettings {
                    hostname: HOSTNAME.try_into().ok(),
                }),
            )),
            ..NetifConfiguration::wifi_default_client()
        };
        let ap = NetifConfiguration {
            ip_configuration: Some(ipv4::Configuration::Router(ipv4::RouterConfiguration {
                subnet: ipv4::Subnet {
                    gateway: AP_ADDRESS,
                    mask: ipv4::Mask(24),
                },
                dhcp_enabled: true,
                dns: Some(AP_ADDRESS),
                secondary_dns: None,
            })),
            ..NetifConfiguration::wifi_default_router()
        };
        let netifs = EspNetif::new_with_conf(&sta)
            .and_then(|sta| EspNetif::new_with_conf(&ap).map(|ap| (sta, ap)));
        let (sta, ap) = match netifs {
            Ok(netifs) => netifs,
            Err(e) => {
                #[expect(clippy::mem_forget, reason = "its drop panics without the module")]
                std::mem::forget(driver);
                return Err(e);
            }
        };
        let station = sta.handle() as usize;
        let wifi = EspWifi::wrap_all(driver, sta, ap)?;
        let (tx, events) = mpsc::channel();
        let subscribed = sysloop
            .subscribe::<WifiEvent, _>({
                let tx = tx.clone();
                move |event| on_wifi_event(&event, &tx)
            })
            .and_then(|wifi_events| {
                sysloop
                    .subscribe::<IpEvent, _>(move |event| {
                        // Ethernet DHCP must never complete a station join.
                        if event.is_for_handle(station as *mut _)
                            || matches!(event, IpEvent::ApStaIpAssigned(_))
                        {
                            on_ip_event(&event, &tx);
                        }
                    })
                    .map(|ip_events| [wifi_events, ip_events])
            });
        let subscriptions = match subscribed {
            Ok(subscriptions) => subscriptions,
            Err(e) => {
                #[expect(clippy::mem_forget, reason = "its drop panics without the module")]
                std::mem::forget(wifi);
                return Err(e);
            }
        };
        let mut radio = Radio {
            wifi,
            events,
            _subscriptions: subscriptions,
            joined: None,
            access_point: false,
        };
        if let Err(e) = radio
            .prepare_access_point()
            .and_then(|()| radio.wifi.start())
        {
            #[expect(clippy::mem_forget, reason = "its drop panics without the module")]
            std::mem::forget(radio);
            return Err(e);
        }
        // A module whose firmware joins a network of its own at its start (some ESP-Hosted
        // builds keep one) leaves it: the station joins what the application asks, and a scan
        // while the module joins comes back empty.
        // SAFETY: ESP-IDF's Wi-Fi API, the driver started; an error (not joined) is ignored.
        let _ = unsafe { sys::esp_wifi_disconnect() };
        Ok(radio)
    }

    /// Gives the access point a hidden name and a random password before anything starts, then
    /// leaves station mode: ESP-IDF takes an access point's configuration only while its mode
    /// has one, and starts it with the configuration it has as soon as the mode has one, so the
    /// set-up's network would otherwise open first, for a moment, as the module's default
    /// (`ESP_XXXXXX`, without a password).
    fn prepare_access_point(&mut self) -> Result<(), EspError> {
        let mut secret = [0u8; 12];
        getrandom::fill(&mut secret)
            .map_err(|_| EspError::from_infallible::<{ sys::ESP_FAIL }>())?;
        let password: String = secret.iter().map(|b| format!("{b:02x}")).collect();
        let mut config = access_point("FemtoChess", &password, AP_CHANNEL)
            .ok_or_else(EspError::from_infallible::<{ sys::ESP_FAIL }>)?;
        config.ssid_hidden = 1;
        self.access_point = true;
        let prepared = self.set_mode().and_then(|()| {
            let mut raw = wifi_config_t { ap: config };
            // SAFETY: ESP-IDF's Wi-Fi API, initialised, its mode with an access point; `raw` is
            // an access point's configuration and lives across the call, which copies it.
            esp!(unsafe {
                sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_AP, &raw mut raw)
            })
        });
        self.access_point = false;
        prepared.and_then(|()| self.set_mode())
    }

    /// The station's MAC address, the module's (the factory firmware reads it the same way).
    pub(crate) fn mac(&self) -> Result<[u8; 6], EspError> {
        let mut mac = [0u8; 6];
        // SAFETY: ESP-IDF's Wi-Fi API (forwarded to the module), the driver started; it writes
        // the 6 bytes of `mac`.
        esp!(unsafe {
            sys::esp_wifi_get_mac(sys::wifi_interface_t_WIFI_IF_STA, mac.as_mut_ptr())
        })?;
        Ok(mac)
    }

    /// The networks in range, as the module reports them: each access point, its name, its
    /// signal (dBm), whether it asks for a password.
    pub(crate) fn scan_raw(&mut self) -> Result<Vec<Seen>, EspError> {
        let mut tries = 0;
        loop {
            tries += 1;
            match scan_once() {
                Ok(seen) => return Ok(seen),
                Err(e) if tries < SCAN_TRIES => {
                    warn!("wifi: scan: {e}; trying again");
                    std::thread::sleep(Duration::from_secs(1));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// ESP-IDF's mode for what is on: the station always (it scans), the access point when on.
    fn set_mode(&mut self) -> Result<(), EspError> {
        let mode = if self.access_point {
            sys::wifi_mode_t_WIFI_MODE_APSTA
        } else {
            sys::wifi_mode_t_WIFI_MODE_STA
        };
        // SAFETY: a call of ESP-IDF's Wi-Fi API (forwarded to the module), the driver
        // initialised.
        esp!(unsafe { sys::esp_wifi_set_mode(mode) })
    }

    /// Leaves the network the station is on, if any, waiting for the module to say so, then
    /// forgets the events that came.
    fn leave(&mut self) {
        self.joined = None;
        let joined = self.wifi.is_connected().unwrap_or(false);
        // Even when the driver knows of no network: the module may be joining one.
        // SAFETY: ESP-IDF's Wi-Fi API, the driver started.
        let left = esp!(unsafe { sys::esp_wifi_disconnect() }).is_ok();
        if joined && left {
            self.wait_for(SWITCH_TIMEOUT, |e| matches!(e, Event::Left(_)));
        }
        self.drain();
    }

    /// The events that came, forgotten.
    fn drain(&self) {
        while self.events.try_recv().is_ok() {}
    }

    /// Waits up to `timeout` for an event `wanted` picks; the others are dropped.
    fn wait_for(&self, timeout: Duration, wanted: impl Fn(Event) -> bool) -> Option<Event> {
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.checked_duration_since(Instant::now())?;
            match self.events.recv_timeout(left) {
                Ok(event) if wanted(event) => return Some(event),
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    /// The channel of the network the station is on.
    fn station_channel(&self) -> Option<u8> {
        let mut info = sys::wifi_ap_record_t::default();
        // SAFETY: ESP-IDF fills `info` when the station is joined; an error otherwise.
        esp!(unsafe { sys::esp_wifi_sta_get_ap_info(&raw mut info) }).ok()?;
        Some(info.primary)
    }
}

/// An access point a scan found.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub ssid: String,
    pub rssi: i8,
    pub secure: bool,
}

/// One scan of every channel, waiting for its end.
fn scan_once() -> Result<Vec<Seen>, EspError> {
    let config = sys::wifi_scan_config_t::default();
    // SAFETY: ESP-IDF's Wi-Fi API, the driver started; `config` lives across the blocking call.
    esp!(unsafe { sys::esp_wifi_scan_start(&raw const config, true) })?;
    let mut count: u16 = 0;
    // SAFETY: ESP-IDF writes the number of access points found.
    esp!(unsafe { sys::esp_wifi_scan_get_ap_num(&raw mut count) })?;
    let mut records = vec![sys::wifi_ap_record_t::default(); usize::from(count)];
    let mut fetched = count;
    // SAFETY: `records` holds `fetched` entries; ESP-IDF writes at most that many and says how
    // many it wrote (and frees its own list).
    esp!(unsafe { sys::esp_wifi_scan_get_ap_records(&raw mut fetched, records.as_mut_ptr()) })?;
    records.truncate(usize::from(fetched));
    Ok(records
        .iter()
        .filter_map(|record| {
            let end = record.ssid.iter().position(|&b| b == 0)?;
            let ssid = std::str::from_utf8(&record.ssid[..end]).ok()?;
            (!ssid.is_empty()).then(|| Seen {
                ssid: ssid.to_string(),
                rssi: record.rssi,
                secure: !matches!(
                    record.authmode,
                    sys::wifi_auth_mode_t_WIFI_AUTH_OPEN | sys::wifi_auth_mode_t_WIFI_AUTH_OWE
                ),
            })
        })
        .collect())
}

/// A signal of `rssi` dBm on the platform's scale: 0 at −100 dBm, 100 at −50 dBm and above
/// (the inverse of `femtochess_wifi::improv`'s).
fn signal(rssi: i8) -> u8 {
    (2 * (i32::from(rssi) + 100)).clamp(0, 100) as u8
}

fn on_wifi_event(event: &WifiEvent<'_>, tx: &mpsc::Sender<Event>) {
    let event = match event {
        WifiEvent::StaConnected(connected) => {
            info!(
                "wifi: joined \"{}\" on channel {}",
                String::from_utf8_lossy(connected.ssid()),
                connected.channel()
            );
            Event::Joined
        }
        WifiEvent::StaDisconnected(left) => {
            info!(
                "wifi: left \"{}\" (reason {}, {} dBm)",
                String::from_utf8_lossy(left.ssid()),
                left.reason(),
                left.rssi()
            );
            Event::Left(left.reason())
        }
        WifiEvent::ApStarted => Event::ApStarted,
        WifiEvent::ApStopped => Event::ApStopped,
        WifiEvent::ApStaConnected(_) => {
            info!("wifi: a phone joined the board's network");
            return;
        }
        WifiEvent::ApStaDisconnected(_) => {
            info!("wifi: a phone left the board's network");
            return;
        }
        _ => return,
    };
    let _ = tx.send(event);
}

fn on_ip_event(event: &IpEvent<'_>, tx: &mpsc::Sender<Event>) {
    match event {
        IpEvent::DhcpIpAssigned(assignment) => {
            let ip = assignment.ip();
            info!("wifi: address {ip}");
            // The network's time now, rather than at SNTP's next try.
            // SAFETY: lwIP's SNTP restart, queued to its own thread; false when SNTP is off.
            unsafe { sys::sntp_restart() };
            let _ = tx.send(Event::Address(ip));
        }
        IpEvent::DhcpIpDeassigned(_) => info!("wifi: address lost"),
        IpEvent::ApStaIpAssigned(assignment) => {
            info!(
                "wifi: a phone got {} on the board's network",
                assignment.ip()
            );
        }
        _ => {}
    }
}

/// The reasons that `femtochess_board_logic` names are ESP-IDF's.
const _: () = {
    assert!(reason::MIC_FAILURE as u32 == sys::wifi_err_reason_t_WIFI_REASON_MIC_FAILURE);
    assert!(
        reason::FOUR_WAY_HANDSHAKE_TIMEOUT as u32
            == sys::wifi_err_reason_t_WIFI_REASON_4WAY_HANDSHAKE_TIMEOUT
    );
    assert!(reason::NO_AP_FOUND as u32 == sys::wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND);
    assert!(reason::AUTH_FAIL as u32 == sys::wifi_err_reason_t_WIFI_REASON_AUTH_FAIL);
    assert!(
        reason::HANDSHAKE_TIMEOUT as u32 == sys::wifi_err_reason_t_WIFI_REASON_HANDSHAKE_TIMEOUT
    );
    assert!(
        reason::NO_AP_FOUND_W_COMPATIBLE_SECURITY as u32
            == sys::wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_W_COMPATIBLE_SECURITY
    );
    assert!(
        reason::NO_AP_FOUND_IN_AUTHMODE_THRESHOLD as u32
            == sys::wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_AUTHMODE_THRESHOLD
    );
    assert!(
        reason::NO_AP_FOUND_IN_RSSI_THRESHOLD as u32
            == sys::wifi_err_reason_t_WIFI_REASON_NO_AP_FOUND_IN_RSSI_THRESHOLD
    );
};

/// An access point's configuration: WPA2 (AES), `password` of 8 to 64 characters, at most
/// [`AP_MAX_STATIONS`] phones; `None` when the name or the password does not fit.
fn access_point(ssid: &str, password: &str, channel: u8) -> Option<sys::wifi_ap_config_t> {
    let mut config = sys::wifi_ap_config_t::default();
    if password.len() < 8 || !copy(&mut config.ssid, ssid) || !copy(&mut config.password, password)
    {
        return None;
    }
    config.ssid_len = ssid.len() as u8;
    config.channel = channel;
    config.authmode = sys::wifi_auth_mode_t_WIFI_AUTH_WPA2_PSK;
    config.pairwise_cipher = sys::wifi_cipher_type_t_WIFI_CIPHER_TYPE_CCMP;
    config.max_connection = AP_MAX_STATIONS;
    config.beacon_interval = 100;
    Some(config)
}

/// Copies `text` into a fixed field of ESP-IDF's configuration: false when it does not fit.
fn copy(field: &mut [u8], text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() > field.len() {
        return false;
    }
    field.fill(0);
    field[..bytes.len()].copy_from_slice(bytes);
    true
}

impl Wifi for Radio {
    fn scan(&mut self) -> io::Result<Vec<WifiNetwork>> {
        let seen = self
            .scan_raw()
            .map_err(|e| io::Error::other(format!("scan: {e}")))?;
        Ok(seen
            .into_iter()
            .map(|seen| WifiNetwork {
                ssid: seen.ssid,
                signal: signal(seen.rssi),
                secure: seen.secure,
            })
            .collect())
    }

    fn connect(&mut self, ssid: &str, password: &str) -> Result<IpAddr, WifiFailure> {
        let mut config = sys::wifi_sta_config_t::default();
        if !copy(&mut config.ssid, ssid) {
            return Err(WifiFailure::NotFound);
        }
        if !copy(&mut config.password, password) {
            return Err(WifiFailure::WrongPassword);
        }
        // Prefer stronger security over signal when several APs share the SSID.
        // Set the floor explicitly: the C6 otherwise defaults to WPA2 for a passphrase.
        config.scan_method = sys::wifi_scan_method_t_WIFI_ALL_CHANNEL_SCAN;
        config.threshold.rssi = -127;
        config.threshold.authmode = if password.is_empty() {
            config.sort_method = sys::wifi_sort_method_t_WIFI_CONNECT_AP_BY_SIGNAL;
            sys::wifi_auth_mode_t_WIFI_AUTH_OPEN
        } else {
            config.sort_method = sys::wifi_sort_method_t_WIFI_CONNECT_AP_BY_SECURITY;
            sys::wifi_auth_mode_t_WIFI_AUTH_WPA_PSK
        };
        config.pmf_cfg.capable = true;
        config.sae_pwe_h2e = sys::wifi_sae_pwe_method_t_WPA3_SAE_PWE_BOTH;
        // Leave the network first, and let its news pass.
        self.leave();
        let mut raw = wifi_config_t { sta: config };
        // SAFETY: ESP-IDF's Wi-Fi API, the driver started; `raw` is a station configuration and
        // lives across the call, which copies it.
        let configured = esp!(unsafe {
            sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_STA, &raw mut raw)
        })
        .and_then(|()| {
            // SAFETY: as above.
            esp!(unsafe { sys::esp_wifi_connect() })
        });
        if let Err(e) = configured {
            return Err(WifiFailure::Other(format!("the module: {e}")));
        }
        self.joined = Some(ssid.to_string());
        let mut associated = false;
        let deadline = Instant::now() + JOIN_TIMEOUT;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.events.recv_timeout(left) {
                Ok(Event::Address(ip)) => return Ok(IpAddr::V4(ip)),
                Ok(Event::Joined) => associated = true,
                // The station leaving a network itself (ours, before): not this one's answer.
                Ok(Event::Left(reason))
                    if u32::from(reason) == sys::wifi_err_reason_t_WIFI_REASON_ASSOC_LEAVE => {}
                Ok(Event::Left(reason)) => {
                    self.joined = None;
                    return Err(failure(reason));
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        // SAFETY: ESP-IDF's Wi-Fi API, the driver started.
        let _ = unsafe { sys::esp_wifi_disconnect() };
        self.joined = None;
        Err(if associated {
            WifiFailure::NoAddress
        } else {
            WifiFailure::Other("the module did not join in time".into())
        })
    }

    fn disconnect(&mut self) {
        self.leave();
    }

    /// Joined, as the module says. When the module does not answer in time, the station is taken
    /// as still joined: its answers share the SDIO link with the network's data, which a large
    /// download fills (ESP-Hosted's `task still writing Rx data to queue`, then an RPC timeout,
    /// seen under esp-emu while a 14 MB firmware came, #58); taking that for a drop made the
    /// application's Wi-Fi service join again, which cut the download. A real drop comes as the
    /// module's event, and the next check, answered, says so.
    fn is_connected(&mut self) -> bool {
        if self.joined.is_none() {
            return false;
        }
        match self.wifi.is_up() {
            Ok(up) => up,
            Err(e) => {
                warn!(
                    "wifi: the module did not say whether the station is joined ({e}): taken as joined"
                );
                true
            }
        }
    }

    fn start_access_point(&mut self, ssid: &str, password: &str) -> io::Result<IpAddr> {
        // The radio has one channel: the station's network's while joined.
        let channel = self.station_channel().unwrap_or(AP_CHANNEL);
        let config = access_point(ssid, password, channel).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the network's name or password does not fit",
            )
        })?;
        self.drain();
        self.access_point = true;
        let mut raw = wifi_config_t { ap: config };
        let started = self.set_mode().and_then(|()| {
            // SAFETY: ESP-IDF's Wi-Fi API, the driver started, the mode with an access point;
            // `raw` is an access point's configuration and lives across the call, which copies it.
            esp!(unsafe {
                sys::esp_wifi_set_config(sys::wifi_interface_t_WIFI_IF_AP, &raw mut raw)
            })
        });
        if let Err(e) = started {
            self.access_point = false;
            let _ = self.set_mode();
            return Err(io::Error::other(format!("access point: {e}")));
        }
        if self
            .wait_for(SWITCH_TIMEOUT, |e| matches!(e, Event::ApStarted))
            .is_none()
        {
            warn!("wifi: the access point's start was not reported");
        }
        let ip = self
            .wifi
            .ap_netif()
            .get_ip_info()
            .map_or(AP_ADDRESS, |info| info.ip);
        info!(
            "wifi: the board's network \"{ssid}\" on channel {}, at {ip}",
            config.channel
        );
        Ok(IpAddr::V4(ip))
    }

    fn stop_access_point(&mut self) {
        if !self.access_point {
            return;
        }
        self.access_point = false;
        match self.set_mode() {
            Ok(()) => {
                self.wait_for(SWITCH_TIMEOUT, |e| matches!(e, Event::ApStopped));
                info!("wifi: the board's network closed");
            }
            Err(e) => warn!("wifi: the access point not stopped: {e}"),
        }
    }
}
