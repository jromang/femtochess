//! The build for Espressif's emulator, esp-emu (the `emu` feature, #190): what the emulator lacks,
//! stood in for, and what the board's own running never asks of the network. Never built for a
//! board.
//!
//! - **The e-board over UART1** ([`spawn_reader`]), in place of the USB host's CDC-ACM port:
//!   esp-emu's USB-OTG is a device, never a host (espressif/esp-emulator#104), so the e-board's
//!   USB link (bring-up step 16) cannot run. `--uart1-tcp` bridges UART1 to a TCP socket on the PC,
//!   where `femtochess-eboard` is the board (its pieces moved by a script), or
//!   passes the bytes on to a real e-board. The same 9600 8N1 bytes as over USB, read by the same
//!   reader with the same protocols (`femtochess_eboard_reader`): only the link differs. The USB
//!   host is still brought up (step 16), to see that it starts.
//! - **A request to a neutral site** and **an mDNS query** once either uplink has an address
//!   ([`spawn_network_check`]): the board makes HTTPS requests only to Lichess, which the emulated
//!   runs never reach.
//! - **FemtoChess Web answers** ([`check_web`]): the board opens its own page and pairs with it, over
//!   the chip's own network code, which lacks calls that a PC's has.
//! - **The releases from a test server** on the PC ([`UPDATES`], #58), signed by the test key,
//!   which the emulator builds trust; and, for the update's test, a version given at build time
//!   (`update::VERSION`) and a firmware that fails at every start ([`fail_if_built_to`]).
//! - **The GitHub release image served by that test server** ([`Mirror`]): a real
//!   release names its firmware there before it is published, and is installed so under esp-emu
//!   before it is (`tools/esp-emu/run.py --scenario release`). Every other URL, Hugging Face's
//!   SD pack repositories among them, is the network's.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::sys::EspError;
use femtochess_eboard_reader::{self as reader, BoardEvent, BoardRequest};
use femtochess_platform::{
    BoardLink, Http, HttpRequest, HttpResponse, LinkError, LocalNetwork, Method, SystemClock,
    ThreadClass, Threads,
};
use femtochess_web::Server;
use log::{info, warn};

use crate::ffi::ethernet::station_address;
use crate::ffi::heap;
use crate::ffi::uart::{Pins, Uart};
use crate::tasks::{self, AppThreads, Driver};

/// The pins of UART1, which `--uart1-tcp` bridges: any, the emulator bridging the UART itself; none of the board's
/// (`docs/book/board/architecture.md`, "Pins and settings").
const TX_PIN: i32 = 20;
const RX_PIN: i32 = 21;
/// The e-board's line, as over USB (`femtochess_platform::usb`: 9600 8N1).
const BAUD: i32 = 9600;
/// The driver's receive buffer: a board dump is 67 bytes, and the reader reads every 20 ms.
const RECEIVE_BUFFER: i32 = 1024;
/// How long a write may wait for room (PicoChess's `BOARD_WRITE_TIMEOUT`, as over USB).
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);

/// How long FemtoChess Web may take to answer the board itself.
const WEB_WAIT: Duration = Duration::from_secs(10);
/// How many threads [`check_threads`] starts.
const FINISHED: usize = 40;

/// Starts threads that end at once, and says what they left taken of the internal RAM: nothing, or
/// each search of Gaia's, which has a thread, would take a little of it for good (the patch 0005 of
/// `patches/`).
pub(crate) fn check_threads() {
    let run = || {
        AppThreads
            .spawn(ThreadClass::LichessAnalysis, Box::new(|| ()))
            .map(JoinHandle::join)
    };
    // The first one makes what the others find.
    let first = run();
    let before = heap::Memory::Internal.free();
    let all = first.is_ok() && (0..FINISHED).all(|_| run().is_ok());
    let left = before.saturating_sub(heap::Memory::Internal.free());
    info!("threads: {FINISHED} ended ({all}), {left} bytes of internal RAM not given back");
}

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

/// The e-board's link on UART1.
#[derive(Clone, Copy, Debug)]
struct UartLink(Uart);

impl UartLink {
    /// UART1's driver, at the e-board's 9600 8N1.
    fn open() -> Result<UartLink, EspError> {
        let pins = Pins {
            tx: TX_PIN,
            rx: RX_PIN,
        };
        Uart::install(pins, BAUD, RECEIVE_BUFFER).map(UartLink)
    }
}

impl BoardLink for UartLink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        self.0
            .write(bytes, WRITE_TIMEOUT)
            .map_err(|e| LinkError::Io(std::io::Error::other(format!("UART1: {e}"))))
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        Ok(self.0.read(buf, timeout))
    }
}

/// The e-board's reader on UART1, as `usb::spawn_reader` on the USB port: its events to
/// `events`, the application's requests to the board.
pub(crate) fn spawn_reader(
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    AppThreads.spawn(
        ThreadClass::EboardReader,
        Box::new(move || {
            let link = match UartLink::open() {
                Ok(link) => {
                    info!(
                        "emu: the e-board on UART1 (GPIO {TX_PIN} out, {RX_PIN} in), {BAUD} 8N1, \
                         in place of the USB host's port"
                    );
                    link
                }
                Err(e) => {
                    warn!("emu: UART1 not set up ({e}): no e-board");
                    return;
                }
            };
            // A UART is never unplugged: the reader asks the board again on the same link.
            reader::read_reconnecting(
                &SystemClock::new(),
                Box::new(link),
                || Ok(Box::new(link) as Box<dyn BoardLink>),
                &events,
                &requests,
            );
        }),
    )
}

/// Opens FemtoChess Web from the board itself and pairs with it: a page, then a request with a body.
fn check_web() -> std::io::Result<()> {
    let server = Server::start(&AppThreads, Ipv4Addr::LOCALHOST.into(), 0, None)?;
    let host = server
        .address
        .trim_start_matches("http://")
        .trim_end_matches('/');
    let code = server.pairing_code().unwrap_or_default();
    for (what, request, body) in [
        ("its page", "GET / HTTP/1.1", ""),
        (
            "a pairing",
            "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair",
            code,
        ),
    ] {
        let mut stream = TcpStream::connect(host)?;
        stream.set_read_timeout(Some(WEB_WAIT))?;
        let length = body.len();
        write!(
            stream,
            "{request}\r\nHost: {host}\r\nContent-Length: {length}\r\n\r\n{body}"
        )?;
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer)?;
        let answer = String::from_utf8_lossy(&answer);
        let status = answer.lines().next().unwrap_or("no answer");
        info!("emu: FemtoChess Web, {what}: {status}");
    }
    Ok(())
}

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
            if let Err(e) = check_web() {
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
            if let Err(e) = check_failover(local.as_ref()) {
                warn!("emu: failover failed: {e}");
            }
        }),
    )
}

/// Exercise the same source address selection as the phone's sign-in page.
/// Check ESP-IDF’s default interface while the station remains joined.
#[cfg(feature = "emu-ethernet")]
fn check_failover(local: &dyn LocalNetwork) -> std::io::Result<()> {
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
                return Ok(());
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
    let fallback = wait(false);
    // Started again even on a failed fallback check.
    crate::ffi::ethernet::plug(true).map_err(Error::other)?;
    fallback?;
    wait(true)?;
    info!("emu: Ethernet failover passed");
    Ok(())
}
