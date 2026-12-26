//! What a browser asks through FemtoChess Web's server, done by the same commands as the
//! touchscreen's.

mod settings;
mod state;
mod updates;
pub(super) mod words;

use femtochess_core::game::Game;
use femtochess_core::shakmaty::{Chess, EnPassantMode, fen::Fen};
use femtochess_core::{board::Orientation, commands::Mode, repertoire};
use femtochess_retro::{cartridge, rom};
use femtochess_web::api::{self, Answer, Confirmation, Question, Reply, WebError};
use femtochess_web::{Job, Outcome, RecordData, Request, Server, StagedRecord};
use ui_model::{Found, HostEvent, Restored, WebNews, text};

use super::{
    App, BoardRequest, CastlingMode, Color, Command, Duration, Opponent, Phase, Position, UciMove,
    engines, preferences, rom_cache, ui_model,
};

/// The longest game that a browser may hand over, in half-moves.
const LONGEST_LINE: usize = 512;

/// Use the same legality checks for preview, play and analysis.
pub(super) fn diagram(fen: &str) -> Result<Chess, WebError> {
    legal(fen).ok_or(WebError::InvalidPosition)
}

fn legal(fen: &str) -> Option<Chess> {
    if fen.len() > 128 || fen.split_ascii_whitespace().count() != 6 {
        return None;
    }
    let pos: Chess = fen
        .parse::<Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()?;
    // Reject fields the permissive FEN parser would silently repair or discard.
    (Fen::from_position(&pos, EnPassantMode::Always).to_string() == fen).then_some(pos)
}

/// The game that a line leads to. Replaying it preserves castling, repetition and the moves'
/// history; without one, a diagram starts a fresh game.
fn replayed(fen: &str, moves: &str) -> Result<Game, WebError> {
    let mut game = Game::from_position(diagram(fen)?);
    for uci in moves.split_ascii_whitespace() {
        let m = uci
            .parse::<UciMove>()
            .ok()
            .and_then(|m| m.to_move(game.current()).ok())
            .filter(|_| game.ply_count() < LONGEST_LINE)
            .ok_or(WebError::InvalidMoves)?;
        if !game.play(m) {
            return Err(WebError::InvalidMoves);
        }
    }
    if game.end().is_some() {
        return Err(WebError::GameOver);
    }
    Ok(game)
}

impl App {
    pub(super) fn toggle_web(&mut self) {
        self.web_lights = Duration::ZERO;
        if self.web.take().is_some() {
            self.stop_variation();
            self.tell(HostEvent::Web(WebNews::Closed));
            return;
        }
        let ip = self
            .local_network
            .as_ref()
            .and_then(|n| n.local_ip())
            .or_else(|| {
                if cfg!(target_os = "espidf") {
                    None
                } else {
                    femtochess_lichess::signin::local_ip()
                        .or(Some(std::net::Ipv4Addr::LOCALHOST.into()))
                }
            });
        let Some(ip) = ip else {
            log::warn!("web: no local IP address");
            self.tell(HostEvent::Web(WebNews::NoAddress));
            return;
        };
        let card = self.card.then(|| self.files.root().to_path_buf());
        match Server::start_with(ip, self.web_port, card, |run| {
            self.threads
                .spawn(femtochess_platform::WEB_THREAD, run)
                .map(drop)
        }) {
            Ok(server) => {
                let news = WebNews::Open {
                    url: server.address.clone(),
                    code: server.pairing_code().map(String::from),
                };
                self.tell(HostEvent::Web(news));
                self.web = Some(server);
            }
            Err(error) => {
                log::warn!("web: start on {ip}: {error}");
                let why = error.to_string();
                self.tell(HostEvent::Web(WebNews::NotStarted { ip, why }));
            }
        }
    }

    pub(super) fn poll_web(&mut self) {
        let Some(server) = self.web.as_ref() else {
            return;
        };
        if cfg!(target_os = "espidf")
            && self.local_network.as_ref().and_then(|n| n.local_ip()) != Some(server.ip)
        {
            self.toggle_web();
            return;
        }
        let status = server.pairing_code().is_none().then(|| WebNews::Open {
            url: server.address.clone(),
            code: server.paired().then(String::new),
        });
        let request = server.next_request();
        if let Some(status) = status {
            self.tell(HostEvent::Web(status));
        }
        if let Some(request) = request {
            self.answer_web(request);
        }
    }

    /// FemtoChess Web's server, while it is on.
    pub fn web_server(&self) -> Option<&Server> {
        self.web.as_ref()
    }

    /// Does what a browser asks, as far as it may, and answers it.
    pub fn answer_web(&mut self, request: Request) {
        request.answer(|job| self.do_web_job(job));
    }

    fn do_web_job(&mut self, job: Job) -> Outcome {
        match job {
            Job::State { spectator } => Ok(Reply::State(Box::new(self.web_state(spectator)))),
            Job::Settings => Ok(Reply::Settings(Box::new(self.web_settings()))),
            Job::Pgn => {
                self.not_online()?;
                Ok(Reply::Pgn(self.game_pgn()))
            }
            Job::Ask(question) => self.web_answer(question),
            Job::Command { game, command } => {
                self.may_command(&game)?;
                self.web_command(*command)
            }
            Job::Train { training, tree } => self.start_web_opening(training, tree),
            Job::MayEditRepertoire => {
                self.may_change_progress()?;
                Ok(Reply::Done)
            }
            Job::MayMoveRoms => {
                self.may_change_card()?;
                Ok(Reply::Done)
            }
            Job::RomInstalled(set) => {
                self.rom_installed(&set);
                Ok(Reply::Done)
            }
            Job::Restore(staged) => self.restore_record(staged),
        }
    }

    // ---- What must hold ----

    /// During an online game a browser only follows it.
    fn not_online(&self) -> Result<(), WebError> {
        if self.session.remote() {
            return Err(WebError::OnlineGame);
        }
        Ok(())
    }

    /// The board is this application's: neither an online game nor a phone's app uses it.
    pub(super) fn has_board(&self) -> Result<(), WebError> {
        self.not_online()?;
        if self.ui.phone_mode() {
            return Err(WebError::PhoneInUse);
        }
        Ok(())
    }

    fn no_game_in_progress(&self) -> Result<(), WebError> {
        self.not_online()?;
        if self.ui.game_in_progress(&self.session) {
            return Err(WebError::GameInProgress);
        }
        Ok(())
    }

    fn has_card(&self) -> Result<(), WebError> {
        if self.card {
            Ok(())
        } else {
            Err(WebError::NoCard)
        }
    }

    /// Large files wait until nobody plays.
    fn may_change_card(&self) -> Result<(), WebError> {
        self.has_card()?;
        self.no_game_in_progress()?;
        if !self.ui.update_idle() {
            return Err(WebError::BoardBusy);
        }
        Ok(())
    }

    /// The player's own files and progress change between activities only.
    fn may_change_progress(&self) -> Result<(), WebError> {
        self.has_card()?;
        self.no_game_in_progress()?;
        self.has_board()?;
        if !self.ui.can_restore(&self.session) {
            return Err(WebError::BoardBusy);
        }
        Ok(())
    }

    /// The browser commands the game that it shows.
    fn may_command(&self, game: &api::Anchor) -> Result<(), WebError> {
        self.has_board()?;
        if self.session.interrupted_offer().is_some() {
            return Err(WebError::InterruptedGame);
        }
        let position = self.session.game().current();
        if game.id != self.session.game_id()
            || game.ply != self.session.game().ply_count()
            || game.fen != Fen::from_position(position, EnPassantMode::Always).to_string()
        {
            return Err(WebError::StaleGame);
        }
        Ok(())
    }

    /// The player agreed to pause or replace the game as it is now.
    pub(super) fn is_confirmed(&self, confirmed: Confirmation) -> Result<(), WebError> {
        if confirmed.paused == self.session.suspended() {
            Ok(())
        } else {
            Err(WebError::StaleGame)
        }
    }

    // ---- What is asked ----

    fn web_answer(&self, question: Question) -> Outcome {
        let answer = match question {
            Question::Progress => {
                self.not_online()?;
                Answer::Progress(self.web_progress())
            }
            Question::IsLegal { fen } => {
                self.has_board()?;
                Answer::IsLegal(legal(&fen).is_some())
            }
            Question::Levels { program } => {
                if !self.ui.installed_programs().contains(&program) {
                    return Err(WebError::MissingPart);
                }
                let levels = preferences::vintage_levels(&program).iter().zip(1..);
                Answer::Levels(
                    levels
                        .map(|(level, n)| text::vintage_level(self.ui.language(), n, level.pace))
                        .collect(),
                )
            }
            Question::Programs { offset } => Answer::Programs(self.web_programs(offset)),
            Question::Updates { page, language } => {
                self.has_board()?;
                Answer::Updates(Box::new(self.web_updates(page, &language)))
            }
        };
        Ok(answer.into())
    }

    /// Does a command, for the game as it is: [`App::may_command`] said so.
    fn web_command(&mut self, command: api::Command) -> Outcome {
        use api::Command as Asked;
        let touch = match command {
            Asked::Undo => self.is_running().map(|()| Command::Undo),
            Asked::SwitchSides => self.switch_sides(),
            Asked::MoveNow => self.move_now(),
            Asked::Pause => self.pause(),
            Asked::Resume => allowed(self.session.suspended()).map(|()| Command::CloseSetup),
            Asked::Practice { confirmed } => return self.start_practice(confirmed),
            Asked::Start { profile } => return self.start_profile(&profile),
            Asked::Play {
                fen,
                moves,
                confirmed,
            } => return self.play_from(&replayed(&fen, &moves)?, confirmed),
            Asked::Analyse {
                fen,
                moves,
                confirmed,
            } => return self.analyse_from(&replayed(&fen, &moves)?, confirmed),

            Asked::SaveProfile {
                revision,
                name,
                replaces,
                profile,
            } => return self.save_profile(revision, &name, replaces.as_deref(), &profile),
            Asked::DeleteProfile { revision, name } => return self.delete_profile(revision, &name),

            Asked::SetLanguage { language } => settings::language(&language),
            Asked::SetTimeZone { zone } => settings::time_zone(&zone),
            Asked::SetTutor { tutor } => Ok(Command::SetTutor(words::tutor_level(tutor))),
            Asked::SetSound { sound } => Ok(Command::SetSound(words::sound_level(sound))),
            Asked::SetVoice { voice } => self.voice(voice.as_deref()),
            Asked::SetTalk { talk } => Ok(Command::SetSpeak(words::speak(talk))),
            Asked::SetBook { book } => return self.set_book(&book),
            Asked::TryVoice => Ok(Command::TryVoice),
            Asked::ToggleHumanTime => Ok(Command::ToggleHumanTime),
            Asked::NextVintageSpeed => Ok(Command::NextVintageSpeed),
            Asked::NextScreenOff => Ok(Command::NextScreenOff),
            Asked::NextClockAtRest => Ok(Command::NextClockAtRest),
            Asked::ToggleFavourite { program } => settings::favourite(&program),

            Asked::FlashLights => return self.flash_lights(),
            Asked::OpenWifi => available(self.wifi.is_some(), Command::OpenWifi),
            Asked::OpenLichess => available(self.lichess.is_some(), Command::OpenLichessAccount),
            Asked::OpenComputers => available(self.computers.is_some(), Command::OpenComputers),

            Asked::OpenUpdates { revision } => self.open_updates(revision),
            Asked::CheckUpdates { revision } => self.update(revision, Command::CheckUpdates),
            Asked::DownloadUpdate { revision } => self.update(revision, Command::DownloadUpdate),
            Asked::CancelUpdate { revision } => self.update(revision, Command::CancelUpdate),
            Asked::ChooseOffer {
                revision,
                offer,
                selected,
            } => return self.choose_offer(revision, offer, selected),

            Asked::Explore {
                trial,
                fen,
                compare,
                confirmed,
            } => return self.explore(trial, &fen, compare, confirmed),
            Asked::ExploreStatus { trial } => return self.exploration(trial),
            Asked::Review { trial, fen } => return self.review(trial, &fen),
            Asked::ReviewStatus { trial } => return self.verdict(trial),
            Asked::EndTrial { trial } => return self.end_trial(trial),
        };
        self.command(touch?);
        Ok(Reply::Done)
    }

    // ---- The game ----

    fn is_running(&self) -> Result<(), WebError> {
        if self.session.suspended() {
            Err(WebError::GamePaused)
        } else {
            Ok(())
        }
    }

    fn switch_sides(&self) -> Result<Command, WebError> {
        allowed(self.ui.switches_sides() && self.session.can_switch_sides())?;
        Ok(Command::SwitchSides)
    }

    fn move_now(&self) -> Result<Command, WebError> {
        allowed(self.ui.moves_now() && self.session.phase() == Phase::EngineThinking)?;
        Ok(Command::MoveNow)
    }

    fn pause(&self) -> Result<Command, WebError> {
        self.is_running()?;
        if self.session.board_lost() && self.occupancy.is_none() {
            return Err(WebError::BoardDisconnected);
        }
        Ok(Command::OpenSetup)
    }

    /// Pauses the game, if it is not already.
    pub(super) fn pause_for_web(&mut self) -> Result<(), WebError> {
        if !self.session.suspended() {
            self.command(Command::OpenSetup);
        }
        allowed(self.session.suspended())?;
        self.session.require_position_on_resume();
        Ok(())
    }

    fn start_practice(&mut self, confirmed: Confirmation) -> Outcome {
        self.is_confirmed(confirmed)?;
        self.no_game_in_progress()?;
        if !self.practice_ready() {
            return Err(WebError::BoardBusy);
        }
        self.pause_for_web()?;
        Ok(Reply::Done)
    }

    fn start_profile(&mut self, profile: &api::Profile) -> Outcome {
        self.is_running()?;
        let profile = self.web_profile(profile, "Play")?;
        self.tell(HostEvent::Web(WebNews::Play(Box::new(profile))));
        self.command(Command::Start);
        Ok(Reply::Done)
    }

    fn play_from(&mut self, game: &Game, confirmed: Confirmation) -> Outcome {
        self.is_confirmed(confirmed)?;
        self.follow_on_board(game)?;
        let orientation = if self.occupancy.is_some() {
            Orientation::WhiteBottom
        } else {
            self.session.orientation()
        };
        let turn = game.current().turn();
        let effects = self
            .session
            .play_on(game, turn, orientation, Mode::Normal, self.now());
        self.tell(HostEvent::Web(WebNews::Game));
        self.run(effects);
        Ok(Reply::Done)
    }

    fn analyse_from(&mut self, game: &Game, confirmed: Confirmation) -> Outcome {
        self.is_confirmed(confirmed)?;
        if !self.ui.offered().contains(&Opponent::Strong) {
            return Err(WebError::NoEngine);
        }
        self.follow_on_board(game)?;
        let facing = self.session.facing();
        let effects = self
            .session
            .analyse_from(game, game.ply_count(), facing, self.now());
        self.tell(HostEvent::Web(WebNews::Game));
        self.run(effects);
        Ok(Reply::Done)
    }

    /// Tells a board that only knows which squares are taken what stands on them.
    fn follow_on_board(&self, game: &Game) -> Result<(), WebError> {
        if self.occupancy.is_none() {
            return Ok(());
        }
        let follow = BoardRequest::Follow(Box::new(game.current().clone()));
        self.board_requests
            .as_ref()
            .and_then(|requests| requests.send(follow).ok())
            .ok_or(WebError::BoardDisconnected)
    }

    fn flash_lights(&mut self) -> Outcome {
        if self.board_requests.is_none() || self.session.board_lost() {
            return Err(WebError::BoardDisconnected);
        }
        self.no_game_in_progress()?;
        self.web_lights = self.now() + Duration::from_secs(3);
        Ok(Reply::Done)
    }

    // ---- The card ----

    fn restore_record(&mut self, staged: StagedRecord) -> Outcome {
        self.may_change_progress()?;
        if self.scripted {
            return Err(WebError::NotAvailable);
        }
        match staged.commit(&mut self.files)? {
            RecordData::Settings(prefs) => {
                self.tell(HostEvent::Restored(Restored::Preferences(prefs)));
                self.apply_preferences();
            }
            RecordData::Rating(rating) => self.tell(HostEvent::Restored(Restored::Rating(rating))),
            RecordData::Puzzles(progress) => {
                self.tell(HostEvent::Restored(Restored::Puzzles(progress)));
            }
            RecordData::Openings(progress) => {
                self.tell(HostEvent::Restored(Restored::Openings(progress)));
            }
        }
        Ok(Reply::Done)
    }

    fn start_web_opening(&mut self, training: api::Training, tree: repertoire::Tree) -> Outcome {
        self.may_command(&training.game)?;
        self.is_confirmed(training.confirmed)?;
        self.may_change_progress()?;
        if !self.practice_ready() {
            return Err(WebError::BoardBusy);
        }
        let side = match training.side {
            api::TrainedSide::White => Color::White,
            api::TrainedSide::Black => Color::Black,
        };
        if !tree.trains(side) {
            return Err(WebError::InvalidRepertoire);
        }
        self.tell(HostEvent::Web(WebNews::Opening {
            name: training.name,
            lines: tree,
            side,
        }));
        self.command(Command::NextLine);
        allowed(self.ui.opening_line().is_some())?;
        self.save_repertoires();
        Ok(Reply::Done)
    }

    /// Offers the machines and cartridges of a ROM that has just come on the card.
    fn rom_installed(&mut self, set: &str) {
        let mut installed = self.ui.installed_programs().to_vec();
        for &program in engines::rom_programs() {
            if rom::archive_set(program) == set && !installed.iter().any(|id| id == program) {
                installed.push(program.to_string());
            }
            for &module in cartridge::options(program) {
                if rom::archive_set(module) == set {
                    self.cartridges.insert(module);
                }
            }
        }
        let offered = rom_cache::Offered {
            programs: installed,
            modules: self.cartridges.clone(),
        };
        let modules = engines::vintage_modules(&offered);
        self.tell(HostEvent::Found(Found::VintageModules(modules)));
        self.tell(HostEvent::Found(Found::Vintages(offered.programs)));
    }
}

/// What the game's state allows.
fn allowed(now: bool) -> Result<(), WebError> {
    if now { Ok(()) } else { Err(WebError::NotNow) }
}

/// What needs a part of the device.
fn available(there: bool, touch: Command) -> Result<Command, WebError> {
    if there {
        Ok(touch)
    } else {
        Err(WebError::NotAvailable)
    }
}
