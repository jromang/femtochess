//! The updates from a browser: the touchscreen's own plan. Only the device confirms a restart.

use femtochess_ui_model::{Command, Language, UpdateState, UpdatesView};
use femtochess_web::Outcome;
use femtochess_web::api::{self, Offer, Reply, WebError};

use crate::App;

/// The lines of a page: the answer stays small even for a release with many optional items.
const PAGE: usize = 12;

fn item(entry: &femtochess_update::service::Installed) -> api::Installed {
    use femtochess_update::service::Verification as V;
    api::Installed {
        id: entry.id.clone(),
        title: entry.title.clone(),
        size: entry.size,
        status: match entry.status {
            V::Unchecked => api::Verification::Unchecked,
            V::Matches => api::Verification::Matches,
            V::Repair => api::Verification::Repair,
            V::Unreadable => api::Verification::Unreadable,
        },
    }
}

impl App {
    fn may_choose_offers(&self) -> bool {
        self.updates_enabled() && self.ui.update_idle() && !self.ui.game_in_progress(&self.session)
    }

    fn may_open_updates(&self) -> bool {
        !self.ui.game_in_progress(&self.session)
            && !matches!(self.ui.update_state(), UpdateState::Installing)
    }

    fn updates_view(&self, language: Language) -> UpdatesView {
        self.ui.updates_view_in(&self.session, language)
    }

    pub(super) fn web_updates(
        &self,
        page: usize,
        language: &str,
    ) -> Result<api::Updates, WebError> {
        let language = Language::from_code(language).unwrap_or_else(|| self.ui.language());
        let view = self.updates_view(language);
        let installed = self.installed_items()?;
        let count = view.rows.len().max(installed.len());
        let page = page.min(count.saturating_sub(1) / PAGE);
        let enabled = self.updates_enabled();
        let label = |command| {
            let mut actions = view.actions.iter().filter(|_| enabled);
            let action = actions.find(|action| action.command == command)?;
            Some(action.label.clone())
        };
        let state = self.ui.update_state();
        Ok(api::Updates {
            revision: self.ui.update_revision(),
            version: self.version().to_owned(),
            enabled,
            checking: matches!(state, UpdateState::Checking),
            ready: matches!(state, UpdateState::Ready { .. }),
            page,
            pages: count.div_ceil(PAGE),
            installed: installed
                .iter()
                .skip(page * PAGE)
                .take(PAGE)
                .map(item)
                .collect(),
            choose: self.may_choose_offers(),
            open: self.may_open_updates(),
            check: label(Command::CheckUpdates),
            download: label(Command::DownloadUpdate),
            cancel: label(Command::CancelUpdate),
            rows: view
                .rows
                .into_iter()
                .skip(page * PAGE)
                .take(PAGE)
                .map(|row| Offer {
                    label: row.label,
                    value: row.value,
                    offer: match row.command {
                        Some(Command::ToggleOffer(offer)) => Some(offer),
                        _ => None,
                    },
                    selected: row.ticked,
                })
                .collect(),
            headline: view.headline,
            text: view.text,
            problem: view.problem,
            progress: view.progress,
        })
    }

    /// A recheck or a choice on another screen changes what even the same line means.
    fn is_same_update(&self, revision: u32) -> Result<(), WebError> {
        if revision == self.ui.update_revision() {
            Ok(())
        } else {
            Err(WebError::StaleUpdate)
        }
    }

    fn installed_items(
        &self,
    ) -> Result<std::sync::Arc<[femtochess_update::service::Installed]>, WebError> {
        self.updates
            .service()
            .map(femtochess_update::Service::installed)
            .transpose()
            .map(Option::unwrap_or_default)
            .map_err(|error| {
                log::debug!("updates inventory busy: {error}");
                WebError::BoardBusy
            })
    }

    pub(super) fn verify_item(&mut self, revision: u32, id: String) -> Outcome {
        self.is_same_update(revision)?;
        if !self.may_choose_offers() {
            return Err(self.why_not_update());
        }
        if !self.installed_items()?.iter().any(|item| item.id == id) {
            return Err(WebError::NotOffered);
        }
        self.request_update(femtochess_update::Request::Verify { id });
        Ok(Reply::Done)
    }

    pub(super) fn open_updates(&self, revision: u32) -> Result<Command, WebError> {
        self.is_same_update(revision)?;
        if !self.may_open_updates() {
            return Err(self.why_not_update());
        }
        Ok(Command::OpenUpdates)
    }

    /// One of the page's buttons, if it is there now.
    pub(super) fn update(&self, revision: u32, command: Command) -> Result<Command, WebError> {
        self.is_same_update(revision)?;
        let view = self.updates_view(self.ui.language());
        let offered = view.actions.iter().any(|action| action.command == command);
        if !self.updates_enabled() || !offered {
            return Err(self.why_not_update());
        }
        Ok(command)
    }

    /// Ticks an offer or not: nothing to do when it already is so.
    pub(super) fn choose_offer(&mut self, revision: u32, offer: usize, selected: bool) -> Outcome {
        self.is_same_update(revision)?;
        if !self.may_choose_offers() {
            return Err(self.why_not_update());
        }
        let toggle = Command::ToggleOffer(offer);
        let view = self.updates_view(self.ui.language());
        let row = view.rows.iter().find(|row| row.command == Some(toggle));
        let ticked = row.and_then(|row| row.ticked).ok_or(WebError::NotOffered)?;
        if ticked != selected {
            self.command(toggle);
        }
        Ok(Reply::Done)
    }

    fn why_not_update(&self) -> WebError {
        if self.ui.game_in_progress(&self.session) {
            WebError::GameInProgress
        } else if !self.updates_enabled() {
            WebError::NotAvailable
        } else {
            WebError::StaleUpdate
        }
    }
}
