//! The screens and the application: what happened is told to the first, which ask the second for what
//! is to be done of it.

use std::collections::VecDeque;
use std::time::Duration;

use femtochess_audio::voice;
use femtochess_core::session::Session;
use femtochess_ui_model::{BookNews, HostEffect, HostEvent, TreeNews, Ui};
use log::{info, warn};

use crate::{App, Leaving, VOICE_KEY, games, repertoires};

/// The screens as the start fills them, before there is an application to do what they ask.
pub(crate) struct Screens {
    pub(crate) ui: Ui,
    pub(crate) session: Session,
}

impl Screens {
    /// Tells the screens what the start found. Nothing plays yet: they ask for nothing.
    pub(crate) fn tell(&mut self, event: HostEvent) {
        let asked = self.ui.on(&mut self.session, event, Duration::ZERO);
        debug_assert!(asked.is_empty(), "nothing to do at the start: {asked:?}");
    }
}

/// Whether the screens changed the preferences.
pub(crate) fn changes_preferences(effects: &[HostEffect]) -> bool {
    effects
        .iter()
        .any(|effect| matches!(effect, HostEffect::Preferences))
}

impl App {
    /// Tells the screens what happened: what they ask for of it.
    pub(super) fn told(&mut self, event: HostEvent) -> Vec<HostEffect> {
        let now = self.now();
        self.ui.on(&mut self.session, event, now)
    }

    /// Tells the screens what happened, and does what they ask for.
    pub(crate) fn tell(&mut self, event: HostEvent) {
        let effects = self.told(event);
        self.carry_out(effects);
    }

    /// Does what the screens ask for, in their order; what they ask for of the card's answers comes
    /// next.
    pub(super) fn carry_out(&mut self, effects: Vec<HostEffect>) {
        let mut waiting = VecDeque::from(effects);
        while let Some(effect) = waiting.pop_front() {
            if let Some(answer) = self.carry_out_one(effect) {
                for effect in self.told(answer).into_iter().rev() {
                    waiting.push_front(effect);
                }
            }
        }
    }

    /// Does one thing: the card's answer, for a request to the card.
    fn carry_out_one(&mut self, effect: HostEffect) -> Option<HostEvent> {
        match effect {
            HostEffect::SelectPlayer(player) => self.pick_player(player),
            HostEffect::KeepWebAccess(access) => return Some(self.keep_web_access(access)),
            HostEffect::KeepSharing(choice) => {
                let player = self.ui.local_players()?.active;
                let key = crate::players::share_key(player);
                let saved = serde_json::to_string(&choice)
                    .map_err(std::io::Error::other)
                    .and_then(|value| self.records.remember(&key, &value));
                use femtochess_ui_model::ShareNews;
                return Some(HostEvent::Sharing(match saved {
                    Ok(()) => ShareNews::Preference(choice),
                    Err(error) => {
                        warn!("sharing preference: {error}");
                        ShareNews::NotSaved
                    }
                }));
            }
            HostEffect::VoiceRecorder => {
                if let Err(e) = self.records.ask_next_start(VOICE_KEY) {
                    warn!("the voice recorder not asked for: {e}");
                }
            }
            HostEffect::Power(power) => {
                let since = self.now();
                self.leaving = Some(Leaving { power, since });
            }
            // The time set by hand: the board's clock, and the screens at once.
            HostEffect::SetClock(seconds) => {
                match self.clocks.set(seconds) {
                    Ok(()) => info!("clock: set by hand"),
                    Err(e) => warn!("clock: the time set by hand not kept: {e}"),
                }
                self.show_time();
            }
            HostEffect::Preferences => self.preferences_changed(),
            HostEffect::Session(effect) => self.run(vec![effect]),
            HostEffect::Online(request) => self.online(request),
            HostEffect::Wifi(request) => {
                if let Some(wifi) = self.services.wifi().filter(|_| self.capabilities.wifi) {
                    wifi.send(request);
                }
            }
            HostEffect::Computers(request) => {
                let computers = self.services.computers();
                if let Some(computers) = computers.filter(|_| self.capabilities.wifi) {
                    computers.send(request);
                }
            }
            HostEffect::Update(request) => self.request_update(request),
            // Its screen drawn first, then the install.
            HostEffect::Install => self.updates.install_soon(),
            HostEffect::TryVoice => self.sound.speak(voice::sample()),
            HostEffect::Listen(listening) => return self.listen(listening),
            HostEffect::SayAloud(aloud) => self.say_aloud(&aloud),
            HostEffect::KeepPuzzles => self.save_puzzles(),
            // The card's games, a few files at a time.
            HostEffect::Games(request) if self.records.has_card() => {
                let news = games::answer(self.records.personal()?, request);
                return Some(HostEvent::Games(news));
            }
            // Their openings: a file is read whole.
            HostEffect::Repertoire(request) if self.records.has_card() => {
                let files = if matches!(
                    &request,
                    femtochess_ui_model::RepertoireRequest::Open(
                        femtochess_core::repertoire::Source::Book(_)
                    )
                ) {
                    self.records.files_mut()
                } else {
                    self.records.personal()?
                };
                let news = repertoires::answer(files, &mut self.card.training, request);
                return Some(HostEvent::Repertoire(news));
            }
            HostEffect::Games(_) | HostEffect::Repertoire(_) => {}
            HostEffect::ReadBook(request) => {
                let moves = repertoires::look_up(self.card.training.as_mut(), &request);
                return Some(HostEvent::Book(BookNews { request, moves }));
            }
            HostEffect::ReadTree(request) => {
                let moves = self.card.moves_in_tree(&request.position);
                return Some(HostEvent::Tree(TreeNews { request, moves }));
            }
            HostEffect::PickPuzzle(request) => {
                return Some(HostEvent::Puzzle(self.card.pick_puzzle(request)));
            }
            HostEffect::KeepOpenings => self.save_repertoires(),
            HostEffect::KeepRating => {
                self.save_estimate();
                self.apply_maia();
            }
            // The game over was a guest's, or the player's after all: its record says so.
            HostEffect::SaveAgain => self.save(&self.session.game_so_far()),
            HostEffect::Say(said) => self.say_tutor(&said),
        }
        None
    }
}
