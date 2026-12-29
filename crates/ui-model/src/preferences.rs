//! The preferences that a touch changes at once: from the settings' pages, from Home's and the
//! picker's rows, or from a paired browser.

use femtochess_core::vintage::PROGRAMS;

use crate::Ui;
use crate::command::PreferenceCommand;
use crate::navigation::Touch;
use crate::settings::{self, SettingsPage};

impl Ui {
    pub(crate) fn preference_command(&mut self, command: PreferenceCommand, touch: &mut Touch<'_>) {
        let applied = &mut touch.applied;
        let prefs = &mut self.prefs;
        applied.preferences_changed = match command {
            PreferenceCommand::SetLanguage(language) => {
                let changed = self.set_language(language);
                if let Some(SettingsPage::Languages) = self.stack.settings {
                    self.stack.settings = Some(SettingsPage::List);
                }
                changed
            }
            PreferenceCommand::SetTutor(level) => {
                if let Some(SettingsPage::Tutor) = self.stack.settings {
                    self.stack.settings = Some(SettingsPage::List);
                }
                std::mem::replace(&mut prefs.tutor, level) != level
            }
            PreferenceCommand::SetVoiceCommands(when) => {
                std::mem::replace(&mut prefs.voice_commands, when) != when
            }
            PreferenceCommand::SetSound(level) => {
                std::mem::replace(&mut prefs.sound, level) != level
            }
            PreferenceCommand::SetSpeak(speak) => {
                std::mem::replace(&mut prefs.speak, speak) != speak
            }
            // A voice chosen says a move, to be heard; the page stays, for another.
            PreferenceCommand::SetVoice(index) => {
                let changed = settings::set_voice(prefs, index, &self.card.voices);
                applied.try_voice = index.is_some() && prefs.voice.is_some();
                changed
            }
            PreferenceCommand::TryVoice => {
                applied.try_voice = prefs.voice.is_some();
                false
            }
            PreferenceCommand::NextMode => {
                let modes = self.modes();
                let at = modes.iter().position(|&m| m == self.prefs.mode);
                let next = modes[at.map_or(0, |i| (i + 1) % modes.len())];
                (_, applied.effects) = self.choose_mode(touch.session, next, touch.now);
                true
            }
            PreferenceCommand::ToggleHumanTime => {
                prefs.human_time = !prefs.human_time;
                true
            }
            PreferenceCommand::NextVintageSpeed => {
                prefs.vintage_speed = prefs.vintage_speed.next();
                true
            }
            // Kept at once, whether a game starts or not.
            PreferenceCommand::ToggleFavourite(i) => match PROGRAMS.get(i) {
                Some(program) => {
                    prefs.toggle_favourite(program.set);
                    if let Some(new_game) = self.stack.new_game.as_mut() {
                        let favourites = &mut new_game.draft.vintage_favourites;
                        favourites.clone_from(&prefs.vintage_favourites);
                    }
                    true
                }
                None => false,
            },
            PreferenceCommand::PickTimeZone(i) => self.pick_zone(i),
            PreferenceCommand::NextTimeFormat => {
                prefs.time_format = prefs.time_format.next();
                true
            }
            PreferenceCommand::NextClockAtRest => {
                prefs.next_clock_at_rest();
                true
            }
            PreferenceCommand::NextScreenOff => {
                prefs.next_screen_off();
                true
            }
            PreferenceCommand::NextBatteryIdle | PreferenceCommand::ToggleGameLight => {
                if self.battery == femtochess_platform::battery::Battery::Absent {
                    return;
                }
                if matches!(command, PreferenceCommand::NextBatteryIdle) {
                    prefs.next_battery_idle();
                } else {
                    prefs.steady_led_in_game = !prefs.steady_led_in_game;
                }
                true
            }
            PreferenceCommand::ToggleTimeInBar => {
                prefs.time_in_bar = !prefs.time_in_bar;
                true
            }
        };
    }
}
