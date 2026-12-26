//! Hardware abstraction: what the logic crates need from a board, as traits.
//!
//! Each board in `boards/` and the desktop simulator implement them; no type of a vendor SDK
//! appears in the signatures. Traits are added here as features need them (display, touch,
//! audio, storage, network, BLE…).

use std::fmt;
use std::time::Duration;

pub use clock::{Clock, SystemClock};
pub use memory::MemorySecrets;

mod clock;
mod memory;
mod recovery;
pub mod usb;

pub use recovery::{CRASH_REPORT, Cause, Content, Recovery};

/// Error on the link to the chessboard.
#[derive(Debug)]
pub enum LinkError {
    /// The board was unplugged or the link closed.
    Disconnected,
    /// Any other I/O error.
    Io(std::io::Error),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::Disconnected => write!(f, "board disconnected"),
            LinkError::Io(e) => write!(f, "board link: {e}"),
        }
    }
}

impl std::error::Error for LinkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LinkError::Io(e) => Some(e),
            LinkError::Disconnected => None,
        }
    }
}

impl From<std::io::Error> for LinkError {
    fn from(e: std::io::Error) -> LinkError {
        LinkError::Io(e)
    }
}

/// Which electronic chessboard is at the end of a link, that is which protocol speaks to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum BoardKind {
    /// The e-board protocol of `femtochess-eboard-proto`: the USB e-board, the simulator's
    /// emulated board.
    #[default]
    EBoard,
    /// A Certabo board: text lines over USB serial.
    Certabo,
    /// Tabutronic Bauerino in eBoard mode with classic v1 lights.
    Bauerino,
    /// Millennium's ChessLink module: USB serial, 7 data bits and odd parity added by the host.
    ChessLink,
    SaitekOsa,
    /// A Chessnut board: USB HID reports, or Bluetooth LE notifications.
    Chessnut,
    /// A USB-serial converter whose IDs do not tell which board is behind it.
    Unidentified,
}

impl BoardKind {
    /// Whether FemtoChess speaks this board's protocol: all but a converter not yet identified.
    pub fn supported(self) -> bool {
        self != BoardKind::Unidentified
    }
}

impl fmt::Display for BoardKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            BoardKind::EBoard => "e-board",
            BoardKind::Certabo => "Certabo board",
            BoardKind::Bauerino => "Tabutronic Bauerino",
            BoardKind::ChessLink => "Millennium ChessLink",
            BoardKind::SaitekOsa => "Saitek OSA",
            BoardKind::Chessnut => "Chessnut board",
            BoardKind::Unidentified => "unidentified board",
        })
    }
}

/// A byte stream to the electronic chessboard: USB serial on a board, a serial port or an
/// emulated board on the PC.
pub trait BoardLink: Send {
    /// Switch speed and DTR during serial discovery. Keep 8N1 and RTS asserted.
    fn set_serial(&mut self, _baud: u32, _dtr: bool) -> Result<(), LinkError> {
        Err(LinkError::Io(std::io::ErrorKind::Unsupported.into()))
    }

    /// Sends bytes to the chessboard.
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError>;

    /// Reads what the chessboard sent, waiting at most `timeout`. Returns 0 when nothing came.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError>;

    /// Which board this link reaches: the e-board unless the link knows better (a board's USB
    /// IDs, [`usb::known`]).
    fn kind(&self) -> BoardKind {
        BoardKind::EBoard
    }

    /// Output report IDs declared by the open HID interface. An unreadable descriptor
    /// gives an empty slice. Other transports, including Bluetooth LE, return None.
    fn hid_output_reports(&self) -> Option<&[u8]> {
        None
    }

    /// The boards to try in turn when the link's IDs do not tell which board it is (a USB-serial
    /// chip's generic IDs, [`usb::KnownBoard::probe`]): the reader asks each as PicoChess finds
    /// its boards, and the first that answers is the board. None: [`BoardLink::kind`] is sure.
    fn probe(&self) -> &'static [BoardKind] {
        &[]
    }
}

/// The screen of a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u16,
    pub height: u16,
    /// Size of a pixel in micrometres (99 on the CoreP4X), to size text and touch targets.
    pub pixel_pitch_um: u16,
    pub touch: bool,
}

/// What a board offers; features without their hardware are hidden, not broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub screen: Option<Screen>,
    /// A link to the e-board ([`BoardLink`]): USB host on the CoreP4X.
    pub eboard: bool,
    /// The SD card ([`Files`]): mounted on a board, a folder on the PC. Without it, nothing is
    /// saved to it.
    pub card: bool,
    pub ble: bool,
    pub wifi: bool,
    pub audio_out: bool,
    pub microphone: bool,
    /// Memory available to the engines, in bytes.
    pub engine_memory: usize,
    /// Maia and Gaia fit in the engines' memory together: the tutor judges a game against Maia
    /// with Gaia, and shows the players' share from Maia in a game against Gaia (#90); a hint or
    /// an analysis during a game against Maia leaves Maia in memory. The PC; the CoreP4X since
    /// Maia's weights are in int8 there (#155: 5.1 MiB, where in f32 they took 20.8 beside Gaia's
    /// 16). Without it, one big engine at a time.
    pub maia_and_gaia: bool,
    pub cores: u8,
    /// Of the parts the board lacks, those it has the hardware for but which did not start (a
    /// driver's set-up failed, a module did not answer): the screens then say that it failed,
    /// rather than that the device has none. Empty when the board cannot tell.
    pub failed: Vec<Part>,
}

/// A part of a board that [`Capabilities`] says present or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    /// [`Capabilities::eboard`].
    Eboard,
    /// [`Capabilities::card`].
    Card,
    /// [`Capabilities::ble`].
    Ble,
    /// [`Capabilities::wifi`].
    Wifi,
    /// [`Capabilities::audio_out`].
    AudioOut,
    /// [`Capabilities::microphone`].
    Microphone,
}

impl Part {
    /// Every part, in the order of [`Capabilities`]' fields.
    pub const ALL: [Part; 6] = [
        Part::Eboard,
        Part::Card,
        Part::Ble,
        Part::Wifi,
        Part::AudioOut,
        Part::Microphone,
    ];
}

/// Whether a board has a part, and if not, why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Present,
    /// The device has none.
    Absent,
    /// The device has the hardware, but it did not start.
    Failed,
}

impl Capabilities {
    /// Whether the board has `part`.
    pub fn has(&self, part: Part) -> bool {
        match part {
            Part::Eboard => self.eboard,
            Part::Card => self.card,
            Part::Ble => self.ble,
            Part::Wifi => self.wifi,
            Part::AudioOut => self.audio_out,
            Part::Microphone => self.microphone,
        }
    }

    /// Gives the board `part`, or takes it away.
    pub fn set(&mut self, part: Part, present: bool) {
        let flag = match part {
            Part::Eboard => &mut self.eboard,
            Part::Card => &mut self.card,
            Part::Ble => &mut self.ble,
            Part::Wifi => &mut self.wifi,
            Part::AudioOut => &mut self.audio_out,
            Part::Microphone => &mut self.microphone,
        };
        *flag = present;
    }

    /// Whether the board has `part`, has none, or has one that did not start.
    pub fn presence(&self, part: Part) -> Presence {
        if self.has(part) {
            Presence::Present
        } else if self.failed.contains(&part) {
            Presence::Failed
        } else {
            Presence::Absent
        }
    }
}

/// Starts the application's own threads, by their name: each engine's ([`ENGINE_THREAD`],
/// [`GAIA_THREAD`]), the voice's ([`VOICE_THREAD`]) and the updates' ([`UPDATE_THREAD`]). A board
/// gives each its stack size, its core (the ESP32-P4's second core for the engines and the voice)
/// and its priority; the PC std's defaults. A thread ends when `run` returns.
pub trait Threads: Send + Sync {
    /// Starts `run` on a new thread named `name`.
    fn spawn(
        &self,
        name: &str,
        run: Box<dyn FnOnce() + Send>,
    ) -> std::io::Result<std::thread::JoinHandle<()>>;
}

/// An engine's thread: it runs as long as the engine plays (searches, a machine emulated), and
/// builds Maia (its weights read from the card).
pub const ENGINE_THREAD: &str = "engine";
/// Gaia's thread, the opponent's or the analysing Gaia's: it builds Gaia, whose per-thread data
/// is built on the stack, and runs its searches, which are deep (`femtochess_gaia::STACK`). The
/// threads Gaia starts from it (a helper for each search, gaiachess's reporter) take std's
/// settings from it, or a board's: the board gives it settings they inherit.
pub const GAIA_THREAD: &str = "gaia";
/// The voice's thread: it decodes what the voice says, clip by clip, while the loudspeaker plays
/// it (`femtochess_audio::player`).
pub const VOICE_THREAD: &str = "voice";
/// The updates' thread (`femtochess_update`): it checks for a release, downloads it to the card
/// and checks what it downloaded (each file's SHA-256 as it comes).
pub const UPDATE_THREAD: &str = "update";
/// Local HTTP and WebSocket worker. File writes go to the card, never to flash.
pub const WEB_THREAD: &str = "web";
/// A thread of the start's: it reads something of the card while the start goes on, and ends.
pub const LOAD_THREAD: &str = "load";

/// A file read in parts (opening books, network weights).
pub trait ReadSeek: std::io::Read + std::io::Seek + Send {}

impl<T: std::io::Read + std::io::Seek + Send> ReadSeek for T {}

/// Files on the SD card (a folder on the PC). Paths are relative to the card's root and use
/// `/` (`games/2026-12-12-1830.pgn`); a path that leaves the card is refused.
pub trait Files: Send {
    /// Writes a whole file, creating its folders: on the card once it returns. A power cut
    /// meanwhile may leave half of it (`femtochess_storage` writes what the player would miss).
    fn write(&mut self, path: &str, data: &[u8]) -> std::io::Result<()>;

    /// Reads a whole file, a small one: what may be long is opened.
    fn read(&self, path: &str) -> std::io::Result<Vec<u8>>;

    /// Opens a file to read it in parts, without loading it.
    fn open(&self, path: &str) -> std::io::Result<Box<dyn ReadSeek>>;

    /// Creates a file to write it in parts as they come (a download), creating its folders; a
    /// file already there is emptied first. What was written is on the card once the writer is
    /// flushed (where a failure to write shows) and dropped.
    fn create(&mut self, path: &str) -> std::io::Result<Box<dyn std::io::Write + Send>>;

    /// Renames the file `from` to `to`, replacing the file at `to` if there is one (FAT renames
    /// only to a free name: that file is removed first there), creating `to`'s folders.
    fn rename(&mut self, from: &str, to: &str) -> std::io::Result<()>;

    /// Removes a file; one that is not there is no error.
    fn remove(&mut self, path: &str) -> std::io::Result<()>;

    /// Whether a file is there.
    fn exists(&self, path: &str) -> bool;

    /// The names of the files right in the folder `path`, in no order (its folders may be among
    /// them); none when there is no such folder.
    fn list(&self, path: &str) -> std::io::Result<Vec<String>>;

    /// The card's free space, in bytes (`Unsupported` when the board cannot tell).
    fn free_space(&self) -> std::io::Result<u64>;
}

/// A firmware to install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewImage<'a> {
    /// Where the card has it (`update/femtochess.bin`).
    pub path: &'a str,
    /// A semantic version.
    pub version: &'a str,
    /// In lowercase hexadecimal, from the release's signed manifest.
    pub sha256: &'a str,
}

/// The firmware's own updates (#58): the version that runs, the install of a new one, and the
/// word that a new one works. A board installs a new image as it restarts, writing its
/// application's partition from the card; the simulator pretends.
pub trait Update: Send {
    /// The version of the firmware that runs, a semantic version ("0.1.0").
    fn version(&self) -> String;

    /// Makes ready the install of `image`, whose size and SHA-256 were checked as it was
    /// downloaded. Its manifest is beside it, `update/latest.json` with its signature
    /// `update/latest.json.sig`: they say its version and its SHA-256 again, which the board
    /// compares with those given here before it writes: the card may have changed meanwhile. The
    /// image is installed as the board restarts, which the host does when the application says
    /// (`Power::Restart`, after this returned). Called from the screen's thread: it returns at
    /// once, what takes long being done at the restart.
    fn install(&mut self, image: &NewImage<'_>) -> std::io::Result<()>;

    /// The firmware that runs works: the application has run for a while since it started
    /// (called once a start, after the same while, whether the firmware is new or not). A
    /// board's rescue, which goes back to the previous image after starts that failed, counts
    /// this start as one that did not fail. Quick, and nothing to do when nothing is pending.
    fn confirm(&mut self) -> std::io::Result<()>;

    /// Why the install made ready before the last restart did not happen (the image refused
    /// before anything was written), or why the board went back to its previous firmware (a new
    /// one whose starts failed): for the application to say that the new firmware could not be
    /// installed. Said once: `None` afterwards, and whenever nothing went wrong.
    fn failed_install(&mut self) -> Option<String> {
        None
    }
}

/// What the loudspeaker plays: 16-bit mono samples at its rate, which the loudspeaker's own
/// thread (a sound card's callback, a thread feeding a codec) takes as it needs them. That thread
/// owns it: what it shares with the others is its own affair.
pub trait AudioSource: Send {
    /// Fills `out` with the samples that come next, silence where there are none yet or no more:
    /// whether more is still to come after them. It may be called from a sound card's callback:
    /// it only takes what is ready, waits for no lock, and neither allocates nor frees memory.
    fn fill(&mut self, out: &mut [i16]) -> bool;

    /// Waits at most `timeout` for something to play: whether something is there. For a thread
    /// that feeds a codec, while nothing sounds; never called from a callback.
    fn wait(&mut self, timeout: Duration) -> bool;
}

/// The loudspeaker: it plays what an [`AudioSource`] gives, from its own thread, without
/// blocking the caller.
pub trait AudioOut {
    /// The rate the samples must have, in Hz.
    fn sample_rate(&self) -> u32;

    /// Plays what `source` gives from now on, in place of what it played.
    fn play(&mut self, source: Box<dyn AudioSource>);
}

/// What happens on a Bluetooth LE peripheral.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BleEvent {
    /// A central subscribed to the notifications: an app is connected.
    Connected,
    Disconnected,
    /// The central wrote to the receive characteristic.
    Received(Vec<u8>),
}

/// A Bluetooth LE peripheral offering one UART-like service (a characteristic the central
/// writes, one the peripheral notifies), advertised under a name: the Pegasus emulation.
pub trait BleUart {
    /// The next event, if any; never blocks.
    fn poll(&mut self) -> Option<BleEvent>;

    /// Sends one message to the connected central, in as many notifications as the link needs.
    fn notify(&mut self, data: &[u8]);
}

/// A Wi-Fi network a scan found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    /// Signal strength, 0 to 100.
    pub signal: u8,
    /// A password is needed.
    pub secure: bool,
}

/// Why joining a network failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WifiFailure {
    WrongPassword,
    /// No network of that name in range.
    NotFound,
    /// Joined, but no address came (DHCP).
    NoAddress,
    /// Anything else, in English.
    Other(String),
}

/// The board's Wi-Fi radio: the C6 module through ESP-Hosted on the CoreP4X. It can join a
/// network and, at the same time, be an access point that a phone joins to set it up. Calls
/// may block: they run on the network's thread, never the screen's.
pub trait Wifi: Send {
    /// The networks in range, strongest first.
    fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>>;

    /// Joins `ssid`, leaving any other network: the board's address there, or why not.
    fn connect(&mut self, ssid: &str, password: &str) -> Result<std::net::IpAddr, WifiFailure>;

    /// Leaves the network.
    fn disconnect(&mut self);

    /// Whether the board is still on the network it joined (it may have dropped).
    fn is_connected(&mut self) -> bool;

    /// Opens the board's own network (WPA2, `password` of 8 characters or more), alongside
    /// the joined one if any: the board's address on it.
    fn start_access_point(
        &mut self,
        ssid: &str,
        password: &str,
    ) -> std::io::Result<std::net::IpAddr>;

    fn stop_access_point(&mut self);
}

/// An HTTP method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Delete,
}

/// An HTTP(S) request. Header values may hold secrets (a bearer token): an implementation
/// never logs them.
#[derive(Clone, Copy, Debug)]
pub struct HttpRequest<'a> {
    pub method: Method,
    pub url: &'a str,
    pub headers: &'a [(&'a str, &'a str)],
    pub body: &'a [u8],
    /// How long the server may stay silent while the response's body is read: the read then
    /// fails with [`std::io::ErrorKind::TimedOut`], so that a dead connection does not hold its
    /// thread. None: the implementation's own limit.
    pub silence: Option<Duration>,
}

/// How long a body may be silent when its request does not say.
pub const HTTP_SILENCE: Duration = Duration::from_secs(90);

/// The response headers an implementation hands over, when the server sent them: a board's
/// client gives a header only by its name.
pub const RESPONSE_HEADERS: [&str; 1] = ["Retry-After"];

/// A response whose body is read as it arrives: some answers are endless streams (a game's
/// moves), which end when the body is dropped.
pub struct HttpResponse {
    pub status: u16,
    /// Those of [`RESPONSE_HEADERS`] that the server sent.
    pub headers: Vec<(&'static str, String)>,
    pub body: Box<dyn std::io::Read + Send>,
}

impl HttpResponse {
    /// The value of a header of [`RESPONSE_HEADERS`], if the server sent it.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// The headers of [`RESPONSE_HEADERS`], each looked up with `find` in a client's response.
pub fn response_headers(find: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    RESPONSE_HEADERS
        .into_iter()
        .filter_map(|name| find(name).map(|value| (name, value)))
        .collect()
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

/// An HTTPS client: `esp_http_client` on a board, a Rust client on the PC. Any status is a
/// response; only a failure to talk to the server is an error.
pub trait Http: Send + Sync {
    fn send(&self, request: &HttpRequest<'_>) -> std::io::Result<HttpResponse>;
}

/// The statuses a GET's redirect has: Moved Permanently, Found, See Other, Temporary Redirect,
/// Permanent Redirect (never 304, Not Modified).
pub const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];

/// Where a redirect from `from` leads, as a client follows it: its `Location` header made a whole
/// URL. A whole URL is taken as it is; a path (`/…`: Hugging Face sends its small files' through
/// its own cache so), a query (`?…`) or a name in `from`'s folder, on `from`'s server; `//host/…`
/// with `from`'s scheme; a fragment (`#…`) dropped, as it never reaches a server. None for
/// nowhere (an empty header), for anything but HTTP(S), and from HTTPS to plain HTTP (ESP-IDF's
/// client refuses that downgrade too).
pub fn redirect_target(from: &str, location: &str) -> Option<String> {
    let location = location.trim();
    let location = location.split('#').next().unwrap_or(location);
    let (scheme, rest) = from.split_once("://")?;
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (origin, path) = rest.split_at(origin_end);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    // A scheme, as RFC 3986 spells one, before `://`: else a path or a name.
    let whole = location.split_once("://").is_some_and(|(s, _)| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
    });
    let target = if location.is_empty() {
        return None;
    } else if whole {
        location.to_string()
    } else if let Some(rest) = location.strip_prefix("//") {
        format!("{scheme}://{rest}")
    } else if location.starts_with('/') {
        format!("{scheme}://{origin}{location}")
    } else if location.starts_with('?') {
        let path = if path.is_empty() { "/" } else { path };
        format!("{scheme}://{origin}{path}{location}")
    } else {
        let folder = path.rfind('/').map_or("/", |end| &path[..=end]);
        format!("{scheme}://{origin}{folder}{location}")
    };
    let (to, _) = target.split_once("://")?;
    let (from, to) = (scheme.to_ascii_lowercase(), to.to_ascii_lowercase());
    match (from.as_str(), to.as_str()) {
        ("https", "https") | ("http", "http" | "https") => Some(target),
        _ => None,
    }
}

/// A connection to a computer of the local network: bytes both ways.
pub trait Connection: std::io::Read + std::io::Write + Send {
    /// Reads give up after `timeout` (none: they wait as long as it takes).
    fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()>;
}

impl Connection for std::net::TcpStream {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> std::io::Result<()> {
        std::net::TcpStream::set_read_timeout(self, timeout)
    }
}

/// A service a computer announces on the local network (mDNS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Its instance's name, as its owner gave it ("Study PC").
    pub name: String,
    /// Its address.
    pub host: String,
    pub port: u16,
    /// Its TXT record.
    pub txt: Vec<(String, String)>,
}

impl Found {
    /// The value of `key` in its TXT record.
    pub fn txt(&self, key: &str) -> Option<&str> {
        self.txt
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// The local network: TCP connections, and the services computers announce over mDNS
/// (`esp_mdns` on a board).
pub trait LocalNetwork: Send + Sync {
    /// Address a phone can use to reach the board on its preferred network.
    /// Hosts without a specific implementation use the sign-in server's socket probe.
    fn local_ip(&self) -> Option<std::net::IpAddr> {
        None
    }

    /// Current wired address, absent without a live link and a DHCP lease.
    fn ethernet_ip(&self) -> Option<std::net::Ipv4Addr> {
        None
    }

    fn connect(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> std::io::Result<Box<dyn Connection>>;

    /// The services of `service` (`_femtochess-uci._tcp`) heard within `wait`.
    fn browse(&self, service: &str, wait: Duration) -> Vec<Found>;
}

/// Small secrets (the Lichess token, Wi-Fi passwords): the NVS on a board, in plain text
/// (docs/adr/0002-no-efuses.md), a private file on the PC. Never on the SD card, never in logs.
pub trait Secrets: Send {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()>;
    fn remove(&mut self, key: &str) -> std::io::Result<()>;
}

/// Small values the board keeps across a power cut and writes often (the game in progress):
/// its NVS on a board, a folder on the PC. A write is whole or not done at all.
pub trait Store: Send {
    fn get(&self, key: &str) -> Option<Vec<u8>>;
    fn set(&mut self, key: &str, value: &[u8]) -> std::io::Result<()>;
    fn remove(&mut self, key: &str) -> std::io::Result<()>;
}

/// The first second of 2026: a wall clock before it was never set (a board's starts at 1970).
pub const KNOWN_FROM: u64 = 1_767_225_600;

/// Where the wall clock's time came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeSource {
    /// The network's time: SNTP on a board; on the PC its own clock, which follows it.
    Network,
    /// Set by hand on the device.
    Hand,
}

/// The wall clock, in UTC: the board's RTC and its system time, the PC's clock. The time shown
/// and the games' dates read it (in the player's time zone); the game clocks, the engines and the
/// vintage machines keep the monotonic clock.
pub trait WallClock: Send {
    /// The seconds since 1970-01-01 00:00 UTC; `None` while the time is not known (never set, or
    /// lost while the board was off): never 1970.
    fn now(&self) -> Option<u64>;

    /// Where the time came from, as the board knows it; `None` while it is not known.
    fn source(&self) -> Option<TimeSource>;

    /// Sets the time by hand, `seconds` since 1970 (UTC): the RTC and the system's time on a
    /// board; on the PC an offset over its clock, which is left as it is.
    fn set(&mut self, seconds: u64) -> std::io::Result<()>;
}

/// The monotonic clock: the time since the device started, which only goes forward. The game
/// clocks, the notices and the delays before the screens rest read it, whatever happens to the
/// wall clock.
pub trait Uptime: Send {
    fn elapsed(&self) -> Duration;
}

/// The system's own, from that instant on.
impl Uptime for std::time::Instant {
    fn elapsed(&self) -> Duration {
        std::time::Instant::elapsed(self)
    }
}

/// A calendar date and time: UTC from the board's RTC or the PC's clock, or the local time of a
/// zone (`femtochess_core::zones`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTime {
    /// The date and time `seconds` after 1970-01-01 00:00 UTC.
    pub fn from_unix(seconds: u64) -> DateTime {
        // Days to civil date: Howard Hinnant's algorithm (proleptic Gregorian calendar).
        let days = (seconds / 86_400) as i64;
        let rem = seconds % 86_400;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        DateTime {
            year,
            month,
            day,
            hour: (rem / 3600) as u8,
            minute: (rem / 60 % 60) as u8,
            second: (rem % 60) as u8,
        }
    }

    /// The seconds since 1970-01-01 00:00 UTC; `None` before then or for a date that does not
    /// exist.
    pub fn to_unix(&self) -> Option<u64> {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        let month_days = match self.month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        if self.day == 0
            || self.day > month_days
            || self.hour > 23
            || self.minute > 59
            || self.second > 59
        {
            return None;
        }
        // Civil date to days: Howard Hinnant's algorithm, the inverse of `from_unix`'s.
        let (month, day) = (i64::from(self.month), i64::from(self.day));
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let yoe = year - era * 400;
        let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        let seconds = days * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second);
        u64::try_from(seconds).ok()
    }

    /// The day of the week, 0 for Sunday.
    pub fn weekday(&self) -> Option<u8> {
        // 1970-01-01 was a Thursday.
        self.to_unix().map(|s| ((s / 86_400 + 4) % 7) as u8)
    }

    /// "2026.12.12", as in PGN.
    pub fn pgn_date(&self) -> String {
        format!("{:04}.{:02}.{:02}", self.year, self.month, self.day)
    }

    /// "18:30:05", as PGN's `UTCTime`.
    pub fn pgn_time(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }

    /// "2026-12-12-183005", for file names.
    pub fn stamp(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}-{:02}{:02}{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_present_absent_or_failed() {
        let mut capabilities = Capabilities {
            screen: None,
            eboard: true,
            card: true,
            ble: true,
            wifi: true,
            audio_out: true,
            microphone: true,
            engine_memory: 0,
            maia_and_gaia: false,
            cores: 1,
            failed: vec![Part::Wifi],
        };
        for part in Part::ALL {
            assert_eq!(capabilities.presence(part), Presence::Present, "{part:?}");
            capabilities.set(part, false);
            assert!(!capabilities.has(part));
        }
        assert_eq!(capabilities.presence(Part::Wifi), Presence::Failed);
        assert_eq!(capabilities.presence(Part::AudioOut), Presence::Absent);
        assert!(!capabilities.wifi && !capabilities.audio_out && !capabilities.eboard);
    }

    #[test]
    fn a_redirect_leads_to_a_whole_url() {
        let resolve = "https://huggingface.co/datasets/jromanghf/femtochess-releases/resolve/main/latest.json";
        // Hugging Face's small files: a path on its own server, with a query.
        assert_eq!(
            redirect_target(
                resolve,
                "/api/resolve-cache/datasets/jromanghf/femtochess-releases/0123abcd/latest.json?%2Fdatasets%2Fx&_id=1"
            )
            .as_deref(),
            Some(
                "https://huggingface.co/api/resolve-cache/datasets/jromanghf/femtochess-releases/0123abcd/latest.json?%2Fdatasets%2Fx&_id=1"
            )
        );
        // Its large ones: a signed URL on its CDN, as it is.
        let cdn = "https://us.aws.cdn.hf.co/xet-bridge-us/6b24/2d1a?X-Xet-Cas-Uid=public&Expires=1&Policy=eyJ9&Signature=a~b";
        assert_eq!(redirect_target(resolve, cdn).as_deref(), Some(cdn));
        assert_eq!(
            redirect_target(resolve, &format!("  {cdn}\r")).as_deref(),
            Some(cdn),
            "the header's spaces"
        );
        // A port kept; a scheme's case.
        assert_eq!(
            redirect_target("http://10.0.2.1:8649/latest.json", "/v2/latest.json").as_deref(),
            Some("http://10.0.2.1:8649/v2/latest.json")
        );
        assert_eq!(
            redirect_target("HTTPS://example.org/a", "HTTPS://example.net/b").as_deref(),
            Some("HTTPS://example.net/b")
        );
        // In the same folder, a query, another server with the same scheme, a fragment.
        assert_eq!(
            redirect_target("https://h.org/a/b/c.json?x=1", "d.bin").as_deref(),
            Some("https://h.org/a/b/d.bin")
        );
        assert_eq!(
            redirect_target("https://h.org", "d.bin").as_deref(),
            Some("https://h.org/d.bin")
        );
        assert_eq!(
            redirect_target("https://h.org/a/c.json?x=1", "?x=2").as_deref(),
            Some("https://h.org/a/c.json?x=2")
        );
        assert_eq!(
            redirect_target("https://h.org/a", "//cdn.org/f?s=1").as_deref(),
            Some("https://cdn.org/f?s=1")
        );
        assert_eq!(
            redirect_target("https://h.org/a", "/b#part").as_deref(),
            Some("https://h.org/b")
        );
        // Up from plain HTTP, never down from HTTPS, nothing but HTTP(S), nowhere.
        assert_eq!(
            redirect_target("http://h.org/a", "https://h.org/a").as_deref(),
            Some("https://h.org/a")
        );
        assert_eq!(redirect_target("https://h.org/a", "http://h.org/a"), None);
        assert_eq!(redirect_target("https://h.org/a", "ftp://h.org/a"), None);
        assert_eq!(
            redirect_target("https://h.org/a", "svn+ssh://h.org/a"),
            None
        );
        assert_eq!(redirect_target("https://h.org/a", ""), None);
        assert_eq!(redirect_target("h.org/a", "/b"), None, "not a URL");
    }

    #[test]
    fn unix_time_to_calendar() {
        let epoch = DateTime::from_unix(0);
        assert_eq!((epoch.year, epoch.month, epoch.day), (1970, 1, 1));
        // 2000-02-29 12:34:56 (a leap day).
        let leap = DateTime::from_unix(951_827_696);
        assert_eq!(leap.stamp(), "2000-02-29-123456");
        assert_eq!(leap.pgn_time(), "12:34:56");
        // 2026-12-12 00:00:00.
        assert_eq!(DateTime::from_unix(1_797_033_600).pgn_date(), "2026.12.12");
    }

    #[test]
    fn calendar_to_unix_time_and_back() {
        for seconds in [0, 951_827_696, 1_797_033_600, 4_102_444_799, 4_107_542_400] {
            assert_eq!(DateTime::from_unix(seconds).to_unix(), Some(seconds));
        }
        let day = |year, month, day| DateTime {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
            second: 0,
        };
        assert_eq!(day(1969, 12, 31).to_unix(), None);
        assert_eq!(day(2026, 2, 29).to_unix(), None);
        assert_eq!(day(2026, 13, 1).to_unix(), None);
        assert_eq!(day(2026, 4, 31).to_unix(), None);
        assert_eq!(day(2024, 2, 29).to_unix(), Some(1_709_164_800));
        // 2026-12-16 is a Wednesday, 1970-01-01 a Thursday.
        assert_eq!(day(2026, 12, 16).weekday(), Some(3));
        assert_eq!(day(1970, 1, 1).weekday(), Some(4));
    }
}
