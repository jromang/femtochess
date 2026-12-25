//! Settings › Updates (#58): the firmware's version, what a release brings (a newer firmware, the
//! card's new files, items offered), its download and its install; their row in the settings,
//! and their news on Home.
//!
//! Nothing downloads or installs without the player's yes: Download, then Restart to install
//! (or, the card's files alone, Restart to use them). Never during a game.

use std::time::Duration;

use femtochess_core::session::{NOTE_DURATION, Session};
use femtochess_platform::Part;
use femtochess_update::{Available, Failure, Request, State};

use crate::command::UpdateCommand;
use crate::navigation::Touch;
use crate::{Action, Command, Language, Power, Ui, View, text};

/// How long the news of a release, or of an update done, stays on Home.
const NEWS: Duration = Duration::from_secs(10);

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

    /// The firmware's version, which the settings show.
    pub fn set_firmware_version(&mut self, version: impl Into<String>) {
        self.updates.version = version.into();
    }

    /// Identifies a choice shared by the touchscreen and paired browsers.
    /// Progress alone leaves the same download cancellable.
    pub fn update_revision(&self) -> u32 {
        self.updates.revision
    }

    /// Mark queued work immediately, before the worker reports its first event.
    pub fn update_requested(&mut self, request: &Request) {
        let state = match request {
            Request::Check => State::Checking,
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
    pub fn on_update(&mut self, state: State, now: Duration) {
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

    /// Where the updates stand.
    pub fn update_state(&self) -> &State {
        &self.updates.state
    }

    /// Says on Home that the firmware was updated, to `version`.
    pub fn updated(&mut self, version: &str, now: Duration) {
        self.notice = Some((text::updates_updated(self.language(), version), now + NEWS));
    }

    /// Says on Home, and on the updates' page, that the new firmware could not be installed: the
    /// board refused its image before writing it, or went back to the firmware before it.
    pub fn install_failed(&mut self, now: Duration) {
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
        (waiting && something && allowed).then(|| Request::Download {
            accepted: self.updates.taken(),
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
mod tests {
    use super::*;
    use crate::{Power, UpdateRequest, View, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::Settings;
    use femtochess_core::shakmaty::{Board, Square};
    use femtochess_platform::Capabilities;
    use femtochess_update::{NewFile, NewFirmware, Offer, Version};

    const EN: Language = Language::En;

    const T: Duration = Duration::ZERO;

    fn version(text: &str) -> Version {
        Version::parse(text).expect("a version")
    }

    /// Release 0.2.0: its firmware, Maia's new weights, two voices, a file withdrawn, the Dutch
    /// voices offered.
    fn release() -> Available {
        let file = |item: &str, path: &str, size| NewFile {
            item: item.into(),
            path: path.into(),
            size,
        };
        Available {
            release: version("0.2.0"),
            firmware: Some(NewFirmware {
                version: version("0.2.0"),
                size: 13_885_488,
            }),
            files: vec![
                file(
                    "Maia-3 5M",
                    "engines/maia3/maia3-5m-int8.safetensors",
                    5_363_496,
                ),
                file("English voices", "voices/en-al.opus", 812_000),
                file("English voices", "voices/en-al.json", 4_000),
            ],
            bytes: 13_885_488 + 5_363_496 + 812_000 + 4_000,
            removed: 1,
            offered: vec![Offer {
                id: "voice-nl".into(),
                title: "Dutch voices".into(),
                detail: "Christina, Dirk-Jan, Henri".into(),
                size: 2_400_000,
            }],
        }
    }

    fn ui() -> (Session, Ui) {
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        ui.set_firmware_version("0.1.0");
        (Session::new(Settings::default()), ui)
    }

    /// The settings list's last row: Updates.
    fn row(s: &Session, ui: &Ui) -> (String, String) {
        let View::Settings(list) = view(s, ui, "Maia", T) else {
            panic!("the settings")
        };
        let row = list.rows.last().expect("a row");
        assert_eq!(row.command, Command::OpenUpdates);
        (row.label.clone(), row.value.clone())
    }

    fn page(s: &Session, ui: &Ui) -> UpdatesView {
        match view(s, ui, "Maia", T) {
            View::Updates(page) => page,
            other => panic!("not the updates' page: {other:?}"),
        }
    }

    fn commands(actions: &[Action]) -> Vec<Command> {
        actions.iter().map(|a| a.command).collect()
    }

    /// The settings' last row: the firmware's version, and where its updates stand.
    #[test]
    fn the_row_says_the_version_and_where_the_updates_stand() {
        let (mut s, mut ui) = ui();
        ui.apply(&mut s, Command::OpenSettings, T);
        assert_eq!(
            row(&s, &ui),
            (text::updates(EN), text::updates_not_checked(EN, "0.1.0"))
        );
        for (state, value) in [
            (State::Checking, text::updates_checking(EN, "0.1.0")),
            (
                State::UpToDate {
                    version: version("0.1.0"),
                },
                text::updates_up_to_date(EN, "0.1.0"),
            ),
            (
                State::Available(Box::new(release())),
                text::updates_available(EN, "0.2.0"),
            ),
            (
                State::Downloading {
                    done: 9_000_000,
                    total: 20_000_000,
                    file: "voices/en-al.opus".into(),
                },
                text::updates_downloading(EN, &text::percent(EN, 45.0)),
            ),
            (
                State::Ready { firmware: true },
                text::updates_ready(EN, "0.2.0"),
            ),
            (
                State::Ready { firmware: false },
                text::updates_ready_files(EN),
            ),
            (
                State::Failed(Failure::Cut),
                text::updates_failed(EN, "0.1.0"),
            ),
        ] {
            ui.on_update(state, T);
            assert_eq!(row(&s, &ui).1, value);
        }
        // A release that only offers items: up to date.
        let mut offers = release();
        offers.firmware = None;
        offers.files.clear();
        offers.removed = 0;
        ui.on_update(State::Available(Box::new(offers)), T);
        assert_eq!(row(&s, &ui).1, text::updates_up_to_date(EN, "0.1.0"));
        // In French.
        ui.apply(&mut s, Command::SetLanguage(Language::Fr), T);
        ui.on_update(
            State::Downloading {
                done: 9_000_000,
                total: 20_000_000,
                file: String::new(),
            },
            T,
        );
        assert_eq!(
            row(&s, &ui).1,
            text::updates_downloading(Language::Fr, "45\u{a0}%")
        );
    }

    /// A release found: said on Home and under its Settings tile; its page lists what it brings,
    /// the offered items to tick; the download asked with them.
    #[test]
    fn a_release_from_its_news_to_its_download() {
        let (mut s, mut ui) = ui();
        ui.on_update(
            State::Available(Box::new(release())),
            Duration::from_secs(5),
        );
        assert_eq!(
            ui.notice(Duration::from_secs(14)),
            Some(text::updates_notice(EN, "0.2.0").as_str())
        );
        assert_eq!(ui.notice(Duration::from_secs(15)), None, "for a while");
        let View::Home(home) = view(&s, &ui, "Maia", T) else {
            panic!("Home")
        };
        assert_eq!(home.tiles[5].detail, text::updates_available(EN, "0.2.0"));
        // The same release again: no news.
        ui.on_update(
            State::Available(Box::new(release())),
            Duration::from_secs(20),
        );
        assert_eq!(ui.notice(Duration::from_secs(21)), None);

        ui.apply(&mut s, Command::OpenSettings, T);
        ui.apply(&mut s, Command::OpenUpdates, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.title, text::updates(EN));
        assert_eq!(shown.headline, text::updates_release(EN, "0.2.0"));
        assert_eq!(shown.text, text::updates_text_available(EN, "0.1.0"));
        let rows: Vec<(&str, &str, Option<bool>)> = shown
            .rows
            .iter()
            .map(|r| (r.label.as_str(), r.value.as_str(), r.ticked))
            .collect();
        let mb = |megabytes, places| text::megabytes(EN, megabytes, places);
        assert_eq!(
            rows,
            [
                (
                    text::updates_firmware_row(EN, "0.2.0").as_str(),
                    mb(13.9, 1).as_str(),
                    None
                ),
                (
                    "Maia-3 5M",
                    &format!("maia3-5m-int8.safetensors · {}", mb(5.4, 1)),
                    None
                ),
                (
                    "English voices",
                    &format!("{} · {}", text::updates_files(EN, 2), mb(0.82, 2)),
                    None
                ),
                (
                    &text::updates_withdrawn(EN),
                    &text::updates_removed(EN, 1),
                    None
                ),
                (
                    "Dutch voices",
                    &format!("{} · Christina, Dirk-Jan, Henri", mb(2.4, 1)),
                    Some(false)
                ),
            ]
        );
        assert_eq!(
            commands(&shown.actions),
            [Command::DownloadUpdate, Command::CheckUpdates]
        );
        let download = |megabytes| text::updates_download(EN, &mb(megabytes, 1));
        assert_eq!(shown.actions[0].label, download(20.1));
        // The Dutch voices taken: in the download, and its size.
        let tick = shown.rows[4].command.expect("its touch");
        ui.apply(&mut s, tick, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.rows[4].ticked, Some(true));
        assert_eq!(shown.actions[0].label, download(22.5));
        let applied = ui.apply(&mut s, Command::DownloadUpdate, T);
        assert_eq!(
            applied.update,
            [UpdateRequest::Download {
                accepted: vec!["voice-nl".into()]
            }]
        );
    }

    /// The download asked, with an item taken: its progress, its cancel; then the install, as the
    /// player says.
    #[test]
    fn a_download_then_its_install() {
        let (mut s, mut ui) = ui();
        ui.on_update(State::Available(Box::new(release())), T);
        let tick = Command::ToggleOffer(0);
        for command in [Command::OpenUpdates, tick, Command::DownloadUpdate] {
            ui.apply(&mut s, command, T);
        }
        let mb = |megabytes| text::megabytes(EN, megabytes, 1);
        // Under way: its progress, Cancel.
        ui.on_update(
            State::Downloading {
                done: 3_100_000,
                total: 22_464_984,
                file: "engines/maia3/maia3-5m-int8.safetensors".into(),
            },
            T,
        );
        let shown = page(&s, &ui);
        assert_eq!(
            shown.headline,
            text::updates_downloading_release(EN, "0.2.0")
        );
        let progress = text::updates_progress(EN, &mb(3.1), &mb(22.5));
        assert_eq!(
            shown.text,
            format!("{progress} · maia3-5m-int8.safetensors")
        );
        assert!(shown.progress.is_some_and(|p| (p - 0.138).abs() < 0.001));
        assert_eq!(commands(&shown.actions), [Command::CancelUpdate]);
        // Ticks wait for the end; a check too.
        ui.apply(&mut s, tick, T);
        assert_eq!(page(&s, &ui).rows[4].ticked, Some(true));
        assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
        let applied = ui.apply(&mut s, Command::CancelUpdate, T);
        assert_eq!(applied.update, [UpdateRequest::Cancel]);
        // Ready: the install, as the player says; then the board restarts.
        ui.on_update(State::Ready { firmware: true }, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.headline, text::updates_ready_headline(EN, "0.2.0"));
        assert!(shown.rows.is_empty());
        assert_eq!(commands(&shown.actions), [Command::RestartToUpdate]);
        let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
        assert!(applied.install && applied.power.is_none());
        let shown = page(&s, &ui);
        assert_eq!(shown.headline, text::updates_installing(EN, "0.2.0"));
        assert!(shown.actions.is_empty());
        assert!(!ui.update_idle());
    }

    /// The card's new files alone: Restart to use them, which restarts the board.
    #[test]
    fn the_cards_files_alone_are_used_after_a_restart() {
        let (mut s, mut ui) = ui();
        ui.apply(&mut s, Command::OpenSettings, T);
        ui.apply(&mut s, Command::OpenUpdates, T);
        ui.on_update(State::Ready { firmware: false }, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.headline, text::updates_ready_files_headline(EN));
        assert_eq!(commands(&shown.actions), [Command::RestartToUpdate]);
        let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
        assert_eq!(applied.power, Some(Power::Restart));
        assert!(!applied.install);
    }

    /// Not checked, checked, a failure: the version, the check, what went wrong and the way to
    /// try again; the sizes as the language writes them.
    #[test]
    fn checks_and_failures() {
        let (mut s, mut ui) = ui();
        ui.apply(&mut s, Command::OpenSettings, T);
        ui.apply(&mut s, Command::OpenUpdates, T);
        let shown = page(&s, &ui);
        assert_eq!(
            (shown.headline, shown.text),
            (
                text::updates_firmware(EN, "0.1.0"),
                text::updates_text_not_checked(EN)
            )
        );
        assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
        let applied = ui.apply(&mut s, Command::CheckUpdates, T);
        assert_eq!(applied.update, [UpdateRequest::Check]);
        ui.on_update(State::Checking, T);
        assert!(page(&s, &ui).actions.is_empty());
        ui.on_update(State::Failed(Failure::Offline), T);
        let shown = page(&s, &ui);
        assert!(shown.problem);
        assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
        assert_eq!(shown.actions[0].label, text::try_again(EN));
        ui.on_update(
            State::UpToDate {
                version: version("0.1.0"),
            },
            T,
        );
        assert_eq!(
            page(&s, &ui).text,
            text::updates_text_up_to_date(EN, "0.1.0")
        );
        // A download that failed: tried again.
        ui.on_update(State::Available(Box::new(release())), T);
        ui.on_update(
            State::Failed(Failure::Space {
                needed: 21_100_000,
                free: 900_000,
            }),
            T,
        );
        let shown = page(&s, &ui);
        assert_eq!(
            shown.text,
            text::update_failed_space(
                EN,
                &text::megabytes(EN, 21.1, 1),
                &text::megabytes(EN, 0.9, 2)
            )
        );
        assert_eq!(
            commands(&shown.actions),
            [Command::DownloadUpdate, Command::CheckUpdates]
        );
        assert_eq!(shown.actions[0].label, text::try_again(EN));
        assert_eq!(shown.rows.len(), 5, "what it was to bring");
        ui.on_update(State::Failed(Failure::File("voices/en-al.opus".into())), T);
        assert_eq!(
            page(&s, &ui).text,
            text::update_failed_file(EN, "en-al.opus")
        );
        ui.apply(&mut s, Command::SetLanguage(Language::De), T);
        ui.on_update(
            State::Failed(Failure::Space {
                needed: 21_100_000,
                free: 900_000,
            }),
            T,
        );
        assert_eq!(
            page(&s, &ui).text,
            text::update_failed_space(Language::De, "21,1\u{a0}MB", "0,90\u{a0}MB")
        );
    }

    /// Without Wi-Fi, no check (the row still says the version); without a card, no download;
    /// during a game, neither, nor an install.
    #[test]
    fn what_the_device_or_the_game_does_not_allow() {
        let (mut s, mut ui) = ui();
        let mut capabilities: Capabilities = crate::device::everything();
        capabilities.set(Part::Wifi, false);
        ui.set_capabilities(capabilities.clone());
        ui.apply(&mut s, Command::OpenSettings, T);
        assert_eq!(row(&s, &ui).1, text::updates_not_checked(EN, "0.1.0"));
        ui.apply(&mut s, Command::OpenUpdates, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.text, text::part_absent(EN, Part::Wifi));
        assert!(shown.actions.is_empty());
        assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
        // No card: the check, not the download.
        capabilities.set(Part::Wifi, true);
        capabilities.set(Part::Card, false);
        ui.set_capabilities(capabilities);
        ui.on_update(State::Available(Box::new(release())), T);
        let shown = page(&s, &ui);
        assert_eq!(shown.text, text::part_absent(EN, Part::Card));
        assert_eq!(commands(&shown.actions), [Command::CheckUpdates]);
        assert!(
            ui.apply(&mut s, Command::DownloadUpdate, T)
                .update
                .is_empty()
        );
        // A game in progress: nothing until it is over.
        ui.set_capabilities(crate::device::everything());
        let board = |b: &Board| codes_from_board(b, Orientation::WhiteBottom);
        s.on_board(&board(&Board::new()), T);
        let mut moved = Board::new();
        if let Some(pawn) = moved.remove_piece_at(Square::E2) {
            moved.set_piece_at(Square::E4, pawn);
        }
        s.on_board(&board(&moved), Duration::from_secs(1));
        assert!(ui.game_in_progress(&s));
        let shown = page(&s, &ui);
        assert_eq!(shown.text, text::updates_after_the_game(EN));
        assert!(shown.actions.is_empty());
        assert!(
            ui.apply(&mut s, Command::DownloadUpdate, T)
                .update
                .is_empty()
        );
        assert!(ui.apply(&mut s, Command::CheckUpdates, T).update.is_empty());
        ui.on_update(State::Ready { firmware: true }, T);
        let applied = ui.apply(&mut s, Command::RestartToUpdate, T);
        assert!(!applied.install);
        assert_eq!(*ui.update_state(), State::Ready { firmware: true });
    }

    /// After an update: said on Home, for a while.
    #[test]
    fn an_update_done_is_said_on_home() {
        let (s, mut ui) = ui();
        ui.updated("0.2.0", T);
        let View::Home(home) = view(&s, &ui, "Maia", Duration::from_secs(9)) else {
            panic!("Home")
        };
        assert_eq!(home.notice, text::updates_updated(EN, "0.2.0"));
        assert_eq!(home.tiles[5].detail, text::settings_detail(EN));
    }

    /// The board's own screen while it writes a new firmware: in the preferences' language,
    /// English for a code it does not have; its bar where the board says.
    #[test]
    fn the_install_screen_speaks_the_preferences_language() {
        let View::Updates(fr) = installing_view("fr", "0.2.0", 0.0) else {
            panic!("the updates' page")
        };
        assert_eq!(fr.headline, text::updates_installing(Language::Fr, "0.2.0"));
        assert_eq!(fr.text, text::updates_text_writing(Language::Fr));
        assert_eq!(fr.progress, Some(0.0));
        assert!(fr.actions.is_empty() && fr.rows.is_empty() && !fr.problem);
        let View::Updates(en) = installing_view("xx", "0.2.0", 2.0) else {
            panic!("the updates' page")
        };
        assert_eq!(en.headline, text::updates_installing(EN, "0.2.0"));
        assert_eq!(en.text, text::updates_text_writing(EN));
        assert_eq!(en.progress, Some(1.0));
    }

    /// A firmware the board did not install, or went back from: said on Home and on the page.
    #[test]
    fn a_failed_install_is_said_on_home_and_on_the_page() {
        let (mut s, mut ui) = ui();
        ui.install_failed(T);
        let View::Home(home) = view(&s, &ui, "Maia", Duration::from_secs(9)) else {
            panic!("Home")
        };
        assert_eq!(home.notice, failed(EN, &Failure::Install));
        ui.apply(&mut s, Command::OpenUpdates, T);
        let shown = page(&s, &ui);
        assert_eq!(shown.text, failed(EN, &Failure::Install));
        assert!(shown.problem);
    }
}
