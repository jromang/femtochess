//! Exclusive access to a manual copy on the opponent's worker. A lost pointer or browser
//! cannot hold a key indefinitely. An old release cannot lift a later press.
use crate::{App, activity::Activity, roster::Role};
use femtochess_core::{commands::Mode, preferences::Opponent, session::Phase};
use femtochess_engines::panel::{Action, Display, Frame, Input, Response};
use femtochess_ui_model::{Command, PanelAction, PanelView, text};
use femtochess_web::api::{Answer, PanelDisplay, PanelInput, PanelState, WebError};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

#[cfg(test)]
mod tests;

const PAGE: usize = 6;
const TIMEOUT: Duration = Duration::from_secs(4);
const STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Controller {
    ticket: u32,
    open: Option<Open>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Local,
    Browser,
}

struct Press {
    source: Source,
    key: usize,
    since: Duration,
}

enum Screen {
    Starting,
    Failed,
    Ready(Frame),
}

#[derive(PartialEq, Eq)]
enum Page {
    Keys,
    Levels,
    Confirm,
}

struct Open {
    game: u64,
    screen: Screen,
    page: Page,
    offset: usize,
    held: Option<Press>,
    waiting: Option<Receiver<Response>>,
    queue: VecDeque<Input>,
    refresh: Duration,
}

impl Controller {
    pub(super) fn active(&self) -> bool {
        self.open.is_some()
    }

    fn input(&mut self, source: Source, input: PanelInput, now: Duration) -> Result<(), WebError> {
        let open = self.open.as_mut().ok_or(WebError::NotNow)?;
        let Screen::Ready(frame) = &open.screen else {
            return Err(WebError::BoardBusy);
        };
        if open.queue.len() >= 2 && input != PanelInput::Up {
            return Err(WebError::BoardBusy);
        }
        let event = match (input, &open.held) {
            (PanelInput::Down(key), None)
                if open.page == Page::Keys && usize::from(key) < frame.keys.len() =>
            {
                let key = usize::from(key);
                open.held = Some(Press {
                    source,
                    key,
                    since: now,
                });
                Input::Down(key)
            }
            (PanelInput::Up, Some(press)) if press.source == source => {
                if frame.keys.get(press.key) == Some(&"key-level") {
                    open.page = Page::Levels;
                    open.offset = 0;
                }
                open.held = None;
                Input::Up
            }
            (PanelInput::Level(n), None)
                if open.page == Page::Levels && (1..=frame.levels).contains(&n) =>
            {
                open.page = Page::Keys;
                open.offset = 0;
                Input::Level(n)
            }
            (PanelInput::Reset, None) => {
                open.page = Page::Keys;
                open.offset = 0;
                Input::Reset
            }
            _ => return Err(WebError::BoardBusy),
        };
        if !matches!(event, Input::Down(_)) {
            self.ticket = self.ticket.wrapping_add(1);
        }
        open.queue.push_back(event);
        Ok(())
    }
}

impl Open {
    fn receive(&mut self) {
        let Some(receiver) = &self.waiting else {
            return;
        };
        self.screen = match receiver.try_recv() {
            Ok(Ok(frame)) => Screen::Ready(frame),
            Ok(Err(error)) => {
                log::warn!("manual panel: {error}");
                Screen::Failed
            }
            Err(TryRecvError::Disconnected) => {
                log::warn!("manual panel worker stopped");
                Screen::Failed
            }
            Err(TryRecvError::Empty) => return,
        };
        self.waiting = None;
    }

    fn local(&mut self, action: PanelAction) -> Option<PanelInput> {
        let Screen::Ready(frame) = &self.screen else {
            return None;
        };
        if self.held.is_some() {
            return (action == PanelAction::Up).then_some(PanelInput::Up);
        }
        match action {
            PanelAction::Down(i) if i < PAGE && self.page != Page::Confirm => {
                let key = self.offset + i;
                if self.page == Page::Levels {
                    Some(PanelInput::Level((key + 1) as u8))
                } else {
                    Some(PanelInput::Down(key as u8))
                }
            }
            PanelAction::More => {
                if self.page == Page::Confirm {
                    self.page = Page::Keys;
                    self.offset = 0;
                } else {
                    let count = if self.page == Page::Keys {
                        frame.keys.len()
                    } else {
                        usize::from(frame.levels)
                    };
                    self.offset += PAGE;
                    if self.offset >= count {
                        self.offset = 0;
                    }
                }
                None
            }
            PanelAction::Reset if self.page == Page::Confirm => Some(PanelInput::Reset),
            PanelAction::Reset => {
                self.page = Page::Confirm;
                None
            }
            _ => None,
        }
    }
}

impl App {
    fn manual_game(&self) -> bool {
        let spec = self.roster.spec();
        spec.kind == Opponent::Vintage
            && femtochess_retro::panel::supported(&spec.vintage)
            && !self.session.browser_opponent()
            && matches!(self.session.mode(), Mode::Normal | Mode::Brain)
            && self.session.phase() == Phase::HumanToMove
            && matches!(
                self.activity(),
                Activity::Playing | Activity::Begun | Activity::Idle | Activity::Paused
            )
            && self.session.interrupted_offer().is_none()
            && self.ui.puzzle().is_none()
            && self.ui.opening_line().is_none()
            && self.roster.current(Role::Opponent).is_some()
    }

    pub(super) fn can_open_panel(&self) -> bool {
        !self.importing_roms() && self.session.can_switch_sides() && self.manual_game()
    }

    pub(super) fn open_panel(&mut self) -> Result<(), WebError> {
        if !self.can_open_panel() {
            return Err(WebError::NotNow);
        }
        self.command(Command::CloseMore);
        let now = self.now();
        let effects = self.session.suspend(now);
        self.run(effects);
        let Some(worker) = self.roster.current(Role::Opponent) else {
            let effects = self.session.resume(now);
            self.run(effects);
            return Err(WebError::NotNow);
        };
        let position = Box::new(self.session.game().current().clone());
        let waiting = Some(worker.panel(Action::Open(position)));
        self.panel.ticket = self.panel.ticket.wrapping_add(1);
        self.panel.open = Some(Open {
            game: self.session.game_id(),
            screen: Screen::Starting,
            page: Page::Keys,
            offset: 0,
            held: None,
            waiting,
            queue: VecDeque::new(),
            refresh: now + STEP,
        });
        Ok(())
    }

    fn close_panel(&mut self) {
        let Some(open) = self.panel.open.take() else {
            return;
        };
        if let Some(worker) = self.roster.current(Role::Opponent) {
            drop(worker.panel(Action::Close));
        }
        if open.game == self.session.game_id() && self.session.suspended() {
            self.session.require_position_on_resume();
            let effects = self.session.resume(self.now());
            self.run(effects);
        }
    }

    pub(super) fn web_panel(&mut self, ticket: u32, input: PanelInput) -> femtochess_web::Outcome {
        if ticket != self.panel.ticket || !self.panel.active() {
            return Err(WebError::StaleGame);
        }
        if input == PanelInput::Close {
            if self.panel.open.as_ref().is_some_and(|o| o.held.is_some()) {
                return Err(WebError::BoardBusy);
            }
            self.close_panel();
            return Ok(Answer::Panel(None).into());
        }
        self.panel.input(Source::Browser, input, self.now())?;
        Ok(Answer::Panel(self.panel_state()).into())
    }

    pub(super) fn panel_command(&mut self, command: Command) -> bool {
        match command {
            Command::OpenPanel => {
                if let Err(reason) = self.open_panel() {
                    log::debug!("panel unavailable: {reason:?}");
                }
            }
            Command::Panel(PanelAction::Close) => self.close_panel(),
            Command::Panel(action) => {
                if let Some(input) = self.panel.open.as_mut().and_then(|open| open.local(action))
                    && let Err(reason) = self.panel.input(Source::Local, input, self.now())
                {
                    log::debug!("manual key refused: {reason:?}");
                }
            }
            _ => return self.panel.active(),
        }
        true
    }

    pub(super) fn panel_tick(&mut self) {
        let Some(open) = &self.panel.open else { return };
        if !self.manual_game() || open.game != self.session.game_id() || !self.session.suspended() {
            self.close_panel();
            return;
        }
        let now = self.now();
        if let Some(press) = &open.held
            && now.saturating_sub(press.since) >= TIMEOUT
            && let Err(error) = self.panel.input(press.source, PanelInput::Up, now)
        {
            log::warn!("panel release: {error:?}");
            self.close_panel();
            return;
        }
        let Some(open) = &mut self.panel.open else {
            return;
        };
        open.receive();
        if open.waiting.is_some() || !matches!(open.screen, Screen::Ready(_)) {
            return;
        }
        let input = match open.queue.pop_front() {
            Some(input) => input,
            None if now >= open.refresh => Input::Refresh,
            None => return,
        };
        if let Some(worker) = self.roster.current(Role::Opponent) {
            open.waiting = Some(worker.panel(Action::Input(input)));
            open.refresh = now + STEP;
        }
    }

    pub(super) fn panel_state(&self) -> Option<PanelState> {
        let open = self.panel.open.as_ref()?;
        let mut state = PanelState {
            ticket: self.panel.ticket,
            display: PanelDisplay::Starting,
            keys: Vec::new(),
            levels: None,
            held: open.held.as_ref().map(|p| p.key),
            speed: text::vintage_speed(self.ui.language(), self.ui.preferences().vintage_speed),
        };
        state.display = match &open.screen {
            Screen::Starting => PanelDisplay::Starting,
            Screen::Failed => PanelDisplay::Failed,
            Screen::Ready(frame) => {
                state.keys = frame
                    .keys
                    .iter()
                    .map(|id| self.ui.language().text(id))
                    .collect();
                state.levels = (open.page == Page::Levels).then_some(frame.levels);
                match &frame.display {
                    Display::Digits(d) => PanelDisplay::Digits(*d),
                    Display::Lines(lines) => PanelDisplay::Lines(lines.clone()),
                }
            }
        };
        Some(state)
    }

    pub(super) fn panel_view(&self) -> Option<PanelView> {
        let open = self.panel.open.as_ref()?;
        let lang = self.ui.language();
        let confirm = open.page == Page::Confirm;
        let mut status = if confirm {
            "panel-confirm"
        } else if open
            .held
            .as_ref()
            .is_some_and(|p| p.source == Source::Browser)
        {
            "panel-web"
        } else {
            "panel-local"
        };
        let mut keys = Vec::new();
        let display = match &open.screen {
            Screen::Starting => {
                status = "panel-starting";
                None
            }
            Screen::Failed => {
                status = "panel-failed";
                None
            }
            Screen::Ready(frame) => {
                keys = match open.page {
                    Page::Keys => frame
                        .keys
                        .iter()
                        .skip(open.offset)
                        .take(PAGE)
                        .map(|id| lang.text(id))
                        .collect(),
                    Page::Levels => (1..=frame.levels)
                        .skip(open.offset)
                        .take(PAGE)
                        .map(|n| n.to_string())
                        .collect(),
                    Page::Confirm => Vec::new(),
                };
                Some(frame.display.clone())
            }
        };
        Some(PanelView {
            title: self.opponent().into(),
            speed: text::vintage_speed(lang, self.ui.preferences().vintage_speed),
            display,
            keys,
            held: open
                .held
                .as_ref()
                .and_then(|p| p.key.checked_sub(open.offset)),
            status: lang.text(status),
            more: lang.text(if confirm { "cancel" } else { "panel-more" }),
            reset: lang.text(if confirm { "panel-yes" } else { "panel-reset" }),
            close: lang.text("panel-guided"),
        })
    }
}
