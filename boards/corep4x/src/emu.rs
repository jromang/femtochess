//! The build for Espressif's emulator, esp-emu (the `emu` feature, #190): what the emulator lacks,
//! stood in for, and what the board's own running never asks of the network. Never built for a
//! board.
//!
//! - **A request to a neutral site** and **an mDNS query** once either uplink has an address
//!   ([`spawn_network_check`]): the board makes HTTPS requests only to Lichess, which the emulated
//!   runs never reach.
//! - **The local pages** ([`femtochess_app::network_check`]): the board pairs with its Web service
//!   while the Wi-Fi portal and sign-in page listen on their own ports.
//! - **The releases from a test server** on the PC ([`UPDATES`], #58), signed by the test key,
//!   which the emulator builds trust; and, for the update's test, a version given at build time
//!   (`update::VERSION`) and a firmware that fails at every start ([`fail_if_built_to`]).
//! - **The GitHub release image served by that test server** ([`Mirror`]): a real
//!   release names its firmware there before it is published, and is installed so under esp-emu
//!   before it is (`tools/esp-emu/run.py --scenario release`). Every other URL, Hugging Face's
//!   SD pack repositories among them, is the network's.

use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use femtochess_platform::{Http, HttpRequest, HttpResponse, LocalNetwork, Method};
use log::{info, warn};

use crate::ffi::ethernet::station_address;
use crate::tasks::{self, AppThreads, Driver};

/// The releases' folder under esp-emu (#58): a test server on the PC, in plain HTTP
/// (`tools/esp-emu/run.py --scenario update`). esp-emu's user-mode network (`--net
/// user,net=10.0.2.0/24`) gives the firmware 10.0.2.2 and its gateway 10.0.2.1, through which the
/// firmware reaches the PC's loopback address (esp-emulator's docs/guides/BROWSER.md, "the same as
/// with --net user in the native emulator").
pub(crate) const UPDATES: &str = "http://10.0.2.1:8649";

/// Mirror GitHub release assets on the test server before publication.
/// The update service already uses UPDATES for its manifest in emulation.
fn published(url: &str) -> Option<&str> {
    let (tag, path) = url
        .strip_prefix(femtochess_update::DOWNLOADS)?
        .strip_prefix('/')?
        .split_once('/')?;
    let version = tag.strip_prefix('v')?;
    (path == format!("femtochess-corep4x-{version}.bin")).then_some(path)
}

/// Forward card downloads to their real sources.
pub(crate) struct Mirror(pub(crate) Arc<dyn Http>);

impl Http for Mirror {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse> {
        match published(request.url) {
            Some(path) => {
                let url = format!("{UPDATES}/{path}");
                info!("emu: the releases' {path} from the test server, {url}");
                self.0.send(&HttpRequest {
                    url: &url,
                    ..*request
                })
            }
            None => self.0.send(request),
        }
    }
}

/// The network's HTTP client wrapped in the [`Mirror`].
pub(crate) fn mirror_releases(mut network: femtochess_app::Network) -> femtochess_app::Network {
    network.http = Arc::new(Mirror(network.http));
    network
}

/// A firmware that fails at every start, for the rescue's test (#58, `tools/esp-emu/run.py
/// --scenario update`): built with `FEMTOCHESS_EMU_PANIC` set, it panics once the install mode has
/// had its chance, before the radio and the application. Without it, nothing.
pub(crate) fn fail_if_built_to() {
    // Out of the compiler's sight: it would leave out the application after it, and the tables that
    // pack.py looks for.
    if let Some(why) = std::hint::black_box(option_env!("FEMTOCHESS_EMU_PANIC")) {
        crate::fault::fail(&format!(
            "this firmware fails at every start on purpose ({why})"
        ));
    }
}

/// The neutral site of the network's check: IANA's example domain.
const NEUTRAL_URL: &str = "https://example.com/";
/// How long the check waits for Wi-Fi's address.
const ADDRESS_WAIT: Duration = Duration::from_secs(180);
/// The mDNS query's service and its wait (the computers of the network, as the application looks
/// for them).
const SERVICE: &str = "_femtochess-uci._tcp";
const BROWSE_WAIT: Duration = Duration::from_secs(3);

/// Once either uplink has an address: one HTTPS request to a neutral site with the board's client and
/// its certificates, and one mDNS query; each logged.
pub(crate) fn spawn_network_check(
    http: Arc<dyn Http>,
    local: Arc<dyn LocalNetwork>,
) -> std::io::Result<JoinHandle<()>> {
    // In PSRAM: a board has no such thread, and its services find the internal RAM that this one
    // would take from theirs.
    tasks::spawn(
        Driver::NetworkCheck,
        Box::new(move || {
            let start = Instant::now();
            let (link, address) = loop {
                if let Some(ip) = local.ethernet_ip() {
                    break ("Ethernet", ip);
                }
                if let Some(address) = station_address() {
                    break ("Wi-Fi", address);
                }
                if start.elapsed() > ADDRESS_WAIT {
                    warn!("emu: no network address {ADDRESS_WAIT:?} after the start: no check");
                    return;
                }
                std::thread::sleep(Duration::from_secs(1));
            };
            info!("emu: {link}'s address {address}: the network's check");
            if let Err(e) = femtochess_app::network_check::check(&AppThreads, address.into()) {
                warn!("emu: FemtoChess Web FAILED: {e}");
            }
            let asked = Instant::now();
            let request = HttpRequest {
                method: Method::Get,
                url: NEUTRAL_URL,
                headers: &[],
                body: &[],
                silence: None,
            };
            match http.send(&request) {
                Ok(mut response) => {
                    let mut body = Vec::new();
                    let read = std::io::Read::read_to_end(&mut response.body, &mut body);
                    let title = String::from_utf8_lossy(&body)
                        .split_once("<title>")
                        .and_then(|(_, rest)| rest.split_once("</title>"))
                        .map_or_default(|(title, _)| title.to_string());
                    info!(
                        "emu: HTTPS GET {NEUTRAL_URL}: {} in {:?}, {} bytes ({}), title \"{title}\"",
                        response.status,
                        asked.elapsed(),
                        body.len(),
                        match read {
                            Ok(_) => "whole".to_string(),
                            Err(e) => format!("cut: {e}"),
                        }
                    );
                }
                Err(e) => warn!("emu: HTTPS GET {NEUTRAL_URL} FAILED: {e}"),
            }
            let found = local.browse(SERVICE, BROWSE_WAIT);
            info!(
                "emu: mDNS: {SERVICE} asked for {BROWSE_WAIT:?}: {} found{}",
                found.len(),
                found
                    .iter()
                    .map(|f| format!(", \"{}\" at {}:{}", f.name, f.host, f.port))
                    .collect::<String>()
            );
            #[cfg(feature = "emu-ethernet")]
            if let Err(e) = check_failover(local.as_ref(), http.as_ref()) {
                warn!("emu: failover failed: {e}");
            }
        }),
    )
}

/// Exercise the same source address selection as the phone's sign-in page.
/// Check ESP-IDF’s default interface while the station remains joined.
#[cfg(feature = "emu-ethernet")]
fn check_failover(local: &dyn LocalNetwork, http: &dyn Http) -> std::io::Result<()> {
    use std::io::Error;

    use esp_idf_svc::sys;

    let wait = |wired: bool| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(30) {
            let cable = local.ethernet_ip();
            if let Some(sta) = station_address()
                && cable.is_some() == wired
                && let Some(source) = local.local_ip()
                && source == cable.unwrap_or(sta)
            {
                info!("emu: route source {source}");
                return Ok(source);
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        Err(Error::other("route did not converge"))
    };
    wait(true)?;
    // esp-emu has no WPA1 AP. Check the actual C6 station settings after the
    // Improv join, including the trip through ESP-Hosted, without logging credentials.
    let station = crate::ffi::wifi::station_config().map_err(Error::other)?;
    if station.threshold.authmode != sys::wifi_auth_mode_t_WIFI_AUTH_WPA_PSK
        || station.sort_method != sys::wifi_sort_method_t_WIFI_CONNECT_AP_BY_SECURITY
    {
        return Err(Error::other("unexpected C6 station security settings"));
    }
    info!("emu: C6 accepts WPA-Personal and prefers stronger security");
    crate::ffi::ethernet::plug(false).map_err(Error::other)?;
    let fallback = wait(false)
        .and_then(|ip| femtochess_app::network_check::check(&AppThreads, ip))
        .and_then(|()| check_read_timeout(http));
    // Started again even on a failed fallback check.
    crate::ffi::ethernet::plug(true).map_err(Error::other)?;
    fallback?;
    wait(true)?;
    info!("emu: Ethernet failover passed");
    Ok(())
}

/// The test server redirects to a body that starts and then stalls until we hang up.
#[cfg(feature = "emu-ethernet")]
fn check_read_timeout(http: &dyn Http) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Read as _};

    let url = format!("{UPDATES}/redirect");
    let mut reply = http.send(&HttpRequest {
        method: Method::Get,
        url: &url,
        headers: &[],
        body: &[],
        silence: Some(Duration::from_millis(250)),
    })?;
    let mut byte = [0];
    reply.body.read_exact(&mut byte)?;
    if reply.status != 200 || byte != *b"x" {
        return Err(Error::other("unexpected redirect response"));
    }
    match reply.body.read(&mut byte) {
        Err(e) if e.kind() == ErrorKind::TimedOut => {
            info!("emu: redirected body timed out");
            Ok(())
        }
        Err(e) => Err(e),
        Ok(_) => Err(Error::other("stalled response completed")),
    }
}

/// Only on the emulator's disposable flash, before the network worker (in PSRAM) starts.
#[cfg(feature = "emu-ethernet")]
pub(crate) fn check_services(
    partition: esp_idf_svc::nvs::EspDefaultNvsPartition,
) -> Result<(), crate::Error> {
    use std::io::Error;
    use std::sync::mpsc::{self, RecvTimeoutError};

    use esp_idf_svc::nvs::EspNvs;
    use esp_idf_svc::timer::EspTaskTimerService;

    let _access = crate::ffi::flash::Access::here()?;
    let namespace = EspNvs::new(partition, "emu-test", true)?;
    for data in [b"first".as_slice(), b"replacement", b"last"] {
        namespace.set_blob("probe", data)?;
        if namespace.get_blob("probe", &mut [0; 32])? != Some(data) {
            return Err(Error::other("NVS replacement failed").into());
        }
    }
    namespace.remove("probe")?;

    // Dropping an armed timer must also free its captured sender.
    let (sender, receiver) = mpsc::channel();
    let timer = EspTaskTimerService::new()?.timer(move || {
        if sender.send(()).is_err() {
            warn!("emu: cancelled timer fired after the check");
        }
    })?;
    timer.after(Duration::from_secs(30))?;
    drop(timer);
    if receiver.recv_timeout(Duration::from_secs(1)) != Err(RecvTimeoutError::Disconnected) {
        return Err(Error::other("cancelled timer retained its callback").into());
    }
    info!("emu: NVS replacements and timer disposal passed");
    Ok(())
}
