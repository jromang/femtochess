//! The screens' one door: what the host tells them is a [`HostEvent`], what they ask of it a
//! [`HostEffect`]. [`Ui::on`] reads no file, waits for nothing and knows no time but the one it is
//! told: what is on the card is asked for with an effect, and its answer is an event.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use femtochess_core::books::Books;
use femtochess_core::commands::BoardCommand;
use femtochess_core::estimate::Estimate;
use femtochess_core::openings::Openings;
use femtochess_core::preferences::Preferences;
use femtochess_core::repertoire::{Progress as Repertoires, Tree as Lines};
use femtochess_core::session::{Effect, FinishedGame, Session};
use femtochess_core::shakmaty::{Color, Move, Square};
use femtochess_core::{puzzle, session};
use femtochess_engines::Analysis;
use femtochess_platform::{Capabilities, Recovery, TimeSource};
use femtochess_puzzles::Puzzle;

use crate::{
    Aloud, Applied, BookNews, BookRequest, CardVoice, Command, ComputerEvent, ComputerRequest,
    GamesNews, GamesRequest, Language, LichessEvent, Listening, OnlineRequest, PlayingProfile,
    Power, RepertoireNews, RepertoireRequest, TreeNews, TreeRequest, Ui, UpdateRequest,
    UpdateState, VintageModule, VoiceNews, WifiRequest, WifiState, tutor,
};

/// What happened, for the screens.
#[derive(Debug)]
pub enum HostEvent {
    Battery(femtochess_platform::battery::Battery),
    /// A touch on the screen, or a paired browser's choice.
    Command(Command),
    /// A setting asked for on the board ([`session::Effect::Command`]).
    BoardCommand(BoardCommand),
    /// The session was told what the board shows.
    BoardRead,
    /// Time passed, and the session was told.
    Tick,
    /// The screen was touched, or a piece moved: the clock at rest goes.
    Activity,
    /// The wall clock's time (UTC, `None` while unknown) and where it came from.
    Time {
        utc: Option<u64>,
        source: Option<TimeSource>,
    },
    /// What the device has, as it starts and when it changes.
    Capabilities(Capabilities),
    /// The player's move of an online game ([`session::Effect::SendMove`]).
    SendMove(Move),
    /// A game ended, or was left for a new one ([`session::Effect::GameFinished`]).
    GameOver(Box<FinishedGame>),
    /// The game is about to be saved: the tutor's verdicts on its last moves are wanted.
    Saving,
    /// What was found as the device started.
    Found(Found),
    /// Files of the player's on the card were damaged: the copies kept beside them.
    Damaged(Vec<String>),
    /// The last start crashed: why, and what this one does about it.
    Recovered(Box<Recovery>),
    /// What was kept is back: at the start, or a copy the player restored.
    Restored(Restored),
    Engine(EngineNews),
    Network(NetworkNews),
    Update(UpdateNews),
    /// Whether an e-board answers.
    BoardLink(bool),
    /// The e-board shows the game that the player's voice led ([`Ui::led_by_voice`]).
    BoardAgrees,
    /// The answers to [`HostEffect::Listen`].
    Voice(VoiceNews),
    Phone(PhoneNews),
    Web(WebNews),
    Profiles(ProfileNews),
    Players(crate::LocalPlayers),
    Sharing(crate::ShareNews),
    /// The answer to [`HostEffect::Games`].
    Games(GamesNews),
    /// The answer to [`HostEffect::Repertoire`].
    Repertoire(RepertoireNews),
    /// The answer to [`HostEffect::ReadBook`].
    Book(BookNews),
    /// The answer to [`HostEffect::ReadTree`].
    Tree(TreeNews),
    /// The answer to [`HostEffect::PickPuzzle`]: none when no puzzle is as asked.
    Puzzle(Option<Puzzle>),
}

/// What the card and the build give the screens to choose from.
#[derive(Debug)]
pub enum Found {
    /// The languages whose voice commands are on the card, by their codes.
    VoiceCommands(Vec<String>),
    /// The opening books, as `books.ini` lists them.
    Books(Books),
    /// The voices, by their packs' names: the settings offer the language's.
    Voices(Vec<CardVoice>),
    /// The historical programs this board can play: Turochamp and MicroChess, and the machines
    /// whose ROMs are on the card. The picker lists only these, but on a maker's list, where the
    /// others follow, greyed; chosen, New game says how to add their ROM.
    Vintages(Vec<String>),
    /// The verified cartridges of these machines.
    VintageModules(Vec<VintageModule>),
    /// The openings' names.
    Openings(Openings),
    /// The opening tree, and what it holds.
    Tree(femtochess_otree::Header),
    /// The puzzles, and how the player does in them ([`Ui::first_guess`] before the first one).
    Puzzles(puzzle::Progress),
    /// Whether Maia's weights are there: the human-like opponent is Maia (else the provisional
    /// engine).
    Maia(bool),
    /// The firmware's version, which the settings show.
    Firmware(String),
    /// The language forced for this run, over the preferences'.
    Language(Language),
    /// The delay before the clock at rest forced for this run, over the preferences'.
    RestAfter(Option<Duration>),
}

/// What is kept from a start to the next.
#[derive(Debug)]
pub enum Restored {
    Preferences(Box<Preferences>),
    Rating(Estimate),
    Puzzles(puzzle::Progress),
    Openings(Repertoires),
}

/// The engines' news. Those of a position the board has left change nothing.
#[derive(Debug)]
pub enum EngineNews {
    /// Gaia starts on a new position ([`session::Effect::Analyze`]).
    Analysing {
        id: u64,
    },
    Analysis {
        id: u64,
        analysis: Analysis,
    },
    /// The hint asked for.
    Hint {
        id: u64,
        best: Move,
    },
    /// What the tutor's engines, or the opponent's search, see of a position of the game.
    Tutor(tutor::News),
}

/// The network's.
#[derive(Debug)]
pub enum NetworkNews {
    Wifi(WifiState),
    /// The cable's address, while it is plugged in; `radio`: the device has Wi-Fi too.
    Ethernet {
        ip: Option<Ipv4Addr>,
        radio: bool,
    },
    Lichess(LichessEvent),
    Computers(ComputerEvent),
}

/// The updates'.
#[derive(Debug)]
pub enum UpdateNews {
    /// A request was sent to the service, which has said nothing yet.
    Asked(UpdateRequest),
    State(UpdateState),
    /// The device runs a new firmware, of this version.
    Updated(String),
    /// The new firmware could not be installed: the board refused its image before writing it,
    /// or went back to the firmware before it.
    NotInstalled,
}

/// A phone app's.
#[derive(Debug)]
pub enum PhoneNews {
    /// The local game is suspended while the app uses the board.
    Connected,
    Disconnected,
    /// The squares the app asks to light (from, then to, for a move); none to clear them.
    Lights(Vec<Square>),
}

/// FemtoChess Web's.
#[derive(Debug)]
pub enum WebNews {
    Access(crate::WebAccess),
    AccessNotSaved,
    Confirm(crate::ConnectionChange),
    Closed,
    /// The device has no address on the network.
    NoAddress,
    /// Its page's address, and the code to pair a browser; an empty one once a browser is.
    Open {
        url: String,
        code: Option<String>,
    },
    /// The device has an address, but the server did not start.
    NotStarted {
        ip: IpAddr,
        why: String,
    },
    /// A browser changed the game: it shows.
    Game,
    /// A browser prepares a game: New game shows, as this profile sets it.
    Play(Box<PlayingProfile>),
    /// A browser's file of openings, to be trained from this side.
    Opening {
        name: String,
        lines: Lines,
        side: Color,
    },
}

/// The playing profiles', which the host keeps.
#[derive(Debug)]
pub enum ProfileNews {
    Kept(Vec<PlayingProfile>),
    NotSaved,
}

/// What the host is to do, in the order it is given.
#[derive(Clone, Debug)]
pub enum HostEffect {
    SelectPlayer(crate::LocalPlayer),
    KeepSharing(crate::ShareSetting),
    KeepWebAccess(crate::WebAccess),
    /// The next start is the voice recorder's (a restart follows).
    VoiceRecorder,
    /// The board asked to be switched off or restarted.
    Power(Power),
    /// The time set by hand, for the wall clock: seconds since 1970, UTC.
    SetClock(u64),
    /// The preferences changed: apply them (engine level, sounds) and keep them. Before the
    /// session's effects: a new game's first search goes to its opponent, at its level.
    Preferences,
    /// The session's.
    Session(Effect),
    Online(OnlineRequest),
    Wifi(WifiRequest),
    Computers(ComputerRequest),
    Update(UpdateRequest),
    /// The player said yes to the firmware downloaded: install it, then restart.
    Install,
    /// Say a sample move with the voice.
    TryVoice,
    /// Read a position in the opening book trained: the answer is [`HostEvent::Book`].
    ReadBook(BookRequest),
    /// Read a position in the card's opening tree: the answer is [`HostEvent::Tree`], without
    /// moves when it cannot be read.
    ReadTree(TreeRequest),
    /// Pick one of the card's puzzles: the answer is [`HostEvent::Puzzle`].
    PickPuzzle(femtochess_puzzles::Request),
    /// Keep the player's progress in the puzzles ([`Ui::puzzle_progress`]).
    KeepPuzzles,
    /// For the card: its answer is [`HostEvent::Games`].
    Games(GamesRequest),
    /// For the card: its answer is [`HostEvent::Repertoire`].
    Repertoire(RepertoireRequest),
    /// Keep the player's progress in their openings ([`Ui::repertoires`]).
    KeepOpenings,
    /// Keep the player's rating by their games ([`Ui::estimate`]), which Maia plays against.
    KeepRating,
    /// Who played the game over changed: save it again.
    SaveAgain,
    /// For the microphones: the answers are [`HostEvent::Voice`].
    Listen(Listening),
    /// Say with the voice what the player asked for.
    SayAloud(Aloud),
    /// Say the tutor's verdict with the voice.
    Say(tutor::Said),
}

impl From<Applied> for Vec<HostEffect> {
    fn from(applied: Applied) -> Vec<HostEffect> {
        let flag = |set: bool, effect| set.then_some(effect);
        let mut effects = Vec::new();
        effects.extend(flag(applied.voice_recorder, HostEffect::VoiceRecorder));
        effects.extend(applied.power.map(HostEffect::Power));
        effects.extend(applied.set_clock.map(HostEffect::SetClock));
        effects.extend(flag(applied.preferences_changed, HostEffect::Preferences));
        effects.extend(applied.effects.into_iter().map(HostEffect::Session));
        effects.extend(applied.listening.map(HostEffect::Listen));
        effects.extend(applied.aloud.map(HostEffect::SayAloud));
        effects.extend(applied.tree.map(HostEffect::ReadTree));
        effects.extend(applied.book.map(HostEffect::ReadBook));
        effects.extend(applied.puzzle.map(HostEffect::PickPuzzle));
        effects.extend(applied.online.into_iter().map(HostEffect::Online));
        effects.extend(applied.wifi.into_iter().map(HostEffect::Wifi));
        effects.extend(applied.computers.into_iter().map(HostEffect::Computers));
        effects.extend(applied.update.into_iter().map(HostEffect::Update));
        effects.extend(flag(applied.install, HostEffect::Install));
        effects.extend(flag(applied.try_voice, HostEffect::TryVoice));
        effects.extend(flag(applied.puzzles_changed, HostEffect::KeepPuzzles));
        effects.extend(applied.games.map(HostEffect::Games));
        effects.extend(applied.player.map(HostEffect::SelectPlayer));
        effects.extend(applied.sharing.map(HostEffect::KeepSharing));
        effects.extend(applied.web_access.map(HostEffect::KeepWebAccess));
        effects.extend(applied.repertoire.map(HostEffect::Repertoire));
        effects.extend(flag(applied.repertoires_changed, HostEffect::KeepOpenings));
        effects.extend(flag(applied.estimate_changed, HostEffect::KeepRating));
        effects.extend(flag(applied.save_again, HostEffect::SaveAgain));
        effects
    }
}

impl Ui {
    /// Tells the screens what happened, at `now`: what the host is to do of it.
    pub fn on(
        &mut self,
        session: &mut Session,
        event: HostEvent,
        now: Duration,
    ) -> Vec<HostEffect> {
        let applied = match event {
            HostEvent::Command(command) => {
                let applied = self.apply(session, command, now);
                self.at_its_level(session, applied)
            }
            HostEvent::BoardCommand(command) => {
                let applied = self.on_board_command(session, command, now);
                self.at_its_level(session, applied)
            }
            // Home or the game: a game the board starts shows, but not its first reading's.
            HostEvent::BoardRead => {
                self.on_board(session);
                self.at_its_level(session, Applied::default())
            }
            HostEvent::Tick => return self.tick(session, now),
            HostEvent::Battery(battery) => self.on_battery(battery, now),
            HostEvent::Activity => {
                self.activity(now);
                Applied::default()
            }
            HostEvent::Time { utc, source } => {
                self.set_time(utc, source);
                Applied::default()
            }
            HostEvent::Capabilities(capabilities) => {
                self.set_capabilities(capabilities);
                Applied::default()
            }
            HostEvent::SendMove(m) => Applied {
                online: self.send_move(m).into_iter().collect(),
                ..Applied::default()
            },
            HostEvent::GameOver(finished) => Applied {
                estimate_changed: self.game_over(session, &finished),
                ..Applied::default()
            },
            HostEvent::Saving => Applied {
                tree: self.tutor_follow(session, now),
                ..Applied::default()
            },
            HostEvent::Found(found) => {
                self.found(found);
                Applied::default()
            }
            HostEvent::Damaged(copies) => {
                self.kept_aside(&copies, now);
                Applied::default()
            }
            HostEvent::Recovered(recovery) => {
                self.recovered(&recovery, now);
                Applied::default()
            }
            HostEvent::Restored(restored) => {
                self.restored(restored);
                Applied::default()
            }
            HostEvent::Engine(news) => self.on_engine(session, news),
            HostEvent::Network(news) => self.on_network(session, news, now),
            HostEvent::Update(news) => {
                self.on_update_news(news, now);
                Applied::default()
            }
            HostEvent::BoardLink(there) => {
                self.board_link(there);
                Applied::default()
            }
            HostEvent::BoardAgrees => {
                self.board_leads();
                Applied::default()
            }
            HostEvent::Voice(news) => self.on_voice(session, news, now),
            HostEvent::Phone(news) => Applied {
                effects: self.on_phone(session, news, now),
                ..Applied::default()
            },
            HostEvent::Web(news) => {
                self.on_web(news, now);
                Applied::default()
            }
            HostEvent::Sharing(news) => self.share_news(news, session),
            HostEvent::Players(players) => {
                self.set_players(players);
                Applied::default()
            }
            HostEvent::Profiles(news) => self.profile_news(news),
            HostEvent::Games(news) => Applied {
                games: self.on_games(news),
                ..Applied::default()
            },
            HostEvent::Repertoire(news) => Applied {
                repertoire: self.on_repertoire(news),
                ..Applied::default()
            },
            HostEvent::Book(news) => self.on_book(session, news, now),
            HostEvent::Tree(news) => self.on_tree(session, news, now),
            HostEvent::Puzzle(puzzle) => Applied {
                effects: self.on_puzzle(session, puzzle, now),
                ..Applied::default()
            },
        };
        applied.into()
    }

    fn profile_news(&mut self, news: ProfileNews) -> Applied {
        match news {
            ProfileNews::Kept(profiles) => self.set_profiles(profiles),
            ProfileNews::NotSaved => self.profile_save_failed(),
        }
        Applied::default()
    }

    /// A game may have begun: Maia plays it at the player's level, when it follows it.
    fn at_its_level(&mut self, session: &Session, mut applied: Applied) -> Applied {
        applied.preferences_changed |= self.follow_level(session);
        applied
    }

    /// Time passes: the puzzle or the opening's line on the board, the tutor, the clock at rest.
    fn tick(&mut self, session: &mut Session, now: Duration) -> Vec<HostEffect> {
        self.expire_broadcast(session);
        let (mut effects, puzzles_changed) = self.puzzle_follow(session, now);
        let mut applied = self.opening_follow(session, now);
        effects.append(&mut applied.effects);
        applied.effects = effects;
        applied.puzzles_changed = puzzles_changed;
        applied.tree = self.tutor_follow(session, now);
        let mut effects: Vec<HostEffect> = applied.into();
        effects.extend(Vec::from(self.voice_follow(session, now)));
        effects.extend(self.tutor.take_said().into_iter().map(HostEffect::Say));
        self.rest(session, now);
        effects
    }

    pub(crate) fn found(&mut self, found: Found) {
        match found {
            Found::VoiceCommands(languages) => self.spoken.set_languages(languages),
            Found::Books(books) => self.card.books = books,
            Found::Voices(voices) => self.card.voices = voices,
            Found::Vintages(vintages) => self.card.vintages = vintages,
            Found::VintageModules(modules) => self.card.vintage_modules = modules,
            Found::Openings(openings) => self.card.openings = openings,
            Found::Tree(header) => self.card.tree = Some(header),
            Found::Puzzles(progress) => self.progress = Some(progress),
            Found::Maia(there) => self.card.maia = there,
            Found::Firmware(version) => self.updates.version = version,
            Found::Language(language) => {
                self.set_language(language);
            }
            Found::RestAfter(delay) => self.time.rest_after = delay,
        }
    }

    pub(crate) fn restored(&mut self, restored: Restored) {
        match restored {
            Restored::Preferences(prefs) => self.prefs = *prefs,
            Restored::Rating(rating) => self.rating.estimate = rating,
            // Without the card's puzzles, nothing says how the player does in them.
            Restored::Puzzles(progress) if self.progress.is_some() => {
                self.progress = Some(progress);
            }
            Restored::Puzzles(_) => {}
            Restored::Openings(progress) => self.repertoires = progress,
        }
    }

    fn on_engine(&mut self, session: &Session, news: EngineNews) -> Applied {
        match news {
            EngineNews::Analysing { id } => return self.on_analyze(session, id),
            EngineNews::Analysis { id, analysis } => self.on_analysis(session, id, analysis),
            EngineNews::Hint { id, best } => self.on_hint(session, id, best),
            EngineNews::Tutor(news) => self.tutor.hear(news),
        }
        Applied::default()
    }

    fn on_network(&mut self, session: &mut Session, news: NetworkNews, now: Duration) -> Applied {
        match news {
            NetworkNews::Wifi(state) => self.on_wifi(state),
            NetworkNews::Ethernet { ip, radio } => self.on_ethernet(ip, radio),
            NetworkNews::Lichess(event) => return self.on_lichess(session, event, now),
            NetworkNews::Computers(event) => {
                let applied = self.on_computers(event);
                return self.at_its_level(session, applied);
            }
        }
        Applied::default()
    }

    fn on_update_news(&mut self, news: UpdateNews, now: Duration) {
        match news {
            UpdateNews::Asked(request) => self.update_requested(&request),
            UpdateNews::State(state) => self.on_update(state, now),
            UpdateNews::Updated(version) => self.updated(&version, now),
            UpdateNews::NotInstalled => self.install_failed(now),
        }
    }

    fn on_phone(
        &mut self,
        session: &mut Session,
        news: PhoneNews,
        now: Duration,
    ) -> Vec<session::Effect> {
        match news {
            PhoneNews::Connected => self.phone_connected(session, now),
            PhoneNews::Disconnected => self.phone_disconnected(session, now),
            PhoneNews::Lights(squares) => {
                self.phone_lights(squares);
                Vec::new()
            }
        }
    }

    fn on_web(&mut self, news: WebNews, now: Duration) {
        match news {
            WebNews::Access(access) => {
                self.network.web_access = Some(access);
                self.network.web = None;
            }
            WebNews::AccessNotSaved => self.web_access_error(),
            WebNews::Confirm(change) => self.request_connection(change, now),
            WebNews::Closed => {
                self.connection_change = None;
                self.web_status(None, None, false);
            }
            WebNews::NoAddress => self.web_status(None, None, true),
            WebNews::Open { url, code } => self.web_status(Some(&url), code.as_deref(), false),
            WebNews::NotStarted { ip, why } => self.web_start_error(ip, why),
            WebNews::Game => self.show_web_game(),
            WebNews::Play(profile) => {
                self.show_web_game();
                self.preview_profile(&profile);
            }
            WebNews::Opening { name, lines, side } => self.prepare_web_opening(name, lines, side),
        }
    }
}
