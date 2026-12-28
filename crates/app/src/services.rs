//! The network's services, each on its own thread: Lichess, the computers of the network, Wi-Fi.

use std::sync::Arc;

use femtochess_core::preferences::Preferences;
use femtochess_lichess::service::Service as Lichess;
use femtochess_platform::{LocalNetwork, MemorySecrets, Secrets, Threads};
use femtochess_remote::client::{Connect, RemoteError};
use femtochess_remote::service::{self as remote, Service as Computers};
use femtochess_storage::FolderFiles;
use femtochess_wifi::service::Service as Wifi;
use log::warn;

use crate::Network;
use crate::engines::{Computer, Remote};
use crate::updates::UpdateFlow;

/// What opens the secrets: each service holds its own.
pub(crate) type OpenSecrets = Box<dyn Fn() -> Box<dyn Secrets>>;

/// Whether the services remember what they learn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Remembers {
    All,
    /// A scripted run's: no network remembered, and any free port for the set-up page.
    NoNetwork,
}

impl Remembers {
    pub(crate) fn of(scripted: bool) -> Remembers {
        if scripted {
            Remembers::NoNetwork
        } else {
            Remembers::All
        }
    }
}

/// The network of the device.
enum Link {
    /// None was given.
    Absent,
    /// Its parts wait for the device to have Wi-Fi.
    Waiting(Network),
    Started(Started),
}

/// Those whose thread started: the screens offer nothing of the others.
struct Started {
    http: Arc<dyn femtochess_platform::Http>,
    lichess: Option<Lichess>,
    computers: Option<Computers>,
    wifi: Option<Wifi>,
}

/// The service, or none and why in the log.
fn there<T>(name: &str, started: std::io::Result<T>) -> Option<T> {
    started.map_err(|e| warn!("{name}: no thread: {e}")).ok()
}

/// The services, started once the device has a network. What asks them something looks first
/// whether it has one now (`Capabilities::wifi`).
pub(crate) struct Services {
    link: Link,
    /// Tells the wired lease, independently of the station's scans and of the phone's set-up.
    local: Option<Arc<dyn LocalNetwork>>,
    secrets: OpenSecrets,
    remembers: Remembers,
}

impl Services {
    pub(crate) fn new(
        network: Option<Network>,
        secrets: OpenSecrets,
        remembers: Remembers,
    ) -> Services {
        Services {
            local: network.as_ref().map(|network| network.local.clone()),
            link: network.map_or(Link::Absent, Link::Waiting),
            secrets,
            remembers,
        }
    }

    /// The network, whose services are not started.
    pub(crate) fn waiting(&self) -> Option<&Network> {
        match &self.link {
            Link::Waiting(network) => Some(network),
            Link::Absent | Link::Started(_) => None,
        }
    }

    /// Starts the services that wait for the network, the updates' too.
    pub(crate) fn start(
        &mut self,
        updates: &mut UpdateFlow,
        threads: &Arc<dyn Threads>,
        files: &FolderFiles,
    ) {
        self.link = match std::mem::replace(&mut self.link, Link::Absent) {
            Link::Waiting(network) => {
                updates.connect(threads.as_ref(), network.http.clone(), files.clone());
                Link::Started(self.started(threads, network))
            }
            other => other,
        };
    }

    fn started(&self, threads: &Arc<dyn Threads>, network: Network) -> Started {
        let secrets = &self.secrets;
        let lichess = Lichess::start(
            threads.clone(),
            network.http.clone(),
            secrets(),
            femtochess_lichess::signin::PORT,
            Some(network.local.clone()),
        );
        let computers = Computers::start(threads.clone(), network.local, secrets());
        let wifi = network.wifi.map(|wifi| {
            let (secrets, port) = match self.remembers {
                Remembers::All => (secrets(), network.wifi_port),
                Remembers::NoNetwork => (Box::new(MemorySecrets::default()) as _, 0),
            };
            Wifi::start(threads.as_ref(), wifi, secrets, port)
        });
        Started {
            http: network.http,
            lichess: there("Lichess", lichess),
            computers: there("the computers", computers),
            wifi: wifi.and_then(|wifi| there("Wi-Fi", wifi)),
        }
    }

    pub(crate) fn http(&self) -> Option<Arc<dyn femtochess_platform::Http>> {
        self.all().map(|services| services.http.clone())
    }

    fn all(&self) -> Option<&Started> {
        match &self.link {
            Link::Started(started) => Some(started),
            Link::Absent | Link::Waiting(_) => None,
        }
    }

    pub(crate) fn are_started(&self) -> bool {
        self.all().is_some()
    }

    pub(crate) fn lichess(&self) -> Option<&Lichess> {
        self.all().and_then(|started| started.lichess.as_ref())
    }

    pub(crate) fn computers(&self) -> Option<&Computers> {
        self.all().and_then(|started| started.computers.as_ref())
    }

    pub(crate) fn wifi(&self) -> Option<&Wifi> {
        self.all().and_then(|started| started.wifi.as_ref())
    }

    pub(crate) fn local(&self) -> Option<&Arc<dyn LocalNetwork>> {
        self.local.as_ref()
    }

    /// How the engines reach the computers of `network`, and who the board is to them: `None` when
    /// the board has no id for them, and cannot keep one. It then plays without them.
    pub(crate) fn remote(&self, network: &Network) -> Option<Remote> {
        match remote::board((self.secrets)().as_mut()) {
            Ok(board) => Some(Remote {
                network: network.local.clone(),
                board,
            }),
            Err(e) => {
                warn!("no computer of the network plays: the board's id for them: {e}");
                None
            }
        }
    }

    /// The computer that the preferences chose, when the board was paired with it.
    pub(crate) fn computer(&self, prefs: &Preferences) -> Option<Computer> {
        let (id, _) = prefs.computer.as_ref()?;
        paired_computer((self.secrets)().as_ref(), id)
    }

    /// Resolve the pairing on the worker, so storage reads never delay the next frame.
    pub(crate) fn comparison_bridge(&self, remote: &Remote, id: &str) -> Connect {
        let secrets = (self.secrets)();
        let remote = remote.clone();
        let id = id.to_owned();
        Box::new(move || {
            let pc = paired_computer(secrets.as_ref(), &id).ok_or(RemoteError::Token)?;
            remote.connector(&pc)()
        })
    }
}

fn paired_computer(secrets: &dyn Secrets, id: &str) -> Option<Computer> {
    let token = secrets.get(&remote::token_key(id))?;
    Some(Computer {
        id: id.to_owned(),
        token,
    })
}
