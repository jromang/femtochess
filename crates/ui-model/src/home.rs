//! The Home screen (#176): the root when no game is in progress, at start (after the offer of a
//! game a power cut interrupted, if any), after a game, and when the clock at rest wakes. Its top
//! bar with the time (#170); its Play card, the opponent and clock that New game would start, and
//! "or set up the pieces" (the set-up screen); its tiles: Analyse (Gaia), Games (the card's, to
//! replay), Online (Lichess), Puzzles (the card's), Openings (the player's), Settings.
//!
//! The board stays the main command: the starting position set up starts a game, which shows; a
//! move played shows the game; the board's settings apply as anywhere; a game ready whose board
//! is shown wrong gets its corrections.

use std::time::Duration;

use femtochess_core::commands::{BoardCommand, Mode};
use femtochess_core::preferences::Opponent;
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::Chess;
use femtochess_platform::Part;

use crate::command::RootCommand;
use crate::navigation::{HomePage, Touch};
use crate::{Action, Command, Language, StatusBar, Ui, device, text};

/// Where Home was shown: the session's game and its moves then. Home stays the root while they
/// are the same and no game is in progress; a game started or a move played shows the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HomeAt {
    game: u64,
    plies: usize,
}

impl HomeAt {
    pub(crate) fn of(session: &Session) -> HomeAt {
        HomeAt {
            game: session.game_id(),
            plies: session.game().ply_count(),
        }
    }
}

/// The Home screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeView {
    pub bar: StatusBar,
    /// The Play card, which opens New game: "Play", the opponent and clock it would start
    /// ("Maia 1500 · 15+10").
    pub play: String,
    pub opponent: String,
    /// The way to the set-up screen ("or set up the pieces"), or why there is no board to set up.
    pub set_up: String,
    pub can_set_up: bool,
    /// A setting chosen on the board, for a moment, in place of the card's two lines.
    pub notice: String,
    /// Analyse, Games, Online, Puzzles, Openings, Settings.
    pub tiles: Vec<HomeTile>,
}

/// A tile of Home. Greyed: its detail says why, and its touch does nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeTile {
    pub label: String,
    pub detail: String,
    pub enabled: bool,
    pub command: Option<Command>,
}

/// The set-up screen, from Home: how to set up the pieces, its title bar's Back to Home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetUpView {
    pub title: String,
    pub hint: String,
    /// The button that opens the position setup.
    pub button: String,
}

impl Ui {
    /// A game is in progress: a move played and the game not over (but Gaia analysing: no game
    /// is played then), the engine to play (its first move too), a game a power cut interrupted
    /// offered, an online game. Home and the clock at rest stay away from it.
    pub fn game_in_progress(&self, session: &Session) -> bool {
        let analysing = session.watching() && session.mode() == Mode::Analysis;
        let moves_played = session.game().ply_count() > 0
            && !matches!(session.phase(), Phase::Over(_) | Phase::WaitingForStart)
            && !analysing;
        moves_played
            || matches!(
                session.phase(),
                Phase::EngineThinking | Phase::EngineMoveToPlay(_)
            )
            || session.interrupted_offer().is_some()
            || self.online_in_progress(session).is_some()
    }

    /// Home is the root, in place of the game: before any game; else while no game is in
    /// progress and nothing was played or started since Home was shown.
    pub(crate) fn at_home(&self, session: &Session) -> bool {
        !self.game_in_progress(session)
            && (session.phase() == Phase::WaitingForStart
                || self
                    .root
                    .home
                    .is_some_and(|(at, _)| at == HomeAt::of(session)))
    }

    /// Home becomes the root, over the session's game as it is; the set-up screen closes.
    pub(crate) fn enter_home(&mut self, session: &Session) {
        self.root.home = Some((HomeAt::of(session), HomePage::Tiles));
        self.close_analysis();
    }

    /// The board was read (after [`Session::on_board`]). Its first reading, the pieces as they
    /// stood when the device started, leaves Home the root, over the game the starting position
    /// already there makes ready; afterwards, the starting position set up starts a game that
    /// shows.
    pub(crate) fn on_board(&mut self, session: &Session) {
        self.games_on_board(session);
        let first = !std::mem::replace(&mut self.board_read, true);
        let Some((_, page)) = self.root.home else {
            return;
        };
        if !first {
            return;
        }
        let game = session.game();
        let ready = session.phase() == Phase::WaitingForStart
            || (game.ply_count() == 0 && game.positions()[0] == Chess::default());
        if ready {
            self.root.home = Some((HomeAt::of(session), page));
        }
    }

    /// Home's page: its set-up screen, or its tiles.
    pub(crate) fn home_page(&self) -> HomePage {
        self.root.home.map_or(HomePage::Tiles, |(_, page)| page)
    }

    /// Home, its set-up screen, and the ways back to the game under the screens.
    pub(crate) fn root_command(&mut self, command: RootCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        touch.applied.effects = match command {
            RootCommand::Home => {
                let effects = self.end_analysing_once(session, now);
                if !self.game_in_progress(session) {
                    self.enter_home(session);
                }
                effects
            }
            RootCommand::SetUpPieces => {
                if self.at_home(session) {
                    self.root.home = Some((HomeAt::of(session), HomePage::SetUp));
                }
                Vec::new()
            }
            RootCommand::Analyse if self.offers(Opponent::Strong) => self.analyse(session, now),
            RootCommand::Analyse => Vec::new(),
            RootCommand::CloseSetup => {
                self.stack.setup = None;
                let mut effects = session.resume(now);
                // Back on Home from the setup Analyse opened: the mode as it was.
                if self.at_home(session) {
                    effects.extend(self.end_analysing_once(session, now));
                }
                effects
            }
        };
    }

    /// After a setting asked on the board at Home: Home stays, over the game the setting started
    /// again; the analysis mode chosen shows Gaia's analysis of the game ready.
    pub(crate) fn after_board_command(&mut self, session: &Session, command: BoardCommand) {
        let analysis = command == BoardCommand::Mode(Mode::Analysis)
            && session.watching()
            && session.mode() == Mode::Analysis
            && session.phase() == Phase::HumanToMove;
        let page = self.home_page();
        self.root.home = (!analysis).then(|| (HomeAt::of(session), page));
    }

    /// Home's Analyse: Gaia watches, for once: the session analyses, the preferences keep their
    /// mode, which comes back on Home ([`Ui::end_analysing_once`]); in the analysis mode already
    /// (chosen for good), it stays. A game ready: its analysis shows. No game to watch (none
    /// yet, or over): the position setup, to start one from the board's position.
    pub(crate) fn analyse(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        let mut effects = Vec::new();
        if session.mode() != Mode::Analysis {
            self.analysing_once = true;
            self.close_analysis();
            effects = session.set_mode(Mode::Analysis, now);
        }
        if session.watching() && session.phase() == Phase::HumanToMove {
            self.show_game();
        } else {
            if let Some((_, page)) = &mut self.root.home {
                *page = HomePage::Tiles;
            }
            effects.extend(self.open_setup(session, now));
        }
        effects
    }

    /// Back on Home after its Analyse: the session takes the preferences' mode again. The game
    /// Gaia was analysing is left (its moves saved, unfinished), the board read as at start: the
    /// starting position makes a game ready in that mode.
    pub(crate) fn end_analysing_once(
        &mut self,
        session: &mut Session,
        now: Duration,
    ) -> Vec<Effect> {
        if !std::mem::take(&mut self.analysing_once) {
            return Vec::new();
        }
        if session.watching() && session.phase() == Phase::HumanToMove {
            session.leave(self.prefs.mode, now)
        } else {
            session.set_mode(self.prefs.mode, now)
        }
    }

    /// The Home screen.
    pub(crate) fn home_view(&self, session: &Session, now: Duration) -> HomeView {
        let lang = self.language();
        let mut next = self.prefs.clone();
        next.opponent = self.plays();
        next.elo = self.next_level();
        let (set_up, can_set_up) = if session.board_lost() {
            // A device without the link has no board to plug in.
            let why = self
                .missing(Part::Eboard)
                .unwrap_or_else(|| text::board_disconnected(lang));
            (why, false)
        } else {
            (text::or_set_up(lang), true)
        };
        let tile = |label: String, detail: String, why: Option<String>, command| HomeTile {
            label,
            enabled: why.is_none(),
            detail: why.unwrap_or(detail),
            command,
        };
        let no_gaia = (!self.offers(Opponent::Strong)).then(|| text::no_gaia(lang));
        let rating = self.puzzles_rating();
        let no_puzzles = rating.is_none().then(|| text::puzzles_missing(lang));
        let no_card = device::missing_short(lang, &self.capabilities, Part::Card);
        let no_network = device::missing_short(lang, &self.capabilities, Part::Wifi);
        HomeView {
            bar: self.status_bar(session),
            play: text::play_card(lang),
            opponent: text::next_game(lang, &self.opponent_name(&next), &next.game_cadence()),
            set_up,
            can_set_up,
            notice: self.notice(now).unwrap_or_default().to_string(),
            tiles: vec![
                tile(
                    text::analyse(lang),
                    text::GAIA.to_string(),
                    no_gaia,
                    Some(Command::Analyse),
                ),
                tile(
                    text::games_title(lang),
                    text::games_detail(lang),
                    no_card.clone(),
                    Some(Command::OpenGames),
                ),
                tile(
                    text::online(lang),
                    text::LICHESS.to_string(),
                    no_network,
                    Some(Command::OpenLichess),
                ),
                tile(
                    text::puzzles(lang),
                    rating.unwrap_or_default(),
                    no_card.clone().or(no_puzzles),
                    Some(Command::OpenPuzzles),
                ),
                tile(
                    text::openings(lang),
                    self.openings_tile(),
                    no_card,
                    Some(Command::OpenOpenings),
                ),
                // A release there to download or install, said under Settings.
                tile(
                    text::settings_tile(lang),
                    self.update_tile()
                        .unwrap_or_else(|| text::settings_detail(lang)),
                    None,
                    Some(Command::OpenSettings),
                ),
            ],
        }
    }

    /// The set-up screen: how to set up the pieces; why it cannot be done without the board.
    pub(crate) fn set_up_view(&self, session: &Session, now: Duration) -> SetUpView {
        let lang = self.language();
        let hint = if session.board_lost() {
            self.missing(Part::Eboard)
                .unwrap_or_else(|| text::board_lost_set_up(lang))
        } else {
            self.notice(now)
                .map_or_else(|| text::set_up_hint(lang), str::to_string)
        };
        SetUpView {
            title: text::set_up_title(lang),
            hint,
            button: text::set_up_a_position_button(lang),
        }
    }
}

/// The way Home among a screen's buttons, no game being in progress: in Undo's place when there
/// is nothing to take back, else first; four buttons at most.
pub(crate) fn with_home(lang: Language, actions: &mut Vec<Action>, nothing_played: bool) {
    let home = Action::new(text::home(lang), Command::Home);
    match actions.iter().position(|a| a.command == Command::Undo) {
        Some(undo) if nothing_played => actions[undo] = home,
        _ => actions.insert(0, home),
    }
    actions.truncate(4);
}

#[cfg(test)]
mod tests;
