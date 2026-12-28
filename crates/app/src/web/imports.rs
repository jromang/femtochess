//! Only the download thread opens the temporary files. The main loop receives bounded
//! progress reports and applies catalogue changes at most one set at a time.
use super::{App, Outcome, Reply, WebError};
use femtochess_platform::ThreadClass;
use femtochess_ui_model::{Action, Command, UpdateRow, UpdatesView, View};
use femtochess_web::{
    api::RomImport,
    library::imports::{self, Event},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError, TrySendError},
};

#[derive(Default)]
pub(super) struct Imports {
    pub(super) status: RomImport,
    job: Option<Job>,
    shown: bool,
    installed: Vec<&'static str>,
}

struct Job {
    stop: Arc<AtomicBool>,
    events: Receiver<Event>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Imports {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub(super) fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Release);
        }
    }
}

impl App {
    pub(crate) fn importing_roms(&self) -> bool {
        self.web.imports.busy()
    }

    pub(super) fn cancel_import(&self) -> Reply {
        self.web.imports.stop();
        Reply::Done
    }

    pub(super) fn import_roms(&mut self, url: String) -> Outcome {
        self.may_change_card()?;
        if self.web.imports.busy() {
            return Err(WebError::BoardBusy);
        }
        imports::check_link(&url)?;
        let http = self.services.http().ok_or(WebError::NotAvailable)?;
        let card = self.records.files().clone();
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let (send, events) = mpsc::sync_channel(4);
        let work = move || {
            let report = |event| {
                let sent = match event {
                    Event::Progress(_) => {
                        matches!(send.try_send(event), Ok(()) | Err(TrySendError::Full(_)))
                    }
                    Event::Installed(_) => send.send(event).is_ok(),
                };
                if !sent {
                    cancelled.store(true, Ordering::Release);
                }
            };
            let result = imports::download(http.as_ref(), &url, &card, &cancelled, report);
            let final_status = match result {
                Ok(result) => result,
                Err(_) if cancelled.load(Ordering::Acquire) => RomImport::Cancelled,
                Err(error) => RomImport::Failed(error),
            };
            if send.send(Event::Progress(final_status)).is_err() {
                log::debug!("ROM import ended after the application closed");
            }
        };
        self.threads
            .spawn(ThreadClass::Update, Box::new(work))
            .map_err(|error| {
                log::warn!("ROM download thread: {error}");
                WebError::BoardBusy
            })?;
        self.web.imports = Imports {
            job: Some(Job { stop, events }),
            shown: true,
            status: RomImport::Downloading(0),
            installed: Vec::new(),
        };
        Ok(Reply::Done)
    }

    pub(super) fn poll_imports(&mut self) {
        let Some(job) = &self.web.imports.job else {
            return;
        };
        if self.may_change_card().is_err() || self.has_board().is_err() {
            self.web.imports.stop();
            self.web.imports.shown = false;
        }
        let status = match job.events.try_recv() {
            Ok(Event::Progress(status)) => status,
            Ok(Event::Installed(set)) => {
                self.web.imports.installed.push(set);
                self.rom_installed(set);
                return;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => RomImport::Failed(WebError::TransferFailed),
        };
        if matches!(
            status,
            RomImport::Finished { .. } | RomImport::Failed(_) | RomImport::Cancelled
        ) {
            self.web.imports.job = None;
        }
        self.web.imports.status = status;
    }

    pub(crate) fn import_command(&mut self, command: Command) -> bool {
        if !self.web.imports.shown {
            return false;
        }
        match command {
            Command::CancelUpdate => self.web.imports.stop(),
            Command::CloseSettings => self.web.imports.shown = false,
            _ => return false,
        }
        true
    }

    pub(crate) fn import_view(&self) -> Option<View> {
        let imports = &self.web.imports;
        if !imports.shown {
            return None;
        }
        let lang = self.ui.language();
        let mut progress = None;
        let (key, detail) = match &imports.status {
            RomImport::Idle => return None,
            RomImport::Downloading(bytes) => ("rom-fetch", format!("{} KiB", bytes / 1024)),
            RomImport::Scanning { entries, chips } => {
                ("boot-roms", format!("{entries} · {chips} ROM"))
            }
            RomImport::Installing { done, total } => {
                progress = Some(*done as f32 / (*total).max(1) as f32);
                ("rom-install", format!("{done} / {total}"))
            }
            RomImport::Cancelled => ("rom-cancelled", String::new()),
            RomImport::Failed(error) => (
                match error {
                    WebError::CardFailed => "update-failed-card",
                    WebError::InvalidRom => "rom-invalid",
                    WebError::FileTooLarge => "rom-large",
                    _ => "rom-failed",
                },
                String::new(),
            ),
            RomImport::Finished {
                installed,
                existing,
            } => (
                "rom-finished",
                format!(
                    "{} · {} {}",
                    installed.len(),
                    existing.len(),
                    lang.text("rom-existing")
                ),
            ),
        };
        let mut actions = Vec::new();
        if imports.busy() {
            actions.push(Action {
                label: lang.text("cancel"),
                command: Command::CancelUpdate,
            });
        }
        actions.push(Action {
            label: lang.text(if imports.busy() { "rom-hide" } else { "close" }),
            command: Command::CloseSettings,
        });
        let rows = imports
            .installed
            .iter()
            .rev()
            .take(4)
            .filter_map(|set| {
                let chip = femtochess_retro::rom::set_files(set).next()?;
                Some(UpdateRow {
                    label: chip.name.into(),
                    value: chip.set.into(),
                    ticked: None,
                    command: None,
                })
            })
            .collect();
        Some(View::Updates(UpdatesView {
            title: lang.text("rom-import"),
            headline: lang.text(key),
            text: detail,
            problem: matches!(imports.status, RomImport::Failed(_)),
            progress,
            rows,
            actions,
        }))
    }
}
