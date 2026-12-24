//! Bridge between the HTTP worker and the same commands used by the touchscreen.
use super::*;
use femtochess_core::{
    game::Game,
    preferences::{CADENCES, ColorChoice, TutorLevel},
    shakmaty::{Chess, EnPassantMode, fen::Fen},
    vintage::PROGRAMS,
};
use femtochess_retro::{cartridge, rom};
use femtochess_web::{PORT, Server};
use serde_json::{Value, json};
use ui_model::text;

impl App {
    pub(super) fn toggle_web(&mut self) {
        self.web_lights = Duration::ZERO;
        if self.web.take().is_some() {
            self.ui.web_status(None, None, false);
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
        let server = ip.and_then(|ip| {
            Server::start(ip, PORT, self.card.then(|| self.files.root().to_path_buf())).ok()
        });
        self.ui.web_status(
            server.as_ref().map(|s| s.address.as_str()),
            server.as_ref().and_then(Server::pairing_code),
            server.is_none(),
        );
        self.web = server;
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
        if server.pairing_code().is_none() {
            self.ui
                .web_status(Some(&server.address), server.paired().then_some(""), false);
        }
        if let Some(mut request) = server.next_request() {
            if let Some(record) = request.restore.take() {
                request.respond(self.restore_record(record).unwrap_or_default());
                return;
            }
            let value = self
                .browser_action(&request.action, request.spectator)
                .unwrap_or_default();
            request.respond(value);
        }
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
        match staged.commit().ok()? {
            RecordData::Settings(prefs) => {
                self.ui.restore_preferences(*prefs);
                self.apply_preferences();
            }
            RecordData::Rating(rating) => self.ui.restore_rating(rating),
            RecordData::Puzzles(progress) => self.ui.restore_puzzles(progress),
            RecordData::Openings(progress) => self.ui.restore_openings(progress),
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
            "running":s.clock().running().map(|c|if c==Color::White{0}else{1}),
            "timed":s.clock().timed(),"phase":phase,"paused":s.suspended(),
            "opening":self.ui.opening(s).map(|o|format!("{} · {}",o.eco,o.name)),
            "last":g.last_san().map(|s|s.to_string()),"opponent":self.opponent,
            "human":if s.human()==Color::White{0}else{1},"online":s.remote(),"guest":guest,
            "result":match s.phase(){Phase::Over(end)=>pgn::result(Some(end)),_=>"*"},
        });
        if let Some(m) = g.moves().last() {
            data["highlight"] = json!([m.from().map(|sq| sq.to_string()), m.to().to_string()]);
        }
        if !guest {
            data["switchSides"] = json!(self.ui.switches_sides() && s.can_switch_sides());
            data["moveNow"] = json!(self.ui.moves_now() && s.phase() == Phase::EngineThinking);
            data["connected"] = json!(!s.board_lost());
            data["actual"] = json!(s.actual_board().map(ToString::to_string));
            data["expected"] = json!(s.expected_board().to_string());
            data["pending"] = json!(match s.phase() {
                Phase::EngineMoveToPlay(m) =>
                    Some(SanPlus::from_move(g.current().clone(), m).to_string()),
                _ => None,
            });
            if !s.remote() {
                data["lines"] = json!(self.ui.engine_lines(s));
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
                self.ui
                    .set_vintage_modules(engines::vintage_modules(&offered));
                self.ui.set_vintages(offered.programs);
                return Some(json!(true));
            }
            "settings" => return Some(self.web_settings()),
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
            || a["id"].as_u64() != Some(self.session.game_id())
            || a["ply"].as_u64() != Some(self.session.game().ply_count() as u64)
            || a["position"].as_str()
                != Some(
                    &Fen::from_position(self.session.game().current(), EnPassantMode::Always)
                        .to_string(),
                )
        {
            return None;
        }
        let now = self.now();
        let command = match op {
            "undo" if !self.session.suspended() => Command::Undo,
            "switch" if self.ui.switches_sides() && self.session.can_switch_sides() => {
                Command::SwitchSides
            }
            "now" if self.ui.moves_now() && self.session.phase() == Phase::EngineThinking => {
                Command::MoveNow
            }
            "pause" if !self.session.suspended() && !self.session.board_lost() => {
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
            "updates" => Command::OpenUpdates,
            "check" => Command::CheckUpdates,
            "start" if !self.session.suspended() => {
                let opponent = match a["engine"].as_str()? {
                    "HumanLike" => Opponent::HumanLike,
                    "Strong" => Opponent::Strong,
                    "Vintage" => Opponent::Vintage,
                    _ => return None,
                };
                if !self.ui.offered().contains(&opponent) {
                    return None;
                }
                let color = match a["color"].as_str()? {
                    "White" => ColorChoice::White,
                    "Black" => ColorChoice::Black,
                    "Random" => ColorChoice::Random,
                    _ => return None,
                };
                let elo = u32::try_from(a["elo"].as_u64()?).ok()?.clamp(600, 2600);
                let mut actions = vec![
                    Command::OpenNewGame,
                    Command::Opponent(opponent),
                    Command::Color(color),
                ];
                if opponent == Opponent::HumanLike {
                    actions.push(Command::SetElo(elo))
                }
                if opponent == Opponent::Vintage {
                    let set = a["vintage"].as_str()?;
                    if !self.ui.installed_programs().iter().any(|v| v == set) {
                        return None;
                    }
                    let index = PROGRAMS.iter().position(|m| m.set == set)?;
                    let level = u8::try_from(a["level"].as_u64()?).ok()?;
                    if !(1..=preferences::vintage_levels(set).len().max(1))
                        .contains(&usize::from(level))
                    {
                        return None;
                    }
                    actions.extend([Command::OpenVintagePicker, Command::PickVintage(index)]);
                    let module = match a["module"].as_str().unwrap_or("auto") {
                        "auto" => "auto",
                        "none" => "none",
                        name => cartridge::options(set)
                            .iter()
                            .copied()
                            .find(|&m| m == name && self.cartridges.contains(m))?,
                    };
                    actions.push(Command::WebLevel(level, module));
                }
                if let Some(index) = a["cadence"].as_u64() {
                    let (mode, i) = CADENCES
                        .iter()
                        .enumerate()
                        .flat_map(|(m, c)| (0..c.len()).map(move |i| (m, i)))
                        .nth(index as usize)?;
                    actions.extend([
                        Command::OpenClock,
                        Command::ClockMode(mode),
                        Command::PickClock(i),
                    ]);
                }
                self.ui.show_web_game();
                for cmd in actions {
                    self.command(cmd)
                }
                Command::Start
            }
            "position" | "analyse" if !self.session.suspended() => {
                let pos: Chess = val()?
                    .parse::<Fen>()
                    .ok()?
                    .into_position(CastlingMode::Standard)
                    .ok()?;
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
                if game.end().is_some() {
                    return None;
                }
                let effects = if op == "analyse" {
                    if !self.ui.offered().contains(&Opponent::Strong) {
                        return None;
                    }
                    self.session
                        .analyse_from(&game, game.ply_count(), self.session.facing(), now)
                } else {
                    self.session.play_on(
                        &game,
                        game.current().turn(),
                        self.session.orientation(),
                        femtochess_core::commands::Mode::Normal,
                        now,
                    )
                };
                self.ui.show_web_game();
                self.run(effects);
                return Some(json!(true));
            }
            _ => return None,
        };
        self.command(command);
        Some(json!(true))
    }
}
