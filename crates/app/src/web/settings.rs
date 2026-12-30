//! The device's settings and its vintage collection, from a browser.

use femtochess_core::clock::Cadence;
use femtochess_core::vintage::PROGRAMS;
use femtochess_core::zones;
use femtochess_platform::Files as _;
use femtochess_retro::{cartridge, rom};
use femtochess_ui_model::{
    Account, Command, ConnectionChange, HostEvent, Language, Restored, WebNews, text,
};
use femtochess_web::Outcome;
use femtochess_web::api::{Answer, Availability, Choice, Program, Reply, Settings, WebError};

use super::words;
use crate::App;

/// Pairs what the device keeps with the names it shows.
fn choices<'a>(pairs: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<Choice> {
    pairs
        .map(|(id, name)| Choice {
            id: id.to_owned(),
            name: name.to_owned(),
        })
        .collect()
}

pub(super) fn language(code: &str) -> Result<Command, WebError> {
    let language = Language::from_code(code).ok_or(WebError::NotOffered)?;
    Ok(Command::SetLanguage(language))
}

pub(super) fn time_zone(name: &str) -> Result<Command, WebError> {
    let at = zones::ZONES.iter().position(|zone| zone.name == name);
    Ok(Command::PickTimeZone(at.ok_or(WebError::NotOffered)?))
}

pub(super) fn favourite(program: &str) -> Result<Command, WebError> {
    let at = PROGRAMS.iter().position(|p| p.set == program);
    Ok(Command::ToggleFavourite(at.ok_or(WebError::NotOffered)?))
}

impl App {
    fn request_connection(&mut self, change: ConnectionChange) -> Outcome {
        self.no_game_in_progress()?;
        if !self.ui.can_restore(&self.session) {
            return Err(WebError::BoardBusy);
        }
        self.tell(HostEvent::Web(WebNews::Confirm(change)));
        Ok(Reply::Done)
    }

    pub(super) fn forget_network(&mut self, ssid: String) -> Outcome {
        let wifi = self.services.wifi().ok_or(WebError::NotOffered)?;
        let remembered = wifi.remembered().ok_or(WebError::BoardBusy)?;
        if !remembered.contains(&ssid) {
            return Err(WebError::NotOffered);
        }
        self.request_connection(ConnectionChange::ForgetNetwork(ssid))
    }

    pub(super) fn sign_out_account(&mut self, account: String) -> Outcome {
        if self.services.lichess().is_none()
            || !matches!(self.ui.lichess(), Account::SignedIn {user} if account == *user)
        {
            return Err(WebError::NotOffered);
        }
        self.request_connection(ConnectionChange::SignOut(account))
    }

    fn paired_name(&self, id: &str) -> Result<String, WebError> {
        self.services.computers().ok_or(WebError::NotOffered)?;
        self.ui
            .paired_computers()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .ok_or(WebError::NotOffered)
    }

    pub(super) fn choose_computer(&mut self, id: Option<String>) -> Outcome {
        let change = match id {
            Some(id) => ConnectionChange::UseComputer {
                name: self.paired_name(&id)?,
                id,
            },
            None if self.services.computers().is_some()
                && self.ui.preferences().computer.is_some() =>
            {
                ConnectionChange::LocalEngine
            }
            None => return Err(WebError::NotOffered),
        };
        self.request_connection(change)
    }

    pub(super) fn forget_computer(&mut self, id: String) -> Outcome {
        let name = self.paired_name(&id)?;
        self.request_connection(ConnectionChange::ForgetComputer { id, name })
    }

    pub(super) fn web_voice(&self) -> Outcome {
        self.not_online()?;
        if self.session.browser_opponent() {
            return Err(WebError::NotAvailable);
        }
        let pack = self
            .ui
            .preferences()
            .voice
            .as_ref()
            .ok_or(WebError::MissingPart)?;
        if !self.ui.voice_packs().contains(&pack.as_str()) {
            return Err(WebError::MissingPart);
        }
        let (sound, index) = femtochess_audio::voice::paths(pack);
        Ok(Reply::Voice {
            pack: pack.clone(),
            sound,
            index,
        })
    }

    pub(super) fn web_settings(&self) -> Settings {
        let p = self.ui.preferences();
        let language = self.ui.language();
        let packs = self.ui.voice_packs();
        let clocks = self.ui.profile_clocks();
        let books = self.ui.books();
        Settings {
            battery: self.ui.battery_summary(language),
            version: self.version().to_owned(),
            network: self
                .web
                .server
                .as_ref()
                .map(|server| server.address.clone()),
            lights: self.board.listens()
                && !self.session.board_lost()
                && !self.ui.game_in_progress(&self.session),
            wifi: self.services.wifi().is_some(),
            lichess: self.services.lichess().is_some(),
            computers: self.services.computers().is_some(),
            networks: self
                .services
                .wifi()
                .and_then(femtochess_wifi::service::Service::remembered),
            account: match self.ui.lichess() {
                Account::SignedIn { user } => Some(user.clone()),
                _ => None,
            },
            bridges: choices(
                self.ui
                    .paired_computers()
                    .map(|c| (c.id.as_str(), c.name.as_str())),
            ),
            computer: p.computer.as_ref().map(|(id, _)| id.clone()),
            audio: self.capabilities.audio_out,
            card: self.records.has_card(),
            // Not shown when the card does not say.
            free: self.records.files().free_space().ok(),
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
                    name: match cadence {
                        Cadence::Odds(odds) => text::custom_odds(language, odds),
                        _ => text::cadence(language, &cadence),
                    },
                })
                .collect(),
            book: p.book.clone().filter(|b| books.position(b).is_some()),
            book_plays: p
                .book_play
                .iter()
                .filter(|(file, _)| books.position(file).is_some())
                .map(|(file, play)| (file.clone(), (*play).into()))
                .collect(),
            books: choices(books.iter().map(|b| (b.file.as_str(), b.name.as_str()))),
            profiles: self.web_profiles(),
            players: self.player_choices(),
            player: self.player_tag(),
            player_limit: crate::players::LIMIT,
            player_status: self.player_status(),
            updates: self.ui.update_summary(),
        }
    }

    /// The voice of this pack, or none.
    pub(super) fn voice(&self, pack: Option<&str>) -> Result<Command, WebError> {
        let packs = self.ui.voice_packs();
        let at = |pack| {
            let at = packs.iter().position(|&other| other == pack);
            at.ok_or(WebError::NotOffered)
        };
        Ok(Command::SetVoice(pack.map(at).transpose()?))
    }

    /// Chooses a book of the card by its file.
    pub(super) fn set_book(
        &mut self,
        file: &str,
        play: Option<femtochess_core::books::BookPlay>,
    ) -> Outcome {
        if self.ui.books().position(file).is_none() {
            return Err(WebError::NotOffered);
        }
        self.tell(HostEvent::Activity);
        let mut preferences = self.ui.preferences().clone();
        if let Some(play) = play {
            if preferences.book.as_deref() != Some(file) {
                return Err(WebError::NotOffered);
            }
            preferences.configure_book(play);
        }
        if preferences != *self.ui.preferences() || preferences.book.as_deref() != Some(file) {
            // A book that the player chooses wins over the one the device was started with.
            self.book_chosen();
            preferences.book = Some(file.to_owned());
            let restored = Restored::Preferences(Box::new(preferences));
            self.tell(HostEvent::Restored(restored));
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
                processor: program.processor,
                first_level: program.first_level,
                availability: if program.built_in {
                    Availability::BuiltIn
                } else if installed.iter().any(|set| set == program.set) {
                    Availability::Complete
                } else if self.web.incomplete.contains(rom::archive_set(program.set)) {
                    Availability::Incomplete
                } else {
                    Availability::Missing
                },
                modules: cartridge::options(program.set)
                    .iter()
                    .copied()
                    .filter(|module| self.web.cartridges.contains(module))
                    .collect(),
            })
            .collect()
    }
}
