//! Settings › Updates (#58): the firmware's version, what a release brings (a newer firmware, the
//! card's new files, items offered), its download and its install; their row in the settings,
//! and their news on Home.
//!
//! Nothing downloads or installs without the player's yes: Download, then Restart to install
//! (or, the card's files alone, Restart to use them). Never during a game.

use std::time::Duration;

use femtochess_core::session::{NOTE_DURATION, Session};
use femtochess_platform::Part;
use femtochess_update::{Available, Failure, NewFirmware, Request, State};

use crate::command::UpdateCommand;
use crate::navigation::Touch;
use crate::{Action, Command, Language, Power, Ui, View, text};

/// How long the news of a release, or of an update done, stays on Home.
pub(crate) const NEWS: Duration = Duration::from_secs(10);

/// Where the updates stand, as the screens show them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Updates {
    /// Changes when a previously displayed action or selection may be stale.
    revision: u32,
    /// The firmware's version.
    pub(crate) version: String,
    /// The updates' service's latest news.
    pub(crate) state: State,
    /// What the last check found, kept while it downloads and after a failure.
    pub(crate) found: Option<Box<Available>>,
    /// The offered items the player took, by id.
    pub(crate) accepted: Vec<String>,
}

impl Updates {
    /// The release found, when it changes something (not when it only offers items).
    pub(crate) fn release(&self) -> Option<&Available> {
        self.found.as_deref().filter(|found| found.changes())
    }

    /// The offered items taken, of those the release offers.
    fn taken(&self) -> Vec<String> {
        let offered = self.found.as_ref().map(|f| f.offered.as_slice());
        self.accepted
            .iter()
            .filter(|id| offered.is_some_and(|o| o.iter().any(|item| &&item.id == id)))
            .cloned()
            .collect()
    }

    /// What a download would bring, in bytes: the release's changes and the items taken.
    fn bytes(&self) -> u64 {
        self.found
            .as_ref()
            .map_or(0, |found| found.bytes_with(&self.taken()))
    }
}

/// The updates' page.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdatesView {
    pub title: String,
    pub headline: String,
    pub text: String,
    /// The text says what went wrong.
    pub problem: bool,
    /// A download's progress, from 0 to 1, while it runs.
    pub progress: Option<f32>,
    /// What a release brings: its firmware, the card's files, the items offered.
    pub rows: Vec<UpdateRow>,
    pub actions: Vec<Action>,
}

/// A line of what a release brings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateRow {
    pub label: String,
    pub value: String,
    /// An item offered: taken or not; its touch ([`Command::ToggleOffer`]) changes it. `None`:
    /// a line to read.
    pub ticked: Option<bool>,
    pub command: Option<Command>,
}

/// The screen a board shows while it writes `release`'s firmware over its own (#58), in the
/// language of the preferences' `language` code (English for a code the device does not have):
/// the updates' page with its headline, not to be switched off, and an empty progress bar, which
/// the board fills as it writes. `progress` is the bar's (0 to 1): the board draws it empty and
/// full, and copies from the full one as it goes.
pub fn installing_view(language: &str, release: &str, progress: f32) -> View {
    let lang = Language::from_code(language).unwrap_or_default();
    View::Updates(UpdatesView {
        title: text::updates(lang),
        headline: text::updates_installing(lang, release),
        text: text::updates_text_writing(lang),
        problem: false,
        progress: Some(progress.clamp(0.0, 1.0)),
        rows: Vec::new(),
        actions: Vec::new(),
    })
}

/// A size in megabytes, as the installer writes it: two decimals under one, one above.
pub(crate) fn size(lang: Language, bytes: u64) -> String {
    let megabytes = bytes as f64 / 1e6;
    text::megabytes(lang, megabytes, if bytes < 1_000_000 { 2 } else { 1 })
}

/// The settings list's line: the firmware's version, and where its updates stand.
pub(crate) fn summary(lang: Language, updates: &Updates) -> String {
    let version = updates.version.as_str();
    match &updates.state {
        State::Idle => text::updates_not_checked(lang, version),
        State::Checking => text::updates_checking(lang, version),
        State::UpToDate { .. } => text::updates_up_to_date(lang, version),
        State::Available(found) if found.changes() => {
            text::updates_available(lang, &found.release.to_string())
        }
        State::Available(_) => text::updates_up_to_date(lang, version),
        State::Downloading { done, total, .. } => {
            text::updates_downloading(lang, &percent(lang, *done, *total))
        }
        State::Ready { firmware: true } | State::Installing => {
            let release = updates.found.as_ref().map(|f| f.release.to_string());
            text::updates_ready(lang, release.as_deref().unwrap_or(version))
        }
        State::Ready { firmware: false } => text::updates_ready_files(lang),
        State::Failed(_) => text::updates_failed(lang, version),
    }
}

/// "45 %", as the language writes it.
fn percent(lang: Language, done: u64, total: u64) -> String {
    let share = (done.saturating_mul(100) / total.max(1)).min(100);
    text::percent(lang, share as f32)
}

/// What a failure says.
fn failed(lang: Language, failure: &Failure) -> String {
    match failure {
        Failure::Server(status) => text::update_failed_server(lang, *status),
        Failure::Space { needed, free } => {
            text::update_failed_space(lang, &size(lang, *needed), &size(lang, *free))
        }
        Failure::File(path) => text::update_failed_file(lang, file_name(path)),
        other => lang.text(other.id()),
    }
}

/// A path's file name.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// What a release brings, a line each: its firmware, the card's files by item, the files that
/// go, the items offered (to tick).
fn rows(lang: Language, updates: &Updates) -> Vec<UpdateRow> {
    let Some(found) = &updates.found else {
        return Vec::new();
    };
    let line = |label: String, value: String| UpdateRow {
        label,
        value,
        ticked: None,
        command: None,
    };
    let mut rows = Vec::new();
    if let Some(firmware) = &found.firmware {
        rows.push(line(
            text::updates_firmware_row(lang, &firmware.version.to_string()),
            size(lang, firmware.size),
        ));
    }
    // The card's files, by item, in the release's order.
    let mut items: Vec<(&str, Vec<&femtochess_update::NewFile>)> = Vec::new();
    for file in &found.files {
        match items.iter_mut().find(|(item, _)| *item == file.item) {
            Some((_, files)) => files.push(file),
            None => items.push((&file.item, vec![file])),
        }
    }
    for (item, files) in items {
        let bytes = files.iter().map(|f| f.size).fold(0, u64::saturating_add);
        let what = match files.as_slice() {
            [one] => file_name(&one.path).to_string(),
            many => text::updates_files(lang, many.len()),
        };
        rows.push(line(
            item.to_string(),
            format!("{what} · {}", size(lang, bytes)),
        ));
    }
    if found.removed > 0 {
        rows.push(line(
            text::updates_withdrawn(lang),
            text::updates_removed(lang, found.removed),
        ));
    }
    for (at, offer) in found.offered.iter().enumerate() {
        let detail = if offer.detail.is_empty() {
            size(lang, offer.size)
        } else {
            format!("{} · {}", size(lang, offer.size), offer.detail)
        };
        rows.push(UpdateRow {
            label: offer.title.clone(),
            value: detail,
            ticked: Some(updates.accepted.contains(&offer.id)),
            command: Some(Command::ToggleOffer(at)),
        });
    }
    rows
}

/// The page, as the updates stand.
fn page(lang: Language, updates: &Updates) -> UpdatesView {
    let version = updates.version.as_str();
    let check = Action::new(text::updates_check_now(lang), Command::CheckUpdates);
    let bytes = updates.bytes();
    let download = Action::new(
        text::updates_download(lang, &size(lang, bytes)),
        Command::DownloadUpdate,
    );
    // The release under way; the firmware that runs, when it was not found by this board.
    let release = updates
        .found
        .as_ref()
        .map_or_else(|| version.to_string(), |found| found.release.to_string());
    let mut view = UpdatesView {
        title: text::updates(lang),
        headline: text::updates_firmware(lang, version),
        text: String::new(),
        problem: false,
        progress: None,
        // The chosen items remain visible (read only) during the transfer.
        rows: match updates.state {
            State::Available(_) | State::Failed(_) | State::Downloading { .. } => {
                rows(lang, updates)
            }
            _ => Vec::new(),
        },
        actions: Vec::new(),
    };
    match &updates.state {
        State::Idle => {
            view.text = text::updates_text_not_checked(lang);
            view.actions = vec![check];
        }
        State::Checking => {
            view.text = text::updates_text_checking(lang);
        }
        State::UpToDate { version: release } => {
            view.text = text::updates_text_up_to_date(lang, &release.to_string());
            view.actions = vec![check];
        }
        State::Available(found) if found.changes() => {
            view.headline = text::updates_release(lang, &found.release.to_string());
            view.text = text::updates_text_available(lang, version);
            view.actions = vec![download, check];
        }
        // Items offered, nothing else: a download once one is taken.
        State::Available(found) => {
            view.text = text::updates_text_offered(lang, &found.release.to_string());
            view.actions = if bytes > 0 {
                vec![download, check]
            } else {
                vec![check]
            };
        }
        State::Downloading { done, total, file } => {
            view.headline = text::updates_downloading_release(lang, &release);
            view.text = text::updates_progress(lang, &size(lang, *done), &size(lang, *total));
            if !file.is_empty() {
                view.text.push_str(" · ");
                view.text.push_str(file_name(file));
            }
            view.progress = Some(((*done as f64) / (*total).max(1) as f64).min(1.0) as f32);
            view.actions = vec![Action::new(text::cancel(lang), Command::CancelUpdate)];
        }
        State::Ready { firmware: true } => {
            view.headline = text::updates_ready_headline(lang, &release);
            view.text = text::updates_text_ready(lang);
            view.actions = vec![Action::new(
                text::updates_restart_to_install(lang),
                Command::RestartToUpdate,
            )];
        }
        State::Ready { firmware: false } => {
            view.headline = text::updates_ready_files_headline(lang);
            view.text = text::updates_text_ready_files(lang);
            view.actions = vec![Action::new(
                text::updates_restart_to_use(lang),
                Command::RestartToUpdate,
            )];
        }
        State::Installing => {
            view.headline = text::updates_installing(lang, &release);
            view.text = text::updates_text_installing(lang);
        }
        State::Failed(failure) => {
            view.text = failed(lang, failure);
            view.problem = true;
            // A download that failed is tried again; else the check.
            view.actions = if updates.release().is_some() || !updates.taken().is_empty() {
                vec![
                    Action::new(text::try_again(lang), Command::DownloadUpdate),
                    check,
                ]
            } else {
                vec![Action::new(text::try_again(lang), Command::CheckUpdates)]
            };
        }
    }
    view
}

impl Ui {
    pub(crate) fn on_battery(
        &mut self,
        battery: femtochess_platform::battery::Battery,
        now: Duration,
    ) -> crate::Applied {
        // Time spent on USB must not cause shutdown as soon as the cable is removed.
        if self.battery.discharge().is_none() && battery.discharge().is_some() {
            self.activity(now);
        }
        let allowed = self.download_power_available();
        self.battery = battery;
        if self.download_power_available() != allowed {
            self.updates.revision = self.updates.revision.wrapping_add(1);
        }
        crate::Applied::default()
    }

    pub fn update_power_available(&self) -> bool {
        // Loaded voltage cannot establish a 30% reserve for a flash write.
        self.battery != femtochess_platform::battery::Battery::Unavailable
            && self.battery.discharge().is_none()
    }

    fn download_power_available(&self) -> bool {
        use femtochess_platform::battery::Level;
        self.update_power_available()
            || (self.new_firmware().is_none()
                && !matches!(self.updates.state, State::Ready { firmware: true })
                && matches!(self.battery.discharge(), Some(Level::Medium | Level::Good)))
    }

    pub(crate) fn update_command(&mut self, command: UpdateCommand, touch: &mut Touch<'_>) {
        let (session, applied) = (&*touch.session, &mut touch.applied);
        match command {
            UpdateCommand::CheckUpdates => {
                if self.update_idle() && !self.game_in_progress(session) {
                    applied.update.push(Request::Check);
                }
            }
            UpdateCommand::ToggleOffer(at) => self.toggle_offer(at),
            UpdateCommand::DownloadUpdate => {
                applied.update.extend(self.download_update(session));
            }
            UpdateCommand::CancelUpdate => {
                if matches!(self.updates.state, State::Downloading { .. }) {
                    applied.update.push(Request::Cancel);
                }
            }
            UpdateCommand::RestartToUpdate => {
                if let State::Ready { firmware } = self.updates.state
                    && !self.game_in_progress(session)
                    && (!firmware || self.update_power_available())
                {
                    if firmware {
                        self.updates.state = State::Installing;
                        applied.install = true;
                    } else {
                        applied.power = Some(Power::Restart);
                        let notice = text::restarting(self.language());
                        self.notice = Some((notice, touch.now + NOTE_DURATION));
                    }
                }
            }
        }
    }

    pub fn update_summary(&self) -> String {
        summary(self.language(), &self.updates)
    }

    /// Identifies a choice shared by the touchscreen and paired browsers.
    /// Progress alone leaves the same download cancellable.
    pub fn update_revision(&self) -> u32 {
        self.updates.revision
    }

    /// Mark queued work immediately, before the worker reports its first event.
    pub(crate) fn update_requested(&mut self, request: &Request) {
        let state = match request {
            Request::Check | Request::Verify { .. } => State::Checking,
            Request::Download { .. } => State::Downloading {
                done: 0,
                total: self.updates.bytes(),
                file: String::new(),
            },
            Request::Cancel => return,
        };
        self.on_update(state, Duration::ZERO);
    }

    /// News from the updates' service. A release found says so on Home for a while.
    pub(crate) fn on_update(&mut self, state: State, now: Duration) {
        if !matches!(
            (&self.updates.state, &state),
            (State::Downloading { .. }, State::Downloading { .. })
        ) {
            self.updates.revision = self.updates.revision.wrapping_add(1);
        }
        // Only a failed download can be retried against the previous plan.
        if matches!(self.updates.state, State::Checking) && matches!(state, State::Failed(_)) {
            self.updates.found = None;
            self.updates.accepted.clear();
        }
        if let State::Available(found) = &state {
            let news = found.changes()
                && self
                    .updates
                    .release()
                    .is_none_or(|old| old.release != found.release);
            if news {
                let release = found.release.to_string();
                self.notice = Some((text::updates_notice(self.language(), &release), now + NEWS));
            }
            let offered = &found.offered;
            self.updates
                .accepted
                .retain(|id| offered.iter().any(|o| &o.id == id));
            self.updates.found = Some(found.clone());
        }
        if let State::UpToDate { .. } = state {
            self.updates.found = None;
            self.updates.accepted.clear();
        }
        self.updates.state = state;
    }

    /// The firmware of the release found: what is installed, once it is downloaded.
    pub fn new_firmware(&self) -> Option<&NewFirmware> {
        self.updates.release()?.firmware.as_ref()
    }

    /// Where the updates stand.
    pub fn update_state(&self) -> &State {
        &self.updates.state
    }

    /// Says on Home that the firmware was updated, to `version`.
    pub(crate) fn updated(&mut self, version: &str, now: Duration) {
        self.notice = Some((text::updates_updated(self.language(), version), now + NEWS));
    }

    /// Says on Home, and on the updates' page, that the new firmware could not be installed: the
    /// board refused its image before writing it, or went back to the firmware before it.
    pub(crate) fn install_failed(&mut self, now: Duration) {
        let failure = Failure::Install;
        self.notice = Some((failed(self.language(), &failure), now + NEWS));
        self.on_update(State::Failed(failure), now);
    }

    /// Takes the item offered at `at`, or leaves it, before the download.
    pub(crate) fn toggle_offer(&mut self, at: usize) {
        if !matches!(self.updates.state, State::Available(_) | State::Failed(_)) {
            return;
        }
        let Some(offer) = self.updates.found.as_ref().and_then(|f| f.offered.get(at)) else {
            return;
        };
        self.updates.revision = self.updates.revision.wrapping_add(1);
        let id = offer.id.clone();
        match self.updates.accepted.iter().position(|taken| *taken == id) {
            Some(i) => {
                self.updates.accepted.remove(i);
            }
            None => self.updates.accepted.push(id),
        }
    }

    /// The download of what the release brings, with the items taken: when it brings something
    /// (or an item is taken), with a card to put it on, and never during a game.
    pub(crate) fn download_update(&self, session: &Session) -> Option<Request> {
        let found = self.updates.found.as_ref()?;
        let waiting = matches!(self.updates.state, State::Available(_) | State::Failed(_));
        let something = found.changes() || !self.updates.taken().is_empty();
        let allowed = self.missing(Part::Card).is_none() && !self.game_in_progress(session);
        (waiting && something && allowed && self.download_power_available()).then(|| {
            Request::Download {
                accepted: self.updates.taken(),
            }
        })
    }

    /// Whether the updates' service may be asked to check: nothing under way (a check, a
    /// download, an install waiting for its restart).
    pub fn update_idle(&self) -> bool {
        matches!(
            self.updates.state,
            State::Idle | State::UpToDate { .. } | State::Available(_) | State::Failed(_)
        )
    }

    /// Home's Settings tile's line while a release is there to download or to install.
    pub(crate) fn update_tile(&self) -> Option<String> {
        let release = self.updates.release()?;
        let waiting = matches!(
            self.updates.state,
            State::Available(_)
                | State::Downloading { .. }
                | State::Ready { .. }
                | State::Failed(_)
        );
        waiting.then(|| text::updates_available(self.language(), &release.release.to_string()))
    }

    /// The updates' page.
    pub(crate) fn updates_view(&self, session: &Session) -> UpdatesView {
        self.updates_view_in(session, self.language())
    }

    /// Share the device's choices and explanations without changing its language.
    pub fn updates_view_in(&self, session: &Session, lang: Language) -> UpdatesView {
        let mut view = page(lang, &self.updates);
        // What the device or the moment does not allow: said in place of the buttons.
        let no_wifi = crate::device::missing(lang, &self.capabilities, Part::Wifi);
        let no_card = crate::device::missing(lang, &self.capabilities, Part::Card);
        let after_the_game = self
            .game_in_progress(session)
            .then(|| text::updates_after_the_game(lang));
        let blocked = |action: &Action| match action.command {
            Command::DownloadUpdate if !self.download_power_available() => {
                Some(femtochess_i18n::message!(lang, "battery-need-power"))
            }
            Command::RestartToUpdate
                if matches!(self.updates.state, State::Ready { firmware: true })
                    && !self.update_power_available() =>
            {
                Some(femtochess_i18n::message!(lang, "battery-need-power"))
            }
            Command::CheckUpdates => no_wifi.clone().or_else(|| after_the_game.clone()),
            Command::DownloadUpdate => no_wifi
                .clone()
                .or_else(|| no_card.clone())
                .or_else(|| after_the_game.clone()),
            Command::RestartToUpdate => after_the_game.clone(),
            _ => None,
        };
        if let Some(why) = view.actions.iter().find_map(blocked) {
            view.text = why;
            view.problem = false;
            view.actions.retain(|a| blocked(a).is_none());
        }
        view
    }
}

#[cfg(test)]
mod tests;
