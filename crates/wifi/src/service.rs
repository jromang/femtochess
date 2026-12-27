//! Wi-Fi off the screen's thread. At start the board joins the strongest network it remembers;
//! on request it opens its own network for a phone ([`crate::portal`]). The screen sends
//! [`Request`]s and polls [`State`]s, and never waits on the radio.

use std::net::IpAddr;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use femtochess_i18n::Language;
use femtochess_platform::{Secrets, ThreadClass, Threads, Wifi, WifiFailure, WifiNetwork};
use femtochess_random::secret;
use log::warn;

use crate::dns::Dns;
use crate::known;
use crate::portal::{Portal, Progress, Visit};
use crate::qr;

/// The page's port on the board: the phone's sign-in page is plain `http://192.168.4.1/`.
pub const PORT: u16 = 80;

/// The board's own network closes by itself after this long.
const SETUP_TIMEOUT: Duration = Duration::from_mins(10);

/// After joining, the board's own network stays this long, for the phone to see it worked.
const LINGER: Duration = Duration::from_secs(20);

/// The prefix of the board's own networks' names, left out of the list of networks to join.
const OWN_PREFIX: &str = "FemtoChess-";

/// How often the board checks it is still on its network, and how often it tries its
/// remembered networks again while it is on none.
#[derive(Clone, Copy, Debug)]
struct Timing {
    check: Duration,
    retry: Duration,
}

const TIMING: Timing = Timing {
    check: Duration::from_secs(10),
    retry: Duration::from_secs(60),
};

/// What the screen asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Open the board's own network for a phone; its page in the phone's language, else in
    /// the device's, given.
    Setup(Language),
    /// Close it.
    Cancel,
    /// Forget a network, and leave it.
    Forget(String),
    /// Join a network given by other means (the installer, over USB: [`crate::improv`]) and
    /// remember it if that works.
    Join { ssid: String, password: String },
    /// Scan for networks: the result comes through [`Service::networks`].
    Scan,
}

/// The board's own network, open for a phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    /// Its name and password.
    pub network: String,
    pub password: String,
    /// What the QR code holds, for a phone's camera to join it.
    pub qr_text: String,
    /// The page, for a phone that does not open it by itself.
    pub address: String,
    /// A phone shows the page.
    pub phone: bool,
    /// The network the phone chose, being joined.
    pub joining: Option<String>,
    /// The last network that failed, and why.
    pub failed: Option<(String, WifiFailure)>,
}

/// Where the board stands with Wi-Fi.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum State {
    /// Looking at what it remembers.
    #[default]
    Starting,
    /// It remembers no network.
    NotSetUp,
    /// None of the remembered networks could be joined: the last one tried, and why.
    Offline {
        failed: Option<(String, WifiFailure)>,
    },
    Connecting {
        ssid: String,
    },
    Connected {
        ssid: String,
        ip: IpAddr,
    },
    SettingUp(Box<Setup>),
}

/// The screen's side.
#[derive(Debug)]
pub struct Service {
    remembered: Arc<Mutex<Vec<String>>>,
    inbox: Sender<Request>,
    states: Receiver<State>,
    scans: Receiver<Vec<WifiNetwork>>,
}

impl Service {
    /// Starts the thread, which first joins a remembered network. `port`: the page's port
    /// ([`PORT`] on a board, any free one on a PC). Fails without room for the thread.
    pub fn start(
        threads: &dyn Threads,
        wifi: Box<dyn Wifi>,
        secrets: Box<dyn Secrets>,
        port: u16,
    ) -> std::io::Result<Service> {
        Service::start_with(threads, wifi, secrets, port, TIMING)
    }

    fn start_with(
        threads: &dyn Threads,
        wifi: Box<dyn Wifi>,
        secrets: Box<dyn Secrets>,
        port: u16,
        timing: Timing,
    ) -> std::io::Result<Service> {
        let (inbox, input) = mpsc::channel();
        let (out, states) = mpsc::channel();
        let (scanned, scans) = mpsc::channel();
        let remembered = Arc::default();
        let worker = Worker {
            remembered: Arc::clone(&remembered),
            wifi,
            secrets,
            port,
            out,
            scanned,
            input,
            connected: None,
            timing,
        };
        threads.spawn(ThreadClass::Wifi, Box::new(move || worker.run()))?;
        Ok(Service {
            remembered,
            inbox,
            states,
            scans,
        })
    }

    pub fn send(&self, request: Request) {
        if self.inbox.send(request).is_err() {
            warn!("Wi-Fi: its thread is gone: a request is lost");
        }
    }

    /// The latest news, if any; never blocks.
    pub fn poll(&self) -> Option<State> {
        self.states.try_recv().ok()
    }

    /// The next news, waiting for it at most `timeout` (for the tests and the scripted runs).
    pub fn wait(&self, timeout: Duration) -> Option<State> {
        self.states.recv_timeout(timeout).ok()
    }

    /// The networks a [`Request::Scan`] found, if it is done; never blocks.
    pub fn networks(&self) -> Option<Vec<WifiNetwork>> {
        self.scans.try_recv().ok()
    }

    /// Only the names leave the worker. A reader never waits for a flash operation.
    pub fn remembered(&self) -> Option<Vec<String>> {
        match self.remembered.try_lock() {
            Ok(names) => Some(names.clone()),
            Err(std::sync::TryLockError::WouldBlock) => None,
            Err(std::sync::TryLockError::Poisoned(error)) => {
                warn!("Wi-Fi: remembered network list unavailable: {error}");
                None
            }
        }
    }
}

/// The device's own network, open for a phone to choose the one to join.
struct Opened {
    portal: Portal,
    /// None on a PC, where port 53 is refused: the page's address is then typed.
    dns: Option<Dns>,
    /// Those in range when it opened.
    networks: Vec<WifiNetwork>,
    setup: Setup,
    progress: Progress,
    since: Instant,
    joined: Option<Instant>,
}

impl Opened {
    /// Whether the phone had the time to read that the network is joined, or nobody came.
    fn is_over(&self) -> bool {
        self.joined.is_some_and(|at| at.elapsed() >= LINGER)
            || self.since.elapsed() >= SETUP_TIMEOUT
    }
}

/// The name and the password of the device's own network. The name, which the whole neighbourhood
/// sees, tells nothing of the password.
fn own_network([n0, n1, p0, p1, p2, p3]: [u8; 6]) -> (String, String) {
    let password = u32::from_le_bytes([p0, p1, p2, p3]) % 100_000_000;
    (
        format!("{OWN_PREFIX}{n0:02X}{n1:02X}"),
        format!("{password:08}"),
    )
}

struct Worker {
    remembered: Arc<Mutex<Vec<String>>>,
    wifi: Box<dyn Wifi>,
    secrets: Box<dyn Secrets>,
    port: u16,
    out: Sender<State>,
    scanned: Sender<Vec<WifiNetwork>>,
    input: Receiver<Request>,
    connected: Option<(String, IpAddr)>,
    timing: Timing,
}

impl Worker {
    fn run(mut self) {
        self.join_known();
        let mut tried = Instant::now();
        loop {
            match self.input.recv_timeout(self.timing.check) {
                Ok(Request::Setup(language)) => self.setup(language),
                Ok(Request::Cancel) => {}
                Ok(Request::Forget(ssid)) => self.forget(&ssid),
                Ok(Request::Join { ssid, password }) => self.join(&ssid, &password),
                Ok(Request::Scan) => {
                    let networks = self.scan();
                    // The application closes: nobody reads them.
                    let _ = self.scanned.send(networks);
                }
                Err(RecvTimeoutError::Timeout) => {
                    if self.connected.is_some() {
                        // The network dropped (out of range, a restarted box): join again.
                        if !self.wifi.is_connected() {
                            self.connected = None;
                            self.join_known();
                            tried = Instant::now();
                        }
                    } else if tried.elapsed() >= self.timing.retry
                        && !known::load(&*self.secrets).is_empty()
                    {
                        self.join_known();
                        tried = Instant::now();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// Joins a network given by other means, and remembers it if that works.
    fn join(&mut self, ssid: &str, password: &str) {
        self.send(State::Connecting {
            ssid: ssid.to_string(),
        });
        match self.connect(ssid, password) {
            Ok(()) => self.send(self.settled(None)),
            Err(failure) => {
                self.connected = None;
                self.send(self.settled(Some((ssid.to_string(), failure))));
            }
        }
    }

    /// Connects to a network, and remembers it once it is joined.
    fn connect(&mut self, ssid: &str, password: &str) -> Result<(), WifiFailure> {
        let ip = self.wifi.connect(ssid, password)?;
        if let Err(e) = known::remember(&mut *self.secrets, ssid, password) {
            warn!("Wi-Fi: could not remember the network: {e}");
        } else {
            self.publish(&known::load(&*self.secrets));
        }
        self.connected = Some((ssid.to_string(), ip));
        Ok(())
    }

    fn send(&self, state: State) {
        // The application closes: nobody reads it.
        let _ = self.out.send(state);
    }

    /// Where things stand once nothing is under way.
    fn settled(&self, failed: Option<(String, WifiFailure)>) -> State {
        match &self.connected {
            Some((ssid, ip)) => State::Connected {
                ssid: ssid.clone(),
                ip: *ip,
            },
            None if known::load(&*self.secrets).is_empty() => State::NotSetUp,
            None => State::Offline { failed },
        }
    }

    /// The networks in range, each name once at its strongest, the board's own left out.
    fn scan(&mut self) -> Vec<WifiNetwork> {
        let mut seen: Vec<WifiNetwork> = Vec::new();
        let found = self.wifi.scan().unwrap_or_else(|e| {
            warn!("Wi-Fi: no networks scanned: {e}");
            Vec::new()
        });
        for network in found {
            if network.ssid.is_empty() || network.ssid.starts_with(OWN_PREFIX) {
                continue;
            }
            match seen.iter_mut().find(|n| n.ssid == network.ssid) {
                Some(known) if known.signal >= network.signal => {}
                Some(known) => *known = network,
                None => seen.push(network),
            }
        }
        seen.sort_by_key(|n| std::cmp::Reverse(n.signal));
        seen
    }

    /// Joins the strongest remembered network in range; all of them in turn if the scan saw
    /// none.
    fn join_known(&mut self) {
        let known = known::load(&*self.secrets);
        self.publish(&known);
        if known.is_empty() {
            self.send(State::NotSetUp);
            return;
        }
        let seen = self.scan();
        let mut order: Vec<&known::Known> = seen
            .iter()
            .filter_map(|n| known.iter().find(|k| k.ssid == n.ssid))
            .collect();
        if order.is_empty() {
            order = known.iter().collect();
        }
        let mut failed = None;
        for network in order {
            self.send(State::Connecting {
                ssid: network.ssid.clone(),
            });
            match self.wifi.connect(&network.ssid, &network.password) {
                Ok(ip) => {
                    self.connected = Some((network.ssid.clone(), ip));
                    self.send(self.settled(None));
                    return;
                }
                Err(failure) => failed = Some((network.ssid.clone(), failure)),
            }
        }
        self.send(self.settled(failed));
    }

    fn publish(&self, networks: &[known::Known]) {
        let names = networks.iter().map(|n| n.ssid.clone()).collect();
        match self.remembered.lock() {
            Ok(mut list) => *list = names,
            Err(error) => warn!("Wi-Fi: cannot publish network names: {error}"),
        }
    }

    fn forget(&mut self, ssid: &str) {
        if let Err(e) = known::forget(&mut *self.secrets, ssid) {
            warn!("Wi-Fi: could not forget a network: {e}");
            return;
        }
        self.publish(&known::load(&*self.secrets));
        if self.connected.as_ref().is_some_and(|(s, _)| s == ssid) {
            self.wifi.disconnect();
            self.connected = None;
        }
        self.send(self.settled(None));
    }

    /// The board's own network, until a network is joined from the phone, the screen cancels
    /// or time runs out.
    fn setup(&mut self, language: Language) {
        let Some(mut opened) = self.open(language) else {
            return;
        };
        self.send(State::SettingUp(Box::new(opened.setup.clone())));
        while !self.is_cancelled(&opened.networks) {
            if let Some(dns) = &opened.dns {
                dns.serve();
            }
            let wait = Duration::from_millis(100);
            for visit in opened.portal.serve(&opened.progress, wait) {
                self.visited(&mut opened, visit);
            }
            if opened.is_over() {
                break;
            }
        }
        self.wifi.stop_access_point();
        self.send(self.settled(None));
    }

    fn open(&mut self, language: Language) -> Option<Opened> {
        let (network, password) = match secret::bytes() {
            Ok(drawn) => own_network(drawn),
            Err(e) => {
                warn!("Wi-Fi: no randomness: {e}");
                return None;
            }
        };
        let networks = self.scan();
        let ip = match self.wifi.start_access_point(&network, &password) {
            Ok(ip) => ip,
            Err(e) => {
                warn!("Wi-Fi: no access point: {e}");
                self.send(self.settled(None));
                return None;
            }
        };
        let portal = match Portal::start(ip, self.port, language) {
            Ok(portal) => portal,
            Err(e) => {
                warn!("Wi-Fi: no page: {e}");
                self.wifi.stop_access_point();
                self.send(self.settled(None));
                return None;
            }
        };
        let dns = match ip {
            // Without it the phone does not open the page by itself: its QR code is shown too.
            IpAddr::V4(v4) => Dns::start(v4)
                .inspect_err(|e| warn!("Wi-Fi: no name server for the set-up: {e}"))
                .ok(),
            IpAddr::V6(_) => None,
        };
        Some(Opened {
            setup: Setup {
                qr_text: qr::join_code(&network, &password),
                network,
                password,
                address: portal.address(),
                phone: false,
                joining: None,
                failed: None,
            },
            portal,
            dns,
            progress: Progress::Choosing {
                networks: networks.clone(),
                failed: None,
            },
            networks,
            since: Instant::now(),
            joined: None,
        })
    }

    /// Answers the screen, which may have had enough, or be gone.
    fn is_cancelled(&mut self, networks: &[WifiNetwork]) -> bool {
        match self.input.try_recv() {
            Ok(Request::Cancel) | Err(TryRecvError::Disconnected) => return true,
            Ok(Request::Forget(ssid)) => {
                if let Err(e) = known::forget(&mut *self.secrets, &ssid) {
                    warn!("Wi-Fi: could not forget a network: {e}");
                } else {
                    self.publish(&known::load(&*self.secrets));
                }
            }
            Ok(Request::Scan) => {
                let _ = self.scanned.send(networks.to_vec());
            }
            Ok(Request::Setup(_) | Request::Join { .. }) | Err(TryRecvError::Empty) => {}
        }
        false
    }

    fn visited(&mut self, opened: &mut Opened, visit: Visit) {
        let setup = &mut opened.setup;
        let first = !setup.phone;
        setup.phone = true;
        let (ssid, password) = match visit {
            Visit::Join { ssid, password } => (ssid, password),
            Visit::Seen => {
                if first {
                    self.send(State::SettingUp(Box::new(setup.clone())));
                }
                return;
            }
        };
        setup.joining = Some(ssid.clone());
        self.send(State::SettingUp(Box::new(setup.clone())));
        setup.joining = None;
        // The page answered "joining"; the phone's refreshes wait meanwhile.
        match self.connect(&ssid, &password) {
            Ok(()) => {
                opened.progress = Progress::Joined { ssid };
                opened.joined = Some(Instant::now());
                self.send(self.settled(None));
            }
            Err(failure) => {
                setup.failed = Some((ssid, failure));
                opened.progress = Progress::Choosing {
                    networks: opened.networks.clone(),
                    failed: setup.failed.clone(),
                };
                self.send(State::SettingUp(Box::new(setup.clone())));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_platform::MemorySecrets;
    use femtochess_test_support::{NoRoomFor, StdThreads};
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};

    /// A radio that sees two networks and knows Home's password; it drops once `drop` is set.
    #[derive(Default)]
    struct FakeWifi {
        drop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Wifi for FakeWifi {
        fn scan(&mut self) -> std::io::Result<Vec<WifiNetwork>> {
            let network = |ssid: &str, signal| WifiNetwork {
                ssid: ssid.into(),
                signal,
                secure: true,
            };
            Ok(vec![
                network("Club", 40),
                network("Home", 70),
                network("Home", 90),
                network("FemtoChess-0000", 99),
            ])
        }
        fn connect(&mut self, ssid: &str, password: &str) -> Result<IpAddr, WifiFailure> {
            match (ssid, password) {
                ("Home", "secret") => Ok(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))),
                ("Home", _) => Err(WifiFailure::WrongPassword),
                _ => Err(WifiFailure::NotFound),
            }
        }
        fn disconnect(&mut self) {}
        fn is_connected(&mut self) -> bool {
            !self.drop.swap(false, std::sync::atomic::Ordering::SeqCst)
        }
        fn start_access_point(&mut self, _: &str, password: &str) -> std::io::Result<IpAddr> {
            assert_eq!(password.len(), 8);
            Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))
        }
        fn stop_access_point(&mut self) {}
    }

    /// The next state, waiting for it.
    fn next(service: &Service) -> State {
        service
            .states
            .recv_timeout(Duration::from_secs(5))
            .expect("a state")
    }

    fn post(address: &str, body: &str) -> String {
        let host = address
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let mut stream = TcpStream::connect(&host).expect("connect");
        write!(
            stream,
            "POST /join HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .expect("send");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("read");
        response
    }

    #[test]
    fn the_networks_name_tells_nothing_of_its_password() {
        let (name, password) = own_network([0xa1, 0xb2, 1, 0, 0, 0]);
        assert_eq!((&*name, &*password), ("FemtoChess-A1B2", "00000001"));
        assert_eq!(own_network([0, 0, 1, 0, 0, 0]).1, password);
    }

    #[test]
    fn a_service_without_its_thread_is_none() {
        let wifi = Box::new(FakeWifi::default());
        let full = NoRoomFor(&[ThreadClass::Wifi]);
        let started = Service::start(&full, wifi, Box::new(MemorySecrets::default()), 0);
        let refused = started.expect_err("no room");
        assert_eq!(refused.kind(), std::io::ErrorKind::OutOfMemory);
    }

    #[test]
    fn joins_a_remembered_network_at_start() {
        let mut secrets = MemorySecrets::default();
        known::remember(&mut secrets, "Club", "x").expect("stored");
        known::remember(&mut secrets, "Home", "secret").expect("stored");
        let service = Service::start(
            &StdThreads,
            Box::new(FakeWifi::default()),
            Box::new(secrets),
            0,
        )
        .expect("a thread");
        // Home is the strongest of the two in range.
        assert_eq!(
            next(&service),
            State::Connecting {
                ssid: "Home".into()
            }
        );
        assert!(matches!(next(&service), State::Connected { ssid, .. } if ssid == "Home"));
        service.send(Request::Forget("Home".into()));
        assert_eq!(next(&service), State::Offline { failed: None });
        assert_eq!(service.remembered(), Some(vec!["Club".into()]));
    }

    #[test]
    fn joins_again_when_the_network_drops_and_joins_from_the_installer() {
        let wifi = FakeWifi::default();
        let drop = wifi.drop.clone();
        let timing = Timing {
            check: Duration::from_millis(20),
            retry: Duration::from_millis(20),
        };
        let service = Service::start_with(
            &StdThreads,
            Box::new(wifi),
            Box::new(MemorySecrets::default()),
            0,
            timing,
        )
        .expect("a thread");
        assert_eq!(next(&service), State::NotSetUp);

        // The installer gives a network over USB: a wrong password, then the right one.
        service.send(Request::Join {
            ssid: "Home".into(),
            password: "nope".into(),
        });
        assert_eq!(
            next(&service),
            State::Connecting {
                ssid: "Home".into()
            }
        );
        assert_eq!(
            next(&service),
            State::NotSetUp,
            "nothing remembered from a failure"
        );
        service.send(Request::Join {
            ssid: "Home".into(),
            password: "secret".into(),
        });
        assert_eq!(
            next(&service),
            State::Connecting {
                ssid: "Home".into()
            }
        );
        assert!(matches!(next(&service), State::Connected { .. }));

        // The box restarts: the board notices and joins again.
        drop.store(true, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(
            next(&service),
            State::Connecting {
                ssid: "Home".into()
            }
        );
        assert!(matches!(next(&service), State::Connected { .. }));

        service.send(Request::Scan);
        let networks = loop {
            if let Some(networks) = service.networks() {
                break networks;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let names: Vec<&str> = networks.iter().map(|n| n.ssid.as_str()).collect();
        assert_eq!(
            names,
            ["Home", "Club"],
            "strongest first, once, without the board's own"
        );
    }

    #[test]
    fn sets_up_a_network_from_the_phone() {
        let service = Service::start(
            &StdThreads,
            Box::new(FakeWifi::default()),
            Box::new(MemorySecrets::default()),
            0,
        )
        .expect("a thread");
        assert_eq!(next(&service), State::NotSetUp);
        service.send(Request::Setup(Language::En));
        let State::SettingUp(setup) = next(&service) else {
            panic!("setting up")
        };
        assert!(setup.network.starts_with("FemtoChess-"));
        assert_eq!(
            setup.qr_text,
            format!("WIFI:T:WPA;S:{};P:{};;", setup.network, setup.password)
        );

        // A wrong password: said on the page and on the screen.
        let page = post(&setup.address, "ssid=Home&password=nope");
        assert!(page.contains("Joining “Home”"));
        assert!(
            matches!(next(&service), State::SettingUp(s) if s.joining.as_deref() == Some("Home"))
        );
        let State::SettingUp(after) = next(&service) else {
            panic!("still setting up")
        };
        assert_eq!(
            after.failed,
            Some(("Home".into(), WifiFailure::WrongPassword))
        );

        // The right one: joined and remembered; the screen can close the board's network.
        post(&setup.address, "ssid=Home&password=secret");
        assert!(matches!(next(&service), State::SettingUp(_)));
        assert!(matches!(next(&service), State::Connected { ssid, .. } if ssid == "Home"));
        service.send(Request::Cancel);
        assert!(matches!(next(&service), State::Connected { .. }));
    }
}
