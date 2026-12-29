//! The updates (#58): the releases looked for once a day, and as the player asks; a new firmware
//! installed as they say, and confirmed once it has run a while.

use std::sync::Arc;
use std::time::Duration;

use femtochess_platform::{Http, NewImage, Threads, Update};
use femtochess_storage::FolderFiles;
use femtochess_ui_model::{Found, HostEvent, Power, UpdateFailure, UpdateNews, UpdateState};
use femtochess_update::{Request, Service, Version};
use log::{info, warn};

use crate::records::{Keeps, Records};
use crate::screens::Screens;
use crate::{App, CONFIRM_AFTER, Leaving, Updates};

/// The least time between two checks for a release that the application makes by itself.
const CHECK_EVERY: Duration = Duration::from_hours(24);
/// The store's key of the firmware's version last confirmed (NVS keys: 15 characters at most).
const RAN_KEY: &str = "update-ran";
/// The store's key of the time of the last check made by itself: seconds since 1970, UTC.
const CHECKED_KEY: &str = "update-checked";

/// This start of the firmware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// It is to be confirmed after a while ([`CONFIRM_AFTER`]): a board's rescue counts it as one
    /// that failed until then.
    ToConfirm {
        /// The first one of a new firmware, whose version is kept once confirmed.
        new_firmware: bool,
    },
    /// Nothing is left to confirm; a scripted run confirms nothing.
    Settled,
}

/// The firmware, and the service that looks for its releases.
pub(crate) struct UpdateFlow {
    /// The firmware's install and its confirmation, on a device that has them.
    firmware: Option<Box<dyn Update>>,
    version: String,
    start: Start,
    config: Updates,
    /// Off the screen's thread, once the device has a network.
    service: Option<Service>,
    /// The last check made by itself in this run, and the time of the last one kept (UTC).
    checked: Option<Duration>,
    checked_utc: Option<u64>,
    /// The install the player said yes to, in so many ticks (its screen drawn first).
    install_in: Option<u8>,
}

impl UpdateFlow {
    /// The firmware as it starts: a new one, or an install that did not happen, is said once.
    pub(crate) fn new(
        mut firmware: Option<Box<dyn Update>>,
        config: Updates,
        records: &Records,
        screens: &mut Screens,
    ) -> UpdateFlow {
        let version = firmware
            .as_ref()
            .map_or_else(|| env!("CARGO_PKG_VERSION").to_string(), |u| u.version());
        screens.tell(HostEvent::Found(Found::Firmware(version.clone())));
        let ran = records.recall(RAN_KEY);
        let new_firmware = ran.as_deref() != Some(version.as_str());
        if let Some(old) = ran.filter(|old| *old != version) {
            info!("updates: updated from {old} to {version}");
            let news = UpdateNews::Updated(version.clone());
            screens.tell(HostEvent::Update(news));
        }
        // An install that did not happen, or a firmware the board went back from.
        if let Some(why) = firmware.as_mut().and_then(|u| u.failed_install()) {
            warn!("updates: the new firmware was not installed: {why}");
            screens.tell(HostEvent::Update(UpdateNews::NotInstalled));
        }
        UpdateFlow {
            firmware,
            version,
            start: if records.keeps() == Keeps::Nothing {
                Start::Settled
            } else {
                Start::ToConfirm { new_firmware }
            },
            config,
            service: None,
            checked: None,
            // One that is no number looks for a release now.
            checked_utc: records
                .recall(CHECKED_KEY)
                .and_then(|seconds| seconds.parse().ok()),
            install_in: None,
        }
    }

    pub(crate) fn version(&self) -> &str {
        &self.version
    }

    /// Starts the service, with the device's network.
    pub(crate) fn connect(
        &mut self,
        threads: &dyn Threads,
        http: Arc<dyn Http>,
        files: FolderFiles,
    ) {
        let running = Version::parse(&self.version).unwrap_or_else(|e| {
            warn!("updates: {e}: any firmware is newer");
            Version {
                major: 0,
                minor: 0,
                patch: 0,
                pre: String::new(),
                build: String::new(),
            }
        });
        self.service = Some(Service::start(
            threads,
            http,
            Box::new(files),
            self.config.source.clone(),
            running,
        ));
    }

    pub(crate) fn service(&self) -> Option<&Service> {
        self.service.as_ref()
    }

    /// Asks the service something: whether it is there. One that ended is not asked again.
    fn send(&mut self, request: Request) -> bool {
        let sent = self
            .service
            .as_ref()
            .is_some_and(|service| service.send(request));
        if !sent {
            self.service = None;
        }
        sent
    }

    /// The player says yes to the install: its screen is drawn first.
    pub(crate) fn install_soon(&mut self) {
        self.install_in = Some(1);
    }

    /// A tick passed: whether to install now.
    fn installs_now(&mut self) -> bool {
        let left = self.install_in;
        self.install_in = left.and_then(|ticks| ticks.checked_sub(1));
        left == Some(0)
    }

    /// Whether a day has passed since the last check made by itself: before this start too, when
    /// the time is known.
    fn a_day_passed(&self, now: Duration, utc: Option<u64>) -> bool {
        if !self.config.automatic || self.service.is_none() {
            return false;
        }
        let recent = |at| now.saturating_sub(at) < CHECK_EVERY;
        if self.checked.is_some_and(recent) {
            return false;
        }
        match (utc, self.checked_utc) {
            (Some(utc), Some(last)) => utc < last || utc - last >= CHECK_EVERY.as_secs(),
            _ => true,
        }
    }

    /// A check is made by itself now.
    fn checks(&mut self, now: Duration, utc: Option<u64>, records: &mut Records) {
        self.checked = Some(now);
        if let Some(utc) = utc {
            self.checked_utc = Some(utc);
            if let Err(e) = records.remember(CHECKED_KEY, &utc.to_string()) {
                warn!("updates: the check's time not kept: {e}");
            }
        }
    }

    /// The firmware has run a while since this start: it works. A new firmware's version is
    /// kept then, so that its next starts say nothing.
    fn confirm(&mut self, now: Duration, records: &mut Records) {
        let Start::ToConfirm { new_firmware } = self.start else {
            return;
        };
        if now < CONFIRM_AFTER {
            return;
        }
        self.start = Start::Settled;
        let version = &self.version;
        let done = match self.firmware.as_mut() {
            Some(update) => update.confirm(),
            None => Ok(()),
        };
        match done {
            Ok(()) if new_firmware => {
                info!("updates: firmware {version} confirmed");
                if let Err(e) = records.remember(RAN_KEY, version) {
                    warn!("updates: the version confirmed not kept: {e}");
                }
            }
            Ok(()) => info!("updates: firmware {version} ran a while: this start confirmed"),
            Err(e) => warn!("updates: firmware {version} not confirmed: {e}"),
        }
    }
}

impl App {
    /// The firmware's version.
    pub fn version(&self) -> &str {
        self.updates.version()
    }

    /// A release may be looked for, downloaded and installed: the device has its network.
    pub(super) fn updates_enabled(&self) -> bool {
        self.capabilities.wifi && self.updates.service().is_some()
    }

    pub(super) fn request_update(&mut self, request: Request) {
        if !self.updates_enabled() {
            return;
        }
        self.tell(HostEvent::Update(UpdateNews::Asked(request.clone())));
        if !self.updates.send(request) {
            self.updates_say(UpdateState::Failed(UpdateFailure::Offline));
        }
    }

    /// The updates' news, for the screens.
    pub(super) fn updates_say(&mut self, state: UpdateState) {
        self.tell(HostEvent::Update(UpdateNews::State(state)));
    }

    /// The updates: their news for the screens; a new firmware confirmed once it has run a
    /// while; the install the player said yes to; the check made by itself.
    pub(super) fn updates_tick(&mut self) {
        let now = self.now();
        while let Some(state) = self.updates.service().and_then(Service::poll) {
            self.updates_say(state);
        }
        self.updates.confirm(now, &mut self.records);
        if self.updates.installs_now() {
            self.install();
        }
        if self.check_due(now) {
            info!("updates: the day's check");
            self.request_update(Request::Check);
            let utc = self.clocks.utc();
            self.updates.checks(now, utc, &mut self.records);
        }
    }

    /// Whether to look for a release now, unasked: once a day, with either uplink up, nothing under way,
    /// out of a game (online or on the board).
    fn check_due(&self, now: Duration) -> bool {
        self.updates_enabled()
            && self.ui.online()
            && self.ui.update_idle()
            && !self.ui.game_in_progress(&self.session)
            && self.updates.a_day_passed(now, self.clocks.utc())
    }

    /// Installs the firmware downloaded, as the player said: made ready, then the board restarts.
    fn install(&mut self) {
        if !self.ui.update_power_available() {
            self.updates_say(UpdateState::Failed(UpdateFailure::Install));
            return;
        }
        let now = self.now();
        let done = match (self.updates.firmware.as_mut(), self.ui.new_firmware()) {
            (Some(update), Some(firmware)) => update.install(&NewImage {
                path: femtochess_update::FIRMWARE,
                version: &firmware.version.to_string(),
                sha256: &firmware.sha256,
            }),
            _ => Err(std::io::ErrorKind::Unsupported.into()),
        };
        match done {
            Ok(()) => {
                info!("updates: the firmware installs as the board restarts");
                self.leaving = Some(Leaving {
                    power: Power::Restart,
                    since: now,
                });
            }
            Err(e) => {
                warn!("updates: the firmware not installed: {e}");
                self.updates_say(UpdateState::Failed(UpdateFailure::Install));
            }
        }
    }
}
