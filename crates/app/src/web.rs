//! What a browser asks through FemtoChess Web's server, done by the same commands as the
//! touchscreen's.

mod duel;
mod imports;
mod keyboard;
mod lesson;
mod opponent;
mod settings;
mod state;
mod updates;
pub(super) mod words;

use std::collections::BTreeSet;

use femtochess_core::eboard::BoardRequest;
use femtochess_core::game::Game;
use femtochess_core::preferences::{self, Opponent};
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Position};
use femtochess_core::{board::Orientation, commands::Mode, repertoire};
use femtochess_retro::{cartridge, rom};
use femtochess_ui_model::{BroadcastStatus, ShareNews, WebAccess};
use femtochess_ui_model::{Command, Found, HostEvent, Restored, WebNews, text};
use femtochess_web::api::{self, Answer, Confirmation, Question, Reply, WebError};
use femtochess_web::{Job, Outcome, RecordData, Request, Server, StagedRecord};

use crate::activity::Activity;
use crate::players::Change::{Add, Rename, Select};
use crate::{App, engines, rom_cache};

/// The longest game that a browser may hand over, in half-moves.
const LONGEST_LINE: usize = 512;

// Keep the choice out of player settings, which a browser can restore from a backup.
const WEB_ACCESS: &str = "web_access";
const DIRECT: &str = "direct";

/// FemtoChess Web on the device: off at each start.
pub(super) struct Companion {
    imports: imports::Imports,
    /// Renewed only while the paired tab can hear local play.
    phone_until: Option<std::time::Duration>,
    duel: duel::Service,
    lesson: Option<lesson::Shared>,
    input: keyboard::Input,
    server: Option<Server>,
    /// Where it listens: 0, any free port.
    port: u16,
    /// The cartridges of the card whose archive verified.
    cartridges: BTreeSet<&'static str>,
    incomplete: BTreeSet<&'static str>,
}

impl Companion {
    pub(super) fn new(port: Option<u16>, offered: &mut rom_cache::Offered) -> Companion {
        Companion {
            imports: imports::Imports::default(),
            phone_until: None,
            duel: duel::Service::default(),
            lesson: None,
            input: keyboard::Input::Board,
            server: None,
            port: port.unwrap_or(femtochess_web::PORT),
            cartridges: offered.modules.clone(),
            incomplete: std::mem::take(&mut offered.incomplete),
        }
    }
}

/// Use the same legality checks for preview, play and analysis.
pub(super) fn diagram(fen: &str) -> Result<Chess, WebError> {
    legal(fen).ok_or(WebError::InvalidPosition)
}

/// `None` for any text but a legal position's, whatever is wrong with it.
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
    let game = variation(fen, moves)?;
    if game.end().is_some() {
        return Err(WebError::GameOver);
    }
    Ok(game)
}

/// Analysis may end on mate or stalemate, unlike a position for play.
pub(super) fn variation(fen: &str, moves: &str) -> Result<Game, WebError> {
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
    Ok(game)
}

impl App {
    pub(super) fn phone_speaks(&self) -> bool {
        self.web.phone_until.is_some_and(|until| self.now() < until)
            && !self.session.remote()
            && !self.session.browser_opponent()
    }

    fn take_speech(&mut self) -> Outcome {
        self.not_online()?;
        self.web.phone_until = Some(self.now().saturating_add(std::time::Duration::from_secs(5)));
        Ok(Reply::Done)
    }

    fn return_speech(&mut self) -> Reply {
        self.web.phone_until = None;
        Reply::Done
    }

    pub(super) fn restore_web_access(&mut self) {
        if !cfg!(target_os = "espidf") {
            let access = match self.records.recall(WEB_ACCESS).as_deref() {
                Some(DIRECT) => WebAccess::Direct,
                _ => WebAccess::Pin,
            };
            self.tell(HostEvent::Web(WebNews::Access(access)));
        }
    }

    pub(super) fn keep_web_access(&mut self, access: WebAccess) -> HostEvent {
        // Stopping the listener revokes the browser, spectator and invitation keys.
        // Starting another one is a separate local action.
        if self.web.server.is_some() {
            self.toggle_web();
        }
        let value = match access {
            WebAccess::Pin => "pin",
            WebAccess::Direct => DIRECT,
        };
        match self.records.remember(WEB_ACCESS, value) {
            Ok(()) => HostEvent::Web(WebNews::Access(access)),
            Err(error) => {
                log::warn!("web: could not save access setting: {error}");
                HostEvent::Web(WebNews::AccessNotSaved)
            }
        }
    }

    pub(super) fn toggle_web(&mut self) {
        self.web.imports.stop();
        self.web.phone_until = None;
        self.board.end_test();
        if self.web.server.take().is_some() {
            self.web.lesson = None;
            self.stop_keyboard();
            self.stop_invitation();
            self.tell(HostEvent::Sharing(ShareNews::StopBroadcast));
            self.stop_variation();
            self.web.duel.stop();
            self.tell(HostEvent::Web(WebNews::Closed));
            return;
        }
        let ip = self
            .services
            .local()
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
        let files = self.records.files();
        let card = self.records.has_card().then(|| files.clone());
        let start = match self.ui.web_access() {
            #[cfg(not(target_os = "espidf"))]
            Some(WebAccess::Direct) => Server::start_direct,
            _ => Server::start,
        };
        match start(self.threads.as_ref(), ip, self.web.port, card) {
            Ok(server) => {
                let news = WebNews::Open {
                    url: server.address.clone(),
                    code: server.pairing_code().map(String::from),
                };
                self.tell(HostEvent::Web(news));
                self.web.server = Some(server);
            }
            Err(error) => {
                log::warn!("web: start on {ip}: {error}");
                let why = error.to_string();
                self.tell(HostEvent::Web(WebNews::NotStarted { ip, why }));
            }
        }
    }

    pub(super) fn poll_web(&mut self) {
        self.poll_imports();
        self.expire_lesson();
        if self.web.phone_until.is_some() && !self.phone_speaks() {
            self.web.phone_until = None;
        }
        self.poll_duel();
        self.follow_keyboard();
        let Some(server) = self.web.server.as_ref() else {
            return;
        };
        if cfg!(target_os = "espidf")
            && self.services.local().and_then(|n| n.local_ip()) != Some(server.ip)
        {
            self.toggle_web();
            return;
        }
        let status = (!server.direct() && server.pairing_code().is_none()).then(|| WebNews::Open {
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
        self.web.server.as_ref()
    }

    /// Does what a browser asks, as far as it may, and answers it.
    pub fn answer_web(&mut self, request: Request) {
        request.answer(|job| self.do_web_job(job));
    }

    fn do_web_job(&mut self, job: Job) -> Outcome {
        match job {
            Job::LocalState => {
                self.not_online()?;
                Ok(Reply::State(Box::new(self.web_state(true))))
            }
            Job::LocalFiles { player } => {
                self.not_online()?;
                self.player_directory(Some(&player))
            }
            Job::LocalProgress { player } => {
                self.player_directory(Some(&player))?;
                self.web_answer(Question::Progress)
            }
            Job::State { spectator } => {
                self.expire_lesson();
                let mut state = self.web_state(spectator);
                state.lesson = self
                    .web
                    .lesson
                    .as_ref()
                    .map(|shared| shared.diagram.clone());
                Ok(Reply::State(Box::new(state)))
            }
            Job::Opponent { game, played } => self.invited_player(game, played),
            Job::Settings => Ok(Reply::Settings(Box::new(self.web_settings()))),
            Job::Voice => self.web_voice(),
            Job::Pgn => {
                self.not_online()?;
                Ok(Reply::Pgn(self.game_pgn()))
            }
            Job::Ask(question) => self.web_answer(question),
            Job::Command { game, command } => {
                // A move or a disconnected board must never prevent revoking consent.
                if matches!(
                    *command,
                    api::Command::StopBroadcast | api::Command::StopDiagram
                ) {
                    if game.id != self.session.game_id() {
                        return Err(WebError::StaleGame);
                    }
                } else if !matches!(
                    *command,
                    api::Command::ReturnSpeech | api::Command::CancelRomImport
                ) {
                    self.may_command(&game)?;
                    if self.session.browser_opponent()
                        && !matches!(*command, api::Command::EndInvitation)
                    {
                        return Err(WebError::NotNow);
                    }
                }
                self.web_command(*command)
            }
            Job::PlayerFiles { current } => self.player_directory(current.as_deref()),
            Job::Train {
                current,
                training,
                tree,
            } => {
                self.player_directory(current.as_deref())?;
                self.start_web_opening(training, tree)
            }
            Job::MayEditRepertoire => {
                self.may_change_progress()?;
                Ok(Reply::Done)
            }
            Job::MayMoveRoms => {
                if self.web.imports.busy() {
                    return Err(WebError::BoardBusy);
                }
                self.may_change_card()?;
                Ok(Reply::Done)
            }
            Job::RomInstalled(set) => {
                self.rom_installed(&set);
                Ok(Reply::Done)
            }
            Job::Restore { current, staged } => {
                self.player_directory(current.as_deref())?;
                self.restore_record(staged)
            }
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
        match self.activity() {
            Activity::Online => Err(WebError::OnlineGame),
            Activity::Phone => Err(WebError::PhoneInUse),
            _ => Ok(()),
        }
    }

    fn no_game_in_progress(&self) -> Result<(), WebError> {
        self.not_online()?;
        if self.ui.game_in_progress(&self.session) {
            return Err(WebError::GameInProgress);
        }
        Ok(())
    }

    fn has_card(&self) -> Result<(), WebError> {
        if self.records.has_card() {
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
    pub(super) fn may_change_progress(&self) -> Result<(), WebError> {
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
        if self.ui.connection_pending(&self.session, self.now()) {
            return Err(WebError::BoardBusy);
        }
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
            Question::Panel => Answer::Panel(self.panel_state()),
            Question::RomImport => {
                self.not_online()?;
                Answer::RomImport(self.web.imports.status.clone())
            }
            Question::Diagnostics { before } => {
                Answer::Diagnostics(crate::diagnostics::page(before)?)
            }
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
                Answer::Updates(Box::new(self.web_updates(page, &language)?))
            }
        };
        Ok(answer.into())
    }

    /// Does a command, for the game as it is: [`App::may_command`] said so.
    fn web_command(&mut self, command: api::Command) -> Outcome {
        use api::Command as Asked;
        if self.panel.active()
            && !matches!(
                command,
                Asked::Panel { .. }
                    | Asked::StopBroadcast
                    | Asked::ReturnSpeech
                    | Asked::StopDiagram
            )
        {
            return Err(WebError::BoardBusy);
        }
        self.dispatch_web(command)
    }

    fn dispatch_web(&mut self, command: api::Command) -> Outcome {
        use api::Command as Asked;
        let mut player = |current: String, change| self.change_player(&current, change);
        let touch = match command {
            Asked::OpenPanel => return self.open_panel().map(|()| Reply::Done),
            Asked::Panel { ticket, input } => return self.web_panel(ticket, input),
            Asked::ImportRoms { url } => return self.import_roms(url),
            Asked::CancelRomImport => return Ok(self.cancel_import()),
            Asked::VintageTurn(turn) => return self.vintage_turn(turn),
            Asked::VintageStatus { ticket } => return self.vintage_status(ticket),
            Asked::AuthoriseBroadcast => return self.broadcast(ShareNews::AuthoriseBroadcast),
            Asked::PrepareBroadcast {
                title,
                round,
                delay_seconds,
            } => return self.prepare_broadcast(title, round, delay_seconds),
            Asked::StopBroadcast => return self.broadcast(ShareNews::StopBroadcast),
            Asked::UseKeyboard => return self.use_keyboard(),
            Asked::Invite { white } => return self.invite_player(white),
            Asked::EndInvitation => return self.end_invitation(),
            Asked::ShareDiagram(diagram) => return self.share_diagram(diagram),
            Asked::StopDiagram => return Ok(self.stop_diagram()),
            Asked::UseBoard => return self.use_board(),
            Asked::TakeSpeech => return self.take_speech(),
            Asked::ReturnSpeech => return Ok(self.return_speech()),
            Asked::EnterMove { notation } => return self.enter_move(&notation),
            Asked::SelectPlayer { current, key } => return player(current, Select(key)),
            Asked::AddPlayer { current, name } => return player(current, Add(name)),
            Asked::RenamePlayer { current, name } => return player(current, Rename(name)),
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
            Asked::SetBook { book } => return self.set_book(&book, None),
            Asked::SetBookPlay { book, play } => return self.set_book(&book, Some(play.into())),
            Asked::TryVoice => Ok(Command::TryVoice),
            Asked::ToggleHumanTime => Ok(Command::ToggleHumanTime),
            Asked::NextVintageSpeed => Ok(Command::NextVintageSpeed),
            Asked::NextScreenOff => Ok(Command::NextScreenOff),
            Asked::NextClockAtRest => Ok(Command::NextClockAtRest),
            Asked::ToggleFavourite { program } => settings::favourite(&program),
            Asked::FlashLights => return self.flash_lights(),
            Asked::OpenWifi => available(self.services.wifi().is_some(), Command::OpenWifi),
            Asked::ForgetNetwork { ssid } => return self.forget_network(ssid),
            Asked::SignOut { account } => return self.sign_out_account(account),
            Asked::UseComputer { id } => return self.choose_computer(id),
            Asked::ForgetComputer { id } => return self.forget_computer(id),
            Asked::OpenLichess => self.open_account(),
            Asked::OpenComputers => self.open_computers(),
            Asked::OpenUpdates { revision } => self.open_updates(revision),
            Asked::CheckUpdates { revision } => self.update(revision, Command::CheckUpdates),
            Asked::VerifyItem { revision, id } => return self.verify_item(revision, id),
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
                moves,
                computers,
                compare,
                confirmed,
            } => return self.explore(trial, &fen, &moves, &computers, compare, confirmed),
            Asked::ExploreStatus { trial } => return self.exploration(trial),
            Asked::Review { trial, fen } => return self.review(trial, &fen),
            Asked::ReviewStatus { trial } => return self.verdict(trial),
            Asked::EndTrial { trial } => return self.end_trial(trial),
        };
        self.command(touch?);
        Ok(Reply::Done)
    }

    // ---- The game ----

    fn open_computers(&self) -> Result<Command, WebError> {
        available(self.services.computers().is_some(), Command::OpenComputers)
    }

    fn open_account(&self) -> Result<Command, WebError> {
        available(
            self.services.lichess().is_some(),
            Command::OpenLichessAccount,
        )
    }

    fn is_running(&self) -> Result<(), WebError> {
        if self.session.suspended() {
            Err(WebError::GamePaused)
        } else {
            Ok(())
        }
    }

    fn prepare_broadcast(&mut self, title: String, round: String, delay_seconds: u16) -> Outcome {
        if !femtochess_lichess::broadcast::valid_plan(&title, &round, delay_seconds) {
            return Err(WebError::InvalidBroadcast);
        }
        self.broadcast(ShareNews::PrepareBroadcast {
            title,
            round,
            delay_seconds,
        })
    }

    fn broadcast(&mut self, news: ShareNews) -> Outcome {
        if !matches!(news, ShareNews::StopBroadcast)
            && self.ui.broadcast_status(&self.session) != Some(BroadcastStatus::Available)
        {
            return Err(WebError::BoardBusy);
        }
        self.tell(HostEvent::Sharing(news));
        Ok(Reply::Done)
    }

    fn switch_sides(&self) -> Result<Command, WebError> {
        allowed(self.ui.switches_sides() && self.session.can_switch_sides())?;
        Ok(Command::SwitchSides)
    }

    fn move_now(&self) -> Result<Command, WebError> {
        allowed(self.ui.moves_now() && self.session.can_move_now())?;
        Ok(Command::MoveNow)
    }

    fn pause(&self) -> Result<Command, WebError> {
        self.is_running()?;
        if self.session.board_lost() && self.board.occupancy().is_none() {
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
        let keyboard = self.keyboard_active();
        self.command(Command::Start);
        if keyboard && self.keyboard_available() {
            self.use_keyboard()?;
        }
        Ok(Reply::Done)
    }

    fn play_from(&mut self, game: &Game, confirmed: Confirmation) -> Outcome {
        self.is_confirmed(confirmed)?;
        self.follow_on_board(game)?;
        let orientation = if self.board.occupancy().is_some() {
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
    fn follow_on_board(&mut self, game: &Game) -> Result<(), WebError> {
        if self.board.occupancy().is_none() {
            return Ok(());
        }
        let follow = BoardRequest::Follow(Box::new(game.current().clone()));
        if self.board.ask(follow) {
            Ok(())
        } else {
            Err(WebError::BoardDisconnected)
        }
    }

    fn flash_lights(&mut self) -> Outcome {
        if !self.board.listens() || self.session.board_lost() {
            return Err(WebError::BoardDisconnected);
        }
        self.no_game_in_progress()?;
        self.board.test_lights(self.now());
        Ok(Reply::Done)
    }

    // ---- The card ----

    fn restore_record(&mut self, staged: StagedRecord) -> Outcome {
        self.may_change_progress()?;
        if !self.records.writes() {
            return Err(WebError::NotAvailable);
        }
        if staged.shared()
            && self
                .ui
                .local_players()
                .is_some_and(|p| p.active != femtochess_ui_model::LocalPlayer::FIRST)
        {
            return Err(WebError::NotAvailable);
        }
        match staged.commit(self.records.personal().ok_or(WebError::TemporaryGuest)?)? {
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
        self.web.incomplete.remove(set);
        let mut installed = self.ui.installed_programs().to_vec();
        for &program in engines::rom_programs() {
            if rom::archive_set(program) == set && !installed.iter().any(|id| id == program) {
                installed.push(program.to_string());
            }
            for &module in cartridge::options(program) {
                if rom::archive_set(module) == set {
                    self.web.cartridges.insert(module);
                }
            }
        }
        let offered = rom_cache::Offered {
            programs: installed,
            modules: self.web.cartridges.clone(),
            ..Default::default()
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
