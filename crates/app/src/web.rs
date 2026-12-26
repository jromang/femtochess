//! Bridge between the HTTP worker and the same commands used by the touchscreen.
use super::{
    App, BoardRequest, CastlingMode, Color, Command, Duration, Files, Opponent, Phase, Position,
    SanPlus, SoundLevel, Speak, UciMove, UpdateState, engines, pgn, preferences, repertoire,
    rom_cache, ui_model, zones,
};
use femtochess_core::{
    game::Game,
    preferences::{CADENCES, TutorLevel},
    shakmaty::{Chess, EnPassantMode, fen::Fen},
    vintage::PROGRAMS,
};
use femtochess_retro::{cartridge, rom};
use femtochess_web::{Request, Server};
use serde_json::{Value, json};
use ui_model::{Found, HostEvent, Restored, WebNews, text};

/// Use the same legality checks for preview, play and analysis.
pub(super) fn diagram(fen: &str) -> Option<Chess> {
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

    /// Does what a browser asks, as far as it may, and answers it: null when it is refused.
    pub fn answer_web(&mut self, mut request: Request) {
        let answer = if let Some(record) = request.restore.take() {
            self.restore_record(record)
        } else if let Some(tree) = request.opening.take() {
            self.start_web_opening(&request.action, tree)
        } else {
            self.browser_action(&request.action, request.spectator)
        };
        request.respond(answer.unwrap_or_default());
    }

    fn restore_record(&mut self, staged: femtochess_web::StagedRecord) -> Option<Value> {
        use femtochess_web::RecordData;
        if !self.card
            || self.scripted
            || self.session.remote()
            || !self.ui.can_restore(&self.session)
        {
            return None;
        }
        match staged.commit(&mut self.files).ok()? {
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
        Some(json!(true))
    }

    fn web_state(&self, guest: bool) -> Value {
        let s = &self.session;
        let g = s.game();
        let now = self.now();
        let remaining = |c| s.clock().remaining(c, now).as_millis() as u64;
        let phase = match s.phase() {
            Phase::WaitingForStart => "waiting",
            Phase::HumanToMove => "turn",
            Phase::EngineThinking => "thinking",
            Phase::EngineMoveToPlay(_) => "move",
            Phase::Replayed => "end",
            Phase::Over(_) => "end",
        };
        let mut data = json!({
            "id":s.game_id(),"ply":g.ply_count(),"fen":Fen::from_position(g.current(),EnPassantMode::Always).to_string(),
            "clock":[remaining(Color::White),remaining(Color::Black)],
            "running":s.clock().running().map(|c|i32::from(c != Color::White)),
            "timed":s.clock().timed(),"phase":phase,"paused":s.suspended(),
            "opening":self.ui.opening(s).map(|o|format!("{} · {}",o.eco,o.name)),
            "last":g.last_san().map(|s|s.to_string()),"opponent":self.opponent,
            "human":i32::from(s.human() != Color::White),"online":s.remote(),"guest":guest,
            "result":match s.phase(){Phase::Over(end)=>pgn::result(Some(end)),_=>"*"},
        });
        if let Some(m) = g.moves().last() {
            data["highlight"] = json!([m.from().map(|sq| sq.to_string()), m.to().to_string()]);
        }
        if !guest {
            data["switchSides"] = json!(self.ui.switches_sides() && s.can_switch_sides());
            data["moveNow"] = json!(self.ui.moves_now() && s.phase() == Phase::EngineThinking);
            data["connected"] = json!(self.occupancy.is_some() || !s.board_lost());
            if let Some(fields) = &self.occupancy {
                // Sentio always uses White at the bottom, a8 through h1.
                data["occupied"] = json!(
                    fields
                        .iter()
                        .map(|&v| if v { '1' } else { '0' })
                        .collect::<String>()
                );
            } else if !s.board_lost() {
                data["actual"] = json!(s.actual_board().map(ToString::to_string));
            }
            data["expected"] = json!(s.expected_board().to_string());
            data["pending"] = json!(match s.phase() {
                Phase::EngineMoveToPlay(m) =>
                    Some(SanPlus::from_move(g.current().clone(), m).to_string()),
                _ => None,
            });
            if !s.remote() {
                data["lines"] = json!(self.ui.engine_lines(s));
                data["reviewReady"] = json!(self.review_ready());
                data["practiceReady"] = json!(self.practice_ready());
            }
        }
        data
    }

    fn web_settings(&self) -> Value {
        let p = self.ui.preferences();
        let lang = self.ui.language();
        let mut data = json!({
            "lights":self.board_requests.is_some() && !self.session.board_lost() && !self.ui.game_in_progress(&self.session),
            "wifi":self.wifi.is_some(),"lichess":self.lichess.is_some(),"uci":self.computers.is_some(),
            "version":self.version(),"language":lang.code(),"card":self.card,"audio":self.capabilities.audio_out,
            "free":self.files.free_space().ok(),"sound":format!("{:?}",p.sound),"talk":format!("{:?}",p.speak),
            "voices":self.ui.voice_choices(),"voice":self.ui.voice_index(),"zone":p.time_zone,
            "tutor":p.tutor.name(),"elo":p.elo,"color":format!("{:?}",p.color),"engine":format!("{:?}",p.opponent),
            "vintage":p.vintage,"module":p.vintage_module,"level":p.vintage_level,"favorites":p.vintage_favourites,
            "engines":self.ui.offered().iter().map(|e|format!("{e:?}")).collect::<Vec<_>>(),
        });
        data["clockKeys"] = json!(
            CADENCES
                .iter()
                .flat_map(|group| group.iter().map(femtochess_core::clock::Cadence::text))
                .collect::<Vec<_>>()
        );
        data["clock"] = json!(p.cadence.text());
        data["voicePacks"] = json!(self.ui.voice_packs());
        data["bookFiles"] = json!(self.ui.books().iter().map(|b| &b.file).collect::<Vec<_>>());
        data["profiles"] = self.profile_list();
        data["updates"] = json!(self.ui.update_summary());
        data["zones"] = json!(zones::ZONES.iter().map(|z| z.name).collect::<Vec<_>>());
        data["books"] = json!(self.ui.books().iter().map(|b| &b.name).collect::<Vec<_>>());
        data["book"] = json!(p.book.as_deref().and_then(|b| self.ui.books().position(b)));
        data["cadences"] = json!(
            CADENCES
                .iter()
                .flat_map(|group| group.iter())
                .map(|c| text::cadence(lang, c))
                .collect::<Vec<_>>()
        );
        data["cadence"] = json!(
            CADENCES
                .iter()
                .flat_map(|group| group.iter())
                .position(|c| c == &p.cadence)
        );
        data["humanTime"] = json!(p.human_time);
        data["speed"] = json!(p.vintage_speed.name());
        data["display"] = json!([p.clock_at_rest, p.screen_off]);
        data["network"] = json!(self.web.as_ref().map(|s| &s.address));
        data
    }

    /// Share the touchscreen's release plan. Only the device can confirm a restart.
    fn web_updates(&mut self, op: &str, a: &Value) -> Option<Value> {
        if self.session.remote() || self.ui.phone_mode() {
            return None;
        }
        let lang = a["lang"]
            .as_str()
            .and_then(ui_model::Language::from_code)
            .unwrap_or_else(|| self.ui.language());
        let view = self.ui.updates_view_in(&self.session, lang);
        let enabled = self.capabilities.wifi && self.updates.is_some();
        let change = enabled && self.ui.update_idle() && !self.ui.game_in_progress(&self.session);
        let open = !self.ui.game_in_progress(&self.session)
            && !matches!(self.ui.update_state(), UpdateState::Installing);
        let action = |command| {
            view.actions
                .iter()
                .find(|act| enabled && act.command == command)
                .map(|act| &act.label)
        };
        let revision = self.ui.update_revision();
        if op == "updateStatus" {
            // Keep the response small even for a release with many optional items.
            const PAGE: usize = 12;
            let page = usize::try_from(a["value"].as_u64().unwrap_or_default())
                .ok()?
                .min(view.rows.len().saturating_sub(1) / PAGE);
            let rows = view
                .rows
                .iter()
                .skip(page * PAGE)
                .take(PAGE)
                .map(|row| {
                    let offer = match row.command {
                        Some(Command::ToggleOffer(i)) => Some(i),
                        _ => None,
                    };
                    json!({"label":row.label,"value":row.value,"offer":offer,"selected":row.ticked})
                })
                .collect::<Vec<_>>();
            return Some(json!({
                "revision":revision, "version":self.version(), "enabled":enabled,
                "headline":view.headline, "text":view.text, "problem":view.problem,
                "progress":view.progress, "checking":matches!(self.ui.update_state(),UpdateState::Checking),
                "ready":matches!(self.ui.update_state(),UpdateState::Ready { .. }),
                "page":page,"pages":view.rows.len().div_ceil(PAGE), "rows":rows,
                "choose":change, "open":open, "check":action(Command::CheckUpdates),
                "download":action(Command::DownloadUpdate),"cancel":action(Command::CancelUpdate),
            }));
        }
        // A recheck or a choice on another screen invalidates even the same row number.
        if a["revision"].as_u64() != Some(u64::from(revision)) {
            return None;
        }
        let command = match op {
            "updates" if open => Command::OpenUpdates,
            "check" if action(Command::CheckUpdates).is_some() => Command::CheckUpdates,
            "downloadUpdate" if action(Command::DownloadUpdate).is_some() => {
                Command::DownloadUpdate
            }
            "cancelUpdate" if action(Command::CancelUpdate).is_some() => Command::CancelUpdate,
            "updateChoice" if change => {
                let index = usize::try_from(a["value"].as_u64()?).ok()?;
                let toggle = Command::ToggleOffer(index);
                let row = view.rows.iter().find(|row| row.command == Some(toggle))?;
                if row.ticked? == a["selected"].as_bool()? {
                    return Some(json!(true));
                }
                toggle
            }
            _ => return None,
        };
        self.command(command);
        Some(json!(true))
    }

    fn current_game(&self, a: &Value) -> bool {
        a["id"].as_u64() == Some(self.session.game_id())
            && a["ply"].as_u64() == Some(self.session.game().ply_count() as u64)
            && a["position"].as_str()
                == Some(
                    &Fen::from_position(self.session.game().current(), EnPassantMode::Always)
                        .to_string(),
                )
    }

    pub(super) fn start_web_opening(&mut self, a: &Value, tree: repertoire::Tree) -> Option<Value> {
        if !self.card
            || !self.practice_ready()
            || !self.ui.can_restore(&self.session)
            || !self.current_game(a)
            || a["confirmed"] != true
            || a["paused"].as_bool() != Some(self.session.suspended())
        {
            return None;
        }
        let side = a["side"].as_str()?.parse().ok()?;
        let name = a["value"].as_str()?.into();
        self.tell(HostEvent::Web(WebNews::Opening {
            name,
            lines: tree,
            side,
        }));
        self.command(Command::NextLine);
        self.ui.opening_line()?;
        self.save_repertoires();
        Some(json!(true))
    }

    #[expect(clippy::too_many_lines, reason = "to be split by #293")]
    pub(super) fn browser_action(&mut self, a: &Value, guest: bool) -> Option<Value> {
        let op = a["op"].as_str()?;
        if op == "state" {
            return Some(self.web_state(guest));
        }
        if guest {
            return None;
        }
        let n = || usize::try_from(a["value"].as_u64()?).ok();
        let val = || a["value"].as_str();
        match op {
            "editOpening" => {
                return Some(json!(
                    self.card && !self.session.remote() && self.ui.can_restore(&self.session)
                ));
            }
            "progress" => {
                if self.session.remote() {
                    return None;
                }
                let e = self.ui.estimate();
                // The estimate keeps newest-first changes between rounded ratings.
                let mut elo = i64::from(e.elo().unwrap_or_default());
                let mut history: Vec<_> = e
                    .last
                    .iter()
                    .take(10)
                    .map(|g| {
                        let after = elo;
                        elo -= i64::from(g.change);
                        after
                    })
                    .collect();
                history.reverse();
                let puzzles = self.ui.puzzle_progress().map(|p| {
                    json!({
                        "elo":p.rating.rating.round() as u32, "solved":p.solved,
                        "failed":p.failed, "streak":p.streak, "history":p.history
                    })
                });
                return Some(
                    json!({"elo":e.elo(),"games":e.games,"provisional":e.provisional(),
                    "history":history, "puzzles":puzzles}),
                );
            }
            "idle" => {
                return Some(json!(
                    self.card
                        && !self.session.remote()
                        && !self.ui.game_in_progress(&self.session)
                        && self.ui.update_idle()
                ));
            }
            "refresh" => {
                let name = val()?;
                let mut installed = self.ui.installed_programs().to_vec();
                for &program in engines::rom_programs() {
                    if femtochess_retro::rom::archive_set(program) == name
                        && !installed.iter().any(|id| id == program)
                    {
                        installed.push(program.to_string());
                    }
                }
                for &host in engines::rom_programs() {
                    for &set in cartridge::options(host) {
                        if rom::archive_set(set) == name {
                            self.cartridges.insert(set);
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
                return Some(json!(true));
            }
            "validatePosition" if !self.session.remote() && !self.ui.phone_mode() => {
                return Some(json!(diagram(val()?).is_some()));
            }
            "settings" => return Some(self.web_settings()),
            "updateStatus" => return self.web_updates(op, a),
            "pgn" => return (!self.session.remote()).then(|| json!(self.game_pgn())),
            "levels" => {
                let set = val()?;
                if !self.ui.installed_programs().iter().any(|v| v == set) {
                    return None;
                }
                let levels = preferences::vintage_levels(set)
                    .iter()
                    .enumerate()
                    .map(|(i, l)| text::vintage_level(self.ui.language(), (i + 1) as u8, l.pace))
                    .collect::<Vec<_>>();
                return Some(json!(levels));
            }
            "vintage" => {
                let offset = n()?;
                let sets = self.ui.installed_programs();
                let programs = PROGRAMS.iter().enumerate().skip(offset).take(32);
                return Some(Value::Array(
                    programs
                        .map(|(i, m)| {
                            let modules = cartridge::options(m.set)
                                .iter()
                                .copied()
                                .filter(|set| self.cartridges.contains(set))
                                .collect::<Vec<_>>();
                            json!({
                                "index":i,"id":m.set,"archive":rom::archive_set(m.set),
                                "name":text::vintage_name(m.set),"maker":m.maker,
                                "year":m.year,"elo":m.elo,"author":m.author,
                                "installed":sets.iter().any(|name|name==m.set),
                                "levels":preferences::vintage_levels(m.set).len(),"modules":modules,
                            })
                        })
                        .collect(),
                ));
            }
            _ => (),
        }
        if self.session.remote()
            || self.ui.phone_mode()
            || self.session.interrupted_offer().is_some()
            || !self.current_game(a)
        {
            return None;
        }
        let now = self.now();
        let command = match op {
            "explore" | "reviewPosition" | "exploreStatus" | "endExplore" => {
                return self.variation_action(op, a);
            }
            "undo" if !self.session.suspended() => Command::Undo,
            "switch" if self.ui.switches_sides() && self.session.can_switch_sides() => {
                Command::SwitchSides
            }
            "now" if self.ui.moves_now() && self.session.phase() == Phase::EngineThinking => {
                Command::MoveNow
            }
            "practice"
                if self.practice_ready()
                    && a["confirmed"] == true
                    && a["paused"].as_bool() == Some(self.session.suspended()) =>
            {
                if !self.session.suspended() {
                    self.command(Command::OpenSetup);
                }
                if !self.session.suspended() {
                    return None;
                }
                self.session.require_position_on_resume();
                return Some(json!(true));
            }
            "pause"
                if !self.session.suspended()
                    && (!self.session.board_lost() || self.occupancy.is_some()) =>
            {
                Command::OpenSetup
            }
            "resume" if self.session.suspended() => Command::CloseSetup,
            "zone" => {
                Command::PickTimeZone(zones::ZONES.iter().position(|z| Some(z.name) == val())?)
            }
            "language" => Command::SetLanguage(ui_model::Language::from_code(val()?)?),
            "tutor" => Command::SetTutor(*TutorLevel::ALL.get(n()?)?),
            "sound" => Command::SetSound(
                *[SoundLevel::Off, SoundLevel::Essential, SoundLevel::All].get(n()?)?,
            ),
            "voice" if n()? <= self.ui.voice_choices().len() => {
                Command::SetVoice(if n()? == 0 { None } else { Some(n()? - 1) })
            }
            "speak" if n()? <= 1 => Command::SetSpeak(if n()? == 0 {
                Speak::Opponent
            } else {
                Speak::Both
            }),
            "sample" => Command::TryVoice,
            "time" => Command::ToggleHumanTime,
            "speed" => Command::NextVintageSpeed,
            "screen" => Command::NextScreenOff,
            "rest" => Command::NextClockAtRest,
            "favorite" if n()? < PROGRAMS.len() => Command::ToggleFavourite(n()?),
            "book" if n()? < self.ui.books().len() => {
                self.command(Command::OpenBooks);
                self.command(Command::BooksPage(n()? / 8));
                Command::PickBook(n()? % 8)
            }
            "lights"
                if self.board_requests.is_some()
                    && !self.session.board_lost()
                    && !self.ui.game_in_progress(&self.session) =>
            {
                self.web_lights = now + Duration::from_secs(3);
                return Some(json!(true));
            }
            "wifi" if self.wifi.is_some() => Command::OpenWifi,
            "lichess" if self.lichess.is_some() => Command::OpenLichessAccount,
            "computers" if self.computers.is_some() => Command::OpenComputers,
            "updates" | "check" | "downloadUpdate" | "cancelUpdate" | "updateChoice" => {
                return self.web_updates(op, a);
            }
            "saveProfile" | "deleteProfile" => return self.edit_profile(a),
            "start" if !self.session.suspended() => {
                let profile = self.web_profile(a, "Play")?;
                self.tell(HostEvent::Web(WebNews::Play(Box::new(profile))));
                Command::Start
            }
            "position" | "analyse"
                if a["confirmed"] == true
                    && a["paused"].as_bool() == Some(self.session.suspended()) =>
            {
                let pos = diagram(val()?)?;
                let mut game = Game::from_position(pos);
                // Replaying the main line preserves castling, repetition and move
                // history. A diagram without a move list starts a fresh game.
                if let Some(line) = a.get("moves") {
                    for uci in line.as_str()?.split_ascii_whitespace() {
                        if game.ply_count() >= 512 {
                            return None;
                        }
                        let mv = uci.parse::<UciMove>().ok()?.to_move(game.current()).ok()?;
                        if !game.play(mv) {
                            return None;
                        }
                    }
                }
                if game.end().is_some()
                    || (op == "analyse" && !self.ui.offered().contains(&Opponent::Strong))
                {
                    return None;
                }
                if self.occupancy.is_some() {
                    self.board_requests
                        .as_ref()?
                        .send(BoardRequest::Follow(Box::new(game.current().clone())))
                        .ok()?;
                }
                let effects = if op == "analyse" {
                    self.session
                        .analyse_from(&game, game.ply_count(), self.session.facing(), now)
                } else {
                    self.session.play_on(
                        &game,
                        game.current().turn(),
                        if self.occupancy.is_some() {
                            femtochess_core::board::Orientation::WhiteBottom
                        } else {
                            self.session.orientation()
                        },
                        femtochess_core::commands::Mode::Normal,
                        now,
                    )
                };
                self.tell(HostEvent::Web(WebNews::Game));
                self.run(effects);
                return Some(json!(true));
            }
            _ => return None,
        };
        self.command(command);
        Some(json!(true))
    }
}
