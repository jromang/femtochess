//! The device's settings and its vintage collection, from a browser.

use femtochess_core::preferences::CADENCES;
use femtochess_core::vintage::PROGRAMS;
use femtochess_retro::{cartridge, rom};
use femtochess_web::Outcome;
use femtochess_web::api::{self, Answer, Choice, Program, Reply, Settings, WebError};

use super::words;
use crate::ui_model::{Language, text};
use crate::{App, Command, Files, zones};

/// Pairs what the device keeps with the names it shows.
fn choices<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<Choice> {
    pairs
        .map(|(id, name)| Choice {
            id: id.to_owned(),
            name: name.to_owned(),
        })
        .collect()
}

impl App {
    pub(super) fn web_settings(&self) -> Settings {
        let p = self.ui.preferences();
        let language = self.ui.language();
        let packs = self.ui.voice_packs();
        let clocks = CADENCES.iter().copied().flatten();
        let books = self.ui.books();
        Settings {
            version: self.version().to_owned(),
            network: self.web.as_ref().map(|server| server.address.clone()),
            lights: self.board_requests.is_some()
                && !self.session.board_lost()
                && !self.ui.game_in_progress(&self.session),
            wifi: self.wifi.is_some(),
            lichess: self.lichess.is_some(),
            computers: self.computers.is_some(),
            audio: self.capabilities.audio_out,
            card: self.card,
            free: self.files.free_space().ok(),
            language: language.code().to_owned(),
            zone: p.time_zone.clone(),
            zones: zones::ZONES.iter().map(|z| z.name.to_owned()).collect(),
            clock_at_rest: p.clock_at_rest,
            screen_off: p.screen_off,
            sound: words::sound(p.sound),
            talk: words::talk(p.speak),
            voice: p.voice.clone().filter(|v| packs.contains(&v.as_str())),
            voices: choices(packs.iter().copied().zip(self.ui.voice_choices())),
            human_time: p.human_time,
            speed: p.vintage_speed.name(),
            engine: words::engine(p.opponent),
            engines: self.ui.offered().into_iter().map(words::engine).collect(),
            elo: p.elo,
            color: words::color(p.color),
            tutor: words::tutor(p.tutor),
            vintage: p.vintage.clone(),
            level: p.vintage_level,
            module: p.vintage_module.clone(),
            favourites: p.vintage_favourites.clone(),
            clock: p.cadence.text(),
            clocks: clocks
                .map(|cadence| Choice {
                    id: cadence.text(),
                    name: text::cadence(language, cadence),
                })
                .collect(),
            book: p.book.clone().filter(|b| books.position(b).is_some()),
            books: choices(books.iter().map(|b| (b.file.as_str(), b.name.as_str()))),
            profiles: self.web_profiles(),
            updates: self.ui.update_summary(),
        }
    }

    /// The touch that makes a setting, or opens its page.
    pub(super) fn setting(&self, asked: &api::Command) -> Result<Command, WebError> {
        use api::Command as Asked;
        let touch = match asked {
            Asked::SetLanguage { language } => {
                let language = Language::from_code(language).ok_or(WebError::NotOffered)?;
                Command::SetLanguage(language)
            }
            Asked::SetTimeZone { zone } => {
                let zone = zones::ZONES.iter().position(|z| z.name == zone);
                Command::PickTimeZone(zone.ok_or(WebError::NotOffered)?)
            }
            Asked::SetTutor { tutor } => Command::SetTutor(words::tutor_level(*tutor)),
            Asked::SetSound { sound } => Command::SetSound(words::sound_level(*sound)),
            Asked::SetVoice { voice: None } => Command::SetVoice(None),
            Asked::SetVoice { voice: Some(voice) } => {
                let packs = self.ui.voice_packs();
                let at = packs.iter().position(|pack| pack == voice);
                Command::SetVoice(Some(at.ok_or(WebError::NotOffered)?))
            }
            Asked::SetTalk { talk } => Command::SetSpeak(words::speak(*talk)),
            Asked::TryVoice => Command::TryVoice,
            Asked::ToggleHumanTime => Command::ToggleHumanTime,
            Asked::NextVintageSpeed => Command::NextVintageSpeed,
            Asked::NextScreenOff => Command::NextScreenOff,
            Asked::NextClockAtRest => Command::NextClockAtRest,
            Asked::ToggleFavourite { program } => {
                let at = PROGRAMS.iter().position(|p| p.set == program);
                Command::ToggleFavourite(at.ok_or(WebError::NotOffered)?)
            }
            Asked::OpenWifi if self.wifi.is_some() => Command::OpenWifi,
            Asked::OpenLichess if self.lichess.is_some() => Command::OpenLichessAccount,
            Asked::OpenComputers if self.computers.is_some() => Command::OpenComputers,
            _ => return Err(WebError::NotAvailable),
        };
        Ok(touch)
    }

    /// Chooses a book of the card by its file.
    pub(super) fn set_book(&mut self, file: &str) -> Outcome {
        if self.ui.books().position(file).is_none() {
            return Err(WebError::NotOffered);
        }
        self.ui.activity(self.now());
        let mut preferences = self.ui.preferences().clone();
        if preferences.book.as_deref() != Some(file) {
            // A book that the player chooses wins over the one the device was started with.
            if let Some(book) = self.book.as_mut() {
                book.fixed = false;
            }
            preferences.book = Some(file.to_owned());
            self.ui.restore_preferences(preferences);
            self.preferences_changed();
        }
        Ok(Reply::Done)
    }

    pub(super) fn web_programs(&self, offset: usize) -> Vec<Program> {
        let installed = self.ui.installed_programs();
        PROGRAMS
            .iter()
            .skip(offset)
            .take(Answer::PROGRAMS)
            .map(|program| Program {
                id: program.set,
                archive: rom::archive_set(program.set),
                name: text::vintage_name(program.set),
                maker: program.maker,
                author: program.author,
                year: program.year,
                elo: program.elo,
                installed: installed.iter().any(|set| set == program.set),
                modules: cartridge::options(program.set)
                    .iter()
                    .copied()
                    .filter(|module| self.cartridges.contains(module))
                    .collect(),
            })
            .collect()
    }
}
