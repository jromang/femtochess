//! The build for Espressif's emulator, esp-emu (the `emu` feature, #190): what the emulator lacks,
//! stood in for, and what the board's own running never asks of the network. Never built for a
//! board.
//!
//! - **The e-board over UART1** ([`spawn_reader`]), in place of the USB host's CDC-ACM port:
//!   esp-emu's USB-OTG is a device, never a host (espressif/esp-emulator#104), so the e-board's
//!   USB link (bring-up step 16) cannot run. `--uart1-tcp` bridges UART1 to a TCP socket on the PC,
//!   where the simulator's `femtochess-eboard` is the board (its pieces moved by a script), or
//!   passes the bytes on to a real e-board. The same 9600 8N1 bytes as over USB, read by the same
//!   reader with the same protocols (`femtochess_core::reader`): only the link differs. The USB
//!   host is still brought up (step 16), to see that it starts.
//! - **A request to a neutral site** and **an mDNS query** once either uplink has an address
//!   ([`spawn_network_check`]): the board makes HTTPS requests only to Lichess, which the emulated
//!   runs never reach.
//! - **The releases from a test server** on the PC ([`UPDATES`], #58), signed by the test key,
//!   which the emulator builds trust; and, for the update's test, a version given at build time
//!   (`update::VERSION`) and a firmware that fails at every start ([`fail_if_built_to`]).
//! - **The GitHub release image served by that test server** ([`Mirror`]): a real
//!   release names its firmware there before it is published, and is installed so under esp-emu
//!   before it is (`tools/esp-emu/run.py --scenario release`). Every other URL, Hugging Face's
//!   SD pack repositories among them, is the network's.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use esp_idf_svc::hal::cpu::Core;
use esp_idf_svc::sys::{
    self, EspError, esp, uart_config_t, uart_hw_flowcontrol_t_UART_HW_FLOWCTRL_DISABLE,
    uart_parity_t_UART_PARITY_DISABLE, uart_port_t, uart_stop_bits_t_UART_STOP_BITS_1,
    uart_word_length_t_UART_DATA_8_BITS,
};
use femtochess_core::reader::{self, BoardEvent, BoardRequest};
use femtochess_platform::{
    BoardLink, Content, Http, HttpRequest, HttpResponse, LinkError, LocalNetwork, Method,
};
use femtochess_update::image::EMULATOR_MARK;
use log::{info, warn};

use crate::tasks;

/// The UART `--uart1-tcp` bridges.
const PORT: uart_port_t = 1;
/// Its pins: any, the emulator bridging the UART itself; none of the board's
/// (`docs/book/board/architecture.md`, "Pins and settings").
const TX_PIN: i32 = 20;
const RX_PIN: i32 = 21;
/// The e-board's line, as over USB (`femtochess_platform::usb`: 9600 8N1).
const BAUD: i32 = 9600;
/// The driver's receive buffer: a board dump is 67 bytes, and the reader reads every 20 ms.
const RECEIVE_BUFFER: i32 = 1024;
/// How long a write may wait for room (PicoChess's `BOARD_WRITE_TIMEOUT`, as over USB).
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// The reader's thread, as over USB (`usb.rs`).
const READER_PRIORITY: u8 = 6;
const READER_STACK: usize = 16 * 1024;

/// The releases' folder under esp-emu (#58): a test server on the PC, in plain HTTP
/// (`tools/esp-emu/run.py --scenario update`). esp-emu's user-mode network (`--net
/// user,net=10.0.2.0/24`) gives the firmware 10.0.2.2 and its gateway 10.0.2.1, through which the
/// firmware reaches the PC's loopback address (esp-emulator's docs/guides/BROWSER.md, "the same as
/// with --net user in the native emulator").
pub(crate) const UPDATES: &str = "http://10.0.2.1:8649";

/// Says on the console what this build is: the mark that `release-tool` looks for, so that no such
/// build is ever signed for boards.
pub(crate) fn announce() {
    let mark = std::hint::black_box(EMULATOR_MARK);
    warn!("emu: {}", String::from_utf8_lossy(mark));
}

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
        fail(&format!(
            "this firmware fails at every start on purpose ({why})"
        ));
    }
}

/// A panic made on purpose.
fn fail(why: &str) -> ! {
    panic!("emu: {why}")
}

/// The card's file that asks for a fault (`tools/esp-emu/run.py --scenario crash`), by its word.
const FAULT_FILE: &str = "emu-fault.txt";
/// How long the application runs before a fault asked of it: its screen drawn.
const FAULT_AFTER: Duration = Duration::from_secs(8);

/// The fault that the card asks for, to see what the next starts make of it (#278).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    None,
    /// `content`: the application crashes on the card's content, at each start that reads it.
    Content,
    /// `panic`: the interface's thread panics, once.
    Panic(Instant),
    /// `freeze`: the interface's thread answers no more, once.
    Freeze(Instant),
}

impl Fault {
    /// Reads what is asked, when the start reads the card's content.
    pub(crate) fn asked(content: Content) -> Fault {
        let path = std::path::Path::new(crate::SD).join(FAULT_FILE);
        let asked = match std::fs::read_to_string(&path) {
            Ok(asked) if content == Content::Read => asked,
            _ => return Fault::None,
        };
        info!("emu: the card asks for a fault: {}", asked.trim());
        let fault = match asked.trim() {
            "content" => return Fault::Content,
            "panic" => Fault::Panic(Instant::now()),
            "freeze" => Fault::Freeze(Instant::now()),
            _ => return Fault::None,
        };
        // Once: the next start is a good one.
        match std::fs::remove_file(&path) {
            Ok(()) => fault,
            Err(e) => {
                warn!("emu: {FAULT_FILE} stays, no fault: {e}");
                Fault::None
            }
        }
    }

    /// The application reads the ROMs: where a card may crash it.
    pub(crate) fn read_roms(self) {
        if self == Fault::Content {
            fail("this card's content crashes the application");
        }
    }

    /// The fault, when its time has come: from the interface's loop.
    pub(crate) fn happen(self) {
        match self {
            Fault::Panic(from) if from.elapsed() > FAULT_AFTER => fail("a panic asked by the card"),
            Fault::Freeze(from) if from.elapsed() > FAULT_AFTER => {
                info!("emu: the interface's thread stops here");
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            _ => {}
        }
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
#[derive(Debug)]
struct UartLink;

impl UartLink {
    /// UART1's driver, at the e-board's 9600 8N1.
    fn open() -> Result<UartLink, EspError> {
        let config = uart_config_t {
            baud_rate: BAUD,
            data_bits: uart_word_length_t_UART_DATA_8_BITS,
            parity: uart_parity_t_UART_PARITY_DISABLE,
            stop_bits: uart_stop_bits_t_UART_STOP_BITS_1,
            flow_ctrl: uart_hw_flowcontrol_t_UART_HW_FLOWCTRL_DISABLE,
            ..Default::default()
        };
        // SAFETY: UART1, which nothing else uses, set up once from the reader's thread: its
        // parameters (a valid configuration), its pins, then its driver with a receive buffer
        // and no queue.
        unsafe {
            esp!(sys::uart_param_config(PORT, &config))?;
            // `uart_set_pin` is a macro of ESP-IDF v6's, for this function: no RTS, CTS, DTR, DSR.
            esp!(sys::_uart_set_pin6(PORT, TX_PIN, RX_PIN, -1, -1, -1, -1))?;
            esp!(sys::uart_driver_install(
                PORT,
                RECEIVE_BUFFER,
                0,
                0,
                std::ptr::null_mut(),
                0
            ))?;
        }
        Ok(UartLink)
    }
}

/// FreeRTOS ticks for a duration, at least one.
fn ticks(duration: Duration) -> u32 {
    let ms = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
    (ms / (1000 / sys::configTICK_RATE_HZ)).max(1)
}

impl BoardLink for UartLink {
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError> {
        // SAFETY: the driver copies `bytes`, valid for the call, into its transmit FIFO; then
        // waits for them to be sent.
        let written = unsafe { sys::uart_write_bytes(PORT, bytes.as_ptr().cast(), bytes.len()) };
        if usize::try_from(written).ok() != Some(bytes.len()) {
            return Err(LinkError::Io(std::io::Error::other(format!(
                "UART1: {written} of {} bytes written",
                bytes.len()
            ))));
        }
        // SAFETY: a wait on the driver installed above.
        esp!(unsafe { sys::uart_wait_tx_done(PORT, ticks(WRITE_TIMEOUT)) })
            .map_err(|e| LinkError::Io(std::io::Error::other(format!("UART1: {e}"))))
    }

    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError> {
        if buf.is_empty() {
            return Ok(0);
        }
        // One byte waited for, then what came with it: the driver's read would wait for the
        // whole buffer.
        // SAFETY: the driver writes at most one byte into `buf`.
        let first =
            unsafe { sys::uart_read_bytes(PORT, buf.as_mut_ptr().cast(), 1, ticks(timeout)) };
        if first <= 0 {
            return Ok(0);
        }
        let mut more = 0;
        // SAFETY: a query of the driver installed above, written into `more`.
        unsafe { sys::uart_get_buffered_data_len(PORT, &mut more) };
        let more = more.min(buf.len() - 1);
        if more == 0 {
            return Ok(1);
        }
        // SAFETY: the driver writes at most `more` bytes after the first, within `buf`.
        let rest =
            unsafe { sys::uart_read_bytes(PORT, buf[1..].as_mut_ptr().cast(), more as u32, 0) };
        Ok(1 + usize::try_from(rest).unwrap_or(0))
    }
}

/// The e-board's reader on UART1, as `usb::spawn_reader` on the USB port: its events to
/// `events`, the application's requests to the board.
pub(crate) fn spawn_reader(
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<JoinHandle<()>> {
    tasks::spawn(
        c"board-reader",
        Core::Core0,
        READER_PRIORITY,
        READER_STACK,
        Box::new(move || {
            let link: Box<dyn BoardLink> = match UartLink::open() {
                Ok(link) => {
                    info!(
                        "emu: the e-board on UART1 (GPIO {TX_PIN} out, {RX_PIN} in), {BAUD} 8N1, \
                         in place of the USB host's port"
                    );
                    Box::new(link)
                }
                Err(e) => {
                    warn!("emu: UART1 not set up ({e}): no e-board");
                    return;
                }
            };
            // A UART is never unplugged: the reader asks the board again on the same link.
            reader::read_reconnecting(
                link,
                || Ok(Box::new(UartLink) as Box<dyn BoardLink>),
                &events,
                &requests,
            );
        }),
    )
}

/// Once either uplink has an address: one HTTPS request to a neutral site with the board's client and
/// its certificates, and one mDNS query; each logged.
pub(crate) fn spawn_network_check(
    http: Arc<dyn Http>,
    local: Arc<dyn LocalNetwork>,
) -> std::io::Result<JoinHandle<()>> {
    // In PSRAM: a board has no such thread, and its services find the internal RAM that this one
    // would take from theirs.
    tasks::spawn_in_psram(
        c"emu-net",
        Core::Core0,
        4,
        16 * 1024,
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
                        .map(|(title, _)| title.to_string())
                        .unwrap_or_default();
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

/// The station's IPv4 address, once it has one.
fn station_address() -> Option<std::net::Ipv4Addr> {
    // SAFETY: a look-up of ESP-IDF's default station interface by its key (a static string);
    // null when it does not exist.
    let netif = unsafe { sys::esp_netif_get_handle_from_ifkey(c"WIFI_STA_DEF".as_ptr()) };
    if netif.is_null() {
        return None;
    }
    let mut info = sys::esp_netif_ip_info_t::default();
    // SAFETY: an existing interface; ESP-IDF writes its addresses into `info`.
    esp!(unsafe { sys::esp_netif_get_ip_info(netif, &mut info) }).ok()?;
    let address = std::net::Ipv4Addr::from(u32::from_be(info.ip.addr));
    (!address.is_unspecified()).then_some(address)
}

#[cfg(feature = "emu-ethernet")]
pub(crate) static ETHERNET: std::sync::atomic::AtomicPtr<std::ffi::c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// Exercise the same source address selection as the phone's sign-in page.
/// Check ESP-IDF’s default interface while the station remains joined.
#[cfg(feature = "emu-ethernet")]
fn check_failover(local: &dyn LocalNetwork) -> std::io::Result<()> {
    use std::io::Error;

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
    let mut config = sys::wifi_config_t {
        sta: Default::default(),
    };
    // SAFETY: the C6 is up and ESP-IDF fills the station member on success.
    let station = unsafe {
        esp!(sys::esp_wifi_get_config(
            sys::wifi_interface_t_WIFI_IF_STA,
            &mut config
        ))
        .map_err(Error::other)?;
        config.sta
    };
    if station.threshold.authmode != sys::wifi_auth_mode_t_WIFI_AUTH_WPA_PSK
        || station.sort_method != sys::wifi_sort_method_t_WIFI_CONNECT_AP_BY_SECURITY
    {
        return Err(Error::other("unexpected C6 station security settings"));
    }
    info!("emu: C6 accepts WPA-Personal and prefers stronger security");
    let driver = ETHERNET.load(std::sync::atomic::Ordering::Acquire);
    // SAFETY: the installed driver lives until reboot. Only this test cycles it.
    esp!(unsafe { sys::esp_eth_stop(driver) }).map_err(Error::other)?;
    let fallback = wait(false);
    // SAFETY: restart the same stopped driver even on a failed fallback check.
    esp!(unsafe { sys::esp_eth_start(driver) }).map_err(Error::other)?;
    fallback?;
    wait(true)?;
    info!("emu: Ethernet failover passed");
    Ok(())
}
