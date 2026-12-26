//! The screens and the application: what happened is told to the first, which ask the second for what
//! is to be done of it.

use std::collections::VecDeque;

use femtochess_audio::voice;
use femtochess_ui_model::{HostEffect, HostEvent, TreeNews};
use log::{info, warn};

use crate::{App, VOICE_KEY, card, games, repertoires};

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
            HostEffect::VoiceRecorder => {
                if let Err(e) = self.store.set(VOICE_KEY, b"1") {
                    warn!("the voice recorder not asked for: {e}");
                }
            }
            HostEffect::Power(power) => self.power = Some((power, self.now())),
            // The time set by hand: the board's clock, and the screens at once.
            HostEffect::SetClock(seconds) => {
                match self.clock.set(seconds) {
                    Ok(()) => info!("clock: set by hand"),
                    Err(e) => warn!("clock: the time set by hand not kept: {e}"),
                }
                self.tell_the_time();
            }
            HostEffect::Preferences => self.preferences_changed(),
            HostEffect::Session(effect) => self.run(vec![effect]),
            HostEffect::Online(request) => self.online(request),
            HostEffect::Wifi(request) => {
                if let Some(wifi) = self.wifi.as_ref().filter(|_| self.capabilities.wifi) {
                    wifi.send(request);
                }
            }
            HostEffect::Computers(request) => {
                let computers = self.computers.as_ref();
                if let Some(computers) = computers.filter(|_| self.capabilities.wifi) {
                    computers.send(request);
                }
            }
            HostEffect::Update(request) => self.request_update(request),
            // Its screen drawn first, then the install.
            HostEffect::Install => self.install_in = Some(1),
            HostEffect::TryVoice => self.speak(voice::sample()),
            HostEffect::KeepPuzzles => self.save_puzzles(),
            // The card's games, a few files at a time.
            HostEffect::Games(request) if self.card => {
                return Some(HostEvent::Games(games::answer(&mut self.files, request)));
            }
            // Their openings: a file is read whole.
            HostEffect::Repertoire(request) if self.card => {
                let news = repertoires::answer(&mut self.files, &mut self.training, request);
                return Some(HostEvent::Repertoire(news));
            }
            HostEffect::Games(_) | HostEffect::Repertoire(_) => {}
            HostEffect::ReadBook(request) => {
                let news = repertoires::look_up(self.training.as_mut(), request);
                return Some(HostEvent::Book(news));
            }
            HostEffect::ReadTree(request) => {
                let moves = card::moves_in_tree(self.tree.as_ref(), &request.position);
                return Some(HostEvent::Tree(TreeNews { request, moves }));
            }
            HostEffect::PickPuzzle(request) => {
                let puzzle = card::pick_puzzle(self.puzzles.as_mut(), request);
                return Some(HostEvent::Puzzle(puzzle));
            }
            HostEffect::KeepOpenings => self.save_repertoires(),
            HostEffect::KeepRating => {
                self.save_estimate();
                self.maia_options();
            }
            // The game over was a guest's, or the player's after all: its record says so.
            HostEffect::SaveAgain => self.save(&self.session.game_so_far()),
            HostEffect::Say(said) => self.say_tutor(&said),
        }
        None
    }

    /// The wall clock's time, for the screens.
    pub(super) fn tell_the_time(&mut self) {
        let (utc, source) = (self.clock.now(), self.clock.source());
        self.tell(HostEvent::Time { utc, source });
    }
}
