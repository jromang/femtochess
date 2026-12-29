//! Which screen shows. The game, or Home, is under everything; the screens opened over it are in
//! [`Stack`], each in its own place, so that one that closes uncovers the one it was opened from;
//! the clock at rest and a phone app cover them all ([`Cover`]).

use std::time::Duration;

use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::Square;
use femtochess_platform::{Capabilities, Part};

use crate::command::OpenCommand;
use crate::games::{GamesRequest, Library};
use crate::home::HomeAt;
use crate::new_game::NewGame;
use crate::online::LichessPage;
use crate::puzzles::Room;
use crate::repertoire::{RepertoireRequest, Study};
use crate::settings::SettingsPage;
use crate::setup::SetupDraft;
use crate::{Applied, Ui};

/// What is under every screen: Home, or the game on the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Root {
    /// Home, on this page, over the session's game as it was then: the root while the game is as
    /// it was, so again once the moves played since are taken back ([`Ui::at_home`]). None: the
    /// game is, whatever becomes of it.
    pub(crate) home: Option<(HomeAt, HomePage)>,
    /// What the game shows when it is the root.
    pub(crate) game: GamePage,
}

/// Home's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomePage {
    Tiles,
    /// "or set up the pieces": waiting for the starting position.
    SetUp,
}

/// The pages of the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GamePage {
    /// What the game asks for: a move, a board to put right.
    Board,
    /// While Gaia observes: its analysis, on request.
    Analysis,
}

/// The screens open over the root, from the lowest to the highest: the highest shows, and the
/// others are as they were left. One that is not open has no state at all, so that no command can
/// change it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stack {
    pub(crate) setup: Option<SetupDraft>,
    pub(crate) new_game: Option<NewGame>,
    pub(crate) games: Option<Library>,
    pub(crate) openings: Option<Study>,
    pub(crate) puzzles: Option<Room>,
    pub(crate) settings: Option<SettingsPage>,
    pub(crate) lichess: Option<LichessPage>,
}

/// What covers every screen, for a time.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Cover {
    #[default]
    Nothing,
    /// The clock at rest.
    Rest,
    /// A phone app uses the board: the squares it asks to light.
    Phone(Vec<Square>),
}

/// What the last touch opened over its screen, for the next one to answer: any other touch
/// closes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Asked {
    #[default]
    Nothing,
    /// The game's menu, over the game as it is then.
    Menu(HomeAt),
    /// Who played the game over, by its number.
    WhoPlayed(u64),
    /// Whether to resign the online game.
    Resign,
    /// Whether to forget the player's rating.
    ForgetRating,
}

/// The screen that shows, with what it is made of.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Screen<'a> {
    Phone(&'a [Square]),
    Rest,
    Lichess(LichessPage),
    Settings(&'a SettingsPage),
    /// A recorded game replayed on the board: the session's game.
    Replay,
    Puzzles(&'a Room),
    Openings(&'a Study),
    Games(&'a Library),
    NewGame(&'a NewGame),
    Setup(&'a SetupDraft),
    /// None: Home, or the game.
    Root,
}

/// A command being carried out: what it acts on besides the screens, and what comes of it.
#[derive(Debug)]
pub(crate) struct Touch<'a> {
    pub(crate) session: &'a mut Session,
    pub(crate) now: Duration,
    /// What the touch before had opened.
    pub(crate) asked: Asked,
    pub(crate) applied: Applied,
}

impl Ui {
    /// The screen that shows.
    pub(crate) fn screen(&self, session: &Session) -> Screen<'_> {
        match &self.cover {
            Cover::Phone(lights) => return Screen::Phone(lights),
            Cover::Rest => return Screen::Rest,
            Cover::Nothing => {}
        }
        let stack = &self.stack;
        if let Some(page) = stack.lichess {
            Screen::Lichess(page)
        } else if let Some(page) = &stack.settings {
            Screen::Settings(page)
        } else if session.replaying() {
            Screen::Replay
        } else if let Some(room) = &stack.puzzles {
            Screen::Puzzles(room)
        } else if let Some(study) = &stack.openings {
            Screen::Openings(study)
        } else if let Some(library) = &stack.games {
            Screen::Games(library)
        } else if let Some(new_game) = &stack.new_game {
            Screen::NewGame(new_game)
        } else if let Some(setup) = &stack.setup {
            Screen::Setup(setup)
        } else {
            Screen::Root
        }
    }

    /// The game becomes the root, in Home's place.
    pub(crate) fn show_game(&mut self) {
        self.root.home = None;
    }

    /// The analysis asked for while Gaia observes closes.
    pub(crate) fn close_analysis(&mut self) {
        self.root.game = GamePage::Board;
    }

    /// Opens a screen, from wherever the player is.
    pub(crate) fn open(&mut self, screen: OpenCommand, touch: &mut Touch<'_>) {
        let page = match screen {
            OpenCommand::OpenNewGame => return self.open_new_game(touch.session),
            OpenCommand::OpenSetup => {
                touch.applied.effects = self.open_setup(touch.session, touch.now);
                return;
            }
            OpenCommand::OpenLichess => return self.open_lichess(touch),
            OpenCommand::OpenLichessAccount => {
                self.stack.lichess = Some(LichessPage::Account);
                return;
            }
            OpenCommand::OpenAi => {
                self.stack.lichess = Some(LichessPage::Ai);
                return;
            }
            OpenCommand::OpenGames => {
                if self.visitor() {
                    return;
                }
                self.stack.games = Some(Library::default());
                touch.applied.games = Some(GamesRequest::Files);
                return;
            }
            OpenCommand::OpenPuzzles => return self.open_puzzles(),
            OpenCommand::OpenOpenings => {
                self.stack.openings = Some(Study::default());
                if !self.visitor() {
                    touch.applied.repertoire = Some(RepertoireRequest::Files);
                }
                return;
            }
            OpenCommand::OpenSettings => Some(SettingsPage::List),
            OpenCommand::OpenLanguages => Some(SettingsPage::Languages),
            OpenCommand::OpenSoundSettings => Some(SettingsPage::Sound),
            OpenCommand::OpenBattery => self.battery_row().map(|_| SettingsPage::Battery),
            OpenCommand::OpenVoices => Some(SettingsPage::Voices),
            OpenCommand::OpenWifi => Some(SettingsPage::Wifi),
            OpenCommand::OpenWeb => Some(SettingsPage::Web),
            OpenCommand::OpenRating => Some(SettingsPage::Rating),
            OpenCommand::OpenDateTime => Some(SettingsPage::DateTime),
            OpenCommand::OpenTimeZones => Some(SettingsPage::TimeZones(self.zone().region)),
            OpenCommand::OpenTutor => Some(SettingsPage::Tutor),
            OpenCommand::OpenUpdates => Some(SettingsPage::Updates),
            OpenCommand::OpenSetTime => Some(self.set_time_page()),
            OpenCommand::OpenProfiles => self.profiles_page(),
            OpenCommand::OpenPlayers => self.players.as_ref().map(|_| SettingsPage::Players),
            OpenCommand::OpenSharing => self.share_row().map(|_| SettingsPage::Sharing),
            OpenCommand::OpenBooks => self.books_page(),
            OpenCommand::BooksPage(page) => self.books_page_at(page),
            OpenCommand::OpenComputers => Some(self.computers_page(touch)),
            OpenCommand::OpenVoiceCommands => self.spoken_page(),
            OpenCommand::OpenWhatToSay => self.spoken_page().map(|_| SettingsPage::WhatToSay),
            OpenCommand::OpenVoiceRecorder => self.voice_page(),
        };
        // One that cannot open leaves the one that shows.
        if page.is_some() {
            self.stack.settings = page;
        }
    }

    /// What the device has (all until the host tells, then as the host says when it changes):
    /// what needs a part it lacks is greyed, with the reason, or hidden; the screens that need a
    /// part it no longer has close. The preferences are left as they are.
    pub(crate) fn set_capabilities(&mut self, capabilities: Capabilities) {
        self.capabilities = capabilities;
        if self.missing(Part::Wifi).is_some() {
            self.stack.lichess = None;
            self.lichess.waiting = None;
            self.computers.pairing = None;
        }
        let lost = self.stack.settings.as_ref().and_then(SettingsPage::needs);
        if lost.is_some_and(|part| self.missing(part).is_some()) {
            self.stack.settings = Some(SettingsPage::List);
        }
    }

    /// Progress and game preferences may only change between activities.
    pub fn can_restore(&self, session: &Session) -> bool {
        let stack = &self.stack;
        !self.game_in_progress(session)
            && self.update_idle()
            && !self.phone_mode()
            && stack.new_game.is_none()
            && stack.puzzles.is_none()
            && stack.openings.is_none()
            && stack.setup.is_none()
    }

    pub(crate) fn show_web_game(&mut self) {
        self.stack.setup = None;
        self.stack.settings = None;
        self.stack.games = None;
        self.stack.new_game = None;
        self.show_game();
    }

    /// A phone app connected: the local game is suspended while the app uses the board.
    pub(crate) fn phone_connected(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        self.stack.new_game = None;
        self.stack.setup = None;
        self.stack.puzzles = None;
        self.stack.openings = None;
        self.cover = Cover::Phone(Vec::new());
        session.suspend(now)
    }

    /// The app left: the local game goes on.
    pub(crate) fn phone_disconnected(
        &mut self,
        session: &mut Session,
        now: Duration,
    ) -> Vec<Effect> {
        if !self.phone_mode() {
            return Vec::new();
        }
        self.cover = Cover::Nothing;
        session.resume(now)
    }

    /// The squares the app asks to light (from, then to, for a move); none to clear them.
    pub(crate) fn phone_lights(&mut self, squares: Vec<Square>) {
        if let Cover::Phone(lights) = &mut self.cover {
            *lights = squares;
        }
    }

    /// Whether a phone app uses the board.
    pub fn phone_mode(&self) -> bool {
        self.lit_by_phone().is_some()
    }

    /// The squares a phone app asks to light, while one uses the board.
    pub fn lit_by_phone(&self) -> Option<&[Square]> {
        match &self.cover {
            Cover::Phone(lights) => Some(lights),
            Cover::Nothing | Cover::Rest => None,
        }
    }
}
