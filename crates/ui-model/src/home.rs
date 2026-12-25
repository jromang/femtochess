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
    pub fn on_board(&mut self, session: &Session) {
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
        let puzzles = self.puzzles_tile();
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
                    puzzles.clone().unwrap_or_default(),
                    no_card.clone().or(puzzles.err()),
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
mod tests {
    use super::*;
    use crate::{RestView, View, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::clock::{Cadence, TimeControl};
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::Settings;
    use femtochess_core::shakmaty::{Board, Square};
    use femtochess_platform::Capabilities;

    const EN: Language = Language::En;

    fn t(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// A device with Gaia's network, and one without.
    fn with_gaia() -> (Session, Ui) {
        let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        let ui = Ui::new(Preferences::default(), available, 1);
        (Session::new(Settings::default()), ui)
    }

    fn without_gaia() -> (Session, Ui) {
        let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        (Session::new(Settings::default()), ui)
    }

    /// The board read, as the application reads it: the session, then the screens.
    fn read(s: &mut Session, ui: &mut Ui, board: &Board, now: Duration) -> Vec<Effect> {
        let effects = s.on_board(&codes_from_board(board, Orientation::WhiteBottom), now);
        ui.on_board(s);
        effects
    }

    /// The starting position after `moves`, each from a square to another.
    fn after(moves: &[(Square, Square)]) -> Board {
        let mut board = Board::new();
        for &(from, to) in moves {
            if let Some(piece) = board.remove_piece_at(from) {
                board.set_piece_at(to, piece);
            }
        }
        board
    }

    fn shown(s: &Session, ui: &Ui, now: Duration) -> View {
        view(s, ui, "Maia 1500", now)
    }

    fn home(s: &Session, ui: &Ui, now: Duration) -> HomeView {
        match shown(s, ui, now) {
            View::Home(home) => home,
            other => panic!("not Home: {other:?}"),
        }
    }

    fn commands(actions: &[Action]) -> Vec<Command> {
        actions.iter().map(|a| a.command).collect()
    }

    /// At start, Home: before the board is read, and over the game its first reading makes ready
    /// (the pieces already in the starting position); a move played shows the game.
    #[test]
    fn home_is_the_root_at_start() {
        let (mut s, mut ui) = without_gaia();
        assert!(matches!(shown(&s, &ui, t(0)), View::Home(_)));
        read(&mut s, &mut ui, &Board::new(), t(0));
        assert_eq!(s.phase(), Phase::HumanToMove, "a game ready");
        let home = home(&s, &ui, t(10));
        assert_eq!(
            (home.play, home.opponent.as_str(), home.set_up),
            (
                text::play_card(EN),
                "Maia 1500 · 15+10",
                text::or_set_up(EN)
            )
        );
        assert!(home.can_set_up);
        assert_eq!(home.bar.board, crate::Light::On);
        let effects = read(
            &mut s,
            &mut ui,
            &after(&[(Square::E2, Square::E4)]),
            t(1000),
        );
        assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
        assert!(matches!(shown(&s, &ui, t(1010)), View::Game(_)));
    }

    /// The board first read without the starting position: Home; the starting position then set
    /// up starts a game, which shows (from the set-up screen too).
    #[test]
    fn the_starting_position_set_up_shows_the_game() {
        let (mut s, mut ui) = without_gaia();
        read(&mut s, &mut ui, &Board::empty(), t(0));
        assert_eq!(s.phase(), Phase::WaitingForStart);
        ui.apply(&mut s, Command::SetUpPieces, t(10));
        let View::SetUp(set_up) = shown(&s, &ui, t(10)) else {
            panic!("the set-up screen")
        };
        assert_eq!(set_up.title, text::set_up_title(EN));
        read(&mut s, &mut ui, &Board::new(), t(100));
        let View::Game(game) = shown(&s, &ui, t(110)) else {
            panic!("the game")
        };
        // Nothing played: no Undo, the way Home in its place.
        assert_eq!(
            commands(&game.actions),
            [Command::Home, Command::OpenNewGame, Command::OpenMore]
        );
        // Home, its set-up screen closed.
        ui.apply(&mut s, Command::Home, t(200));
        let _ = home(&s, &ui, t(200));
    }

    /// A game over: its end on the game screen, with the way Home first; Home then, until the
    /// starting position set up starts the next game. The clock at rest wakes to Home too.
    #[test]
    fn home_after_a_game() {
        let (mut s, mut ui) = without_gaia();
        read(&mut s, &mut ui, &Board::empty(), t(0));
        read(&mut s, &mut ui, &Board::new(), t(100));
        read(
            &mut s,
            &mut ui,
            &after(&[(Square::E2, Square::E4)]),
            t(1000),
        );
        // The kings in the centre: White wins.
        let mut declared = after(&[(Square::E8, Square::D5)]);
        declared.discard_piece_at(Square::E2);
        let king = declared
            .remove_piece_at(Square::E1)
            .expect("the white king");
        declared.set_piece_at(Square::E4, king);
        read(&mut s, &mut ui, &declared, t(2000));
        assert!(matches!(s.phase(), Phase::Over(_)));
        let View::Game(game) = shown(&s, &ui, t(2010)) else {
            panic!("the game's end")
        };
        assert!(game.game_over);
        assert_eq!(
            commands(&game.actions),
            [
                Command::Home,
                Command::Undo,
                Command::OpenNewGame,
                Command::OpenSetup
            ]
        );
        ui.apply(&mut s, Command::Home, t(3000));
        let _ = home(&s, &ui, t(3000));
        read(&mut s, &mut ui, &Board::new(), t(4000));
        assert!(matches!(shown(&s, &ui, t(4010)), View::Game(_)));

        // Over again, left on its screen: the clock at rest comes, and wakes to Home.
        let (mut s, mut ui) = without_gaia();
        read(&mut s, &mut ui, &Board::empty(), t(0));
        read(&mut s, &mut ui, &Board::new(), t(100));
        read(&mut s, &mut ui, &declared, t(1000));
        assert!(matches!(shown(&s, &ui, t(1010)), View::Game(_)));
        ui.activity(t(1000));
        ui.rest(&s, t(1000 + 120_000));
        assert!(matches!(
            shown(&s, &ui, t(121_000)),
            View::Rest(RestView { .. })
        ));
        ui.activity(t(121_000));
        let _ = home(&s, &ui, t(121_000));
    }

    /// Home's ways and their Back: Play to New game, Online to Lichess, Settings, the set-up
    /// screen; each comes back to Home.
    #[test]
    fn home_s_ways_and_back() {
        let (mut s, mut ui) = with_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        let tiles = home(&s, &ui, t(0)).tiles;
        let ways = [
            (Command::OpenNewGame, Command::CloseNewGame),
            (Command::SetUpPieces, Command::Home),
            (tiles[2].command.expect("Online"), Command::CloseLichess),
            (tiles[4].command.expect("Openings"), Command::CloseOpenings),
            (tiles[5].command.expect("Settings"), Command::CloseSettings),
        ];
        for (open, back) in ways {
            ui.apply(&mut s, open, t(10));
            let screen = shown(&s, &ui, t(10));
            assert!(
                match open {
                    Command::OpenNewGame => matches!(screen, View::NewGame(_)),
                    Command::SetUpPieces => matches!(screen, View::SetUp(_)),
                    Command::OpenLichess => matches!(screen, View::Lichess(_)),
                    Command::OpenOpenings => matches!(screen, View::Training(_)),
                    _ => matches!(screen, View::Settings(_)),
                },
                "{open:?}: {screen:?}"
            );
            ui.apply(&mut s, back, t(20));
            let _ = home(&s, &ui, t(20));
        }
        // Play's Start: the game, against Maia.
        ui.apply(&mut s, Command::OpenNewGame, t(30));
        ui.apply(&mut s, Command::Start, t(30));
        let View::Game(game) = shown(&s, &ui, t(40)) else {
            panic!("the game")
        };
        assert_eq!(game.opponent.name, "Maia 1500");
    }

    /// Analyse: Gaia watches the game ready, for once (the preferences keep their mode), its
    /// analysis with the way Home, never under the clock at rest. Home again: the analysis is
    /// left (its move saved), the mode as it was; the starting position set up starts a game
    /// against Maia.
    #[test]
    fn analyse_from_home_is_for_once() {
        let (mut s, mut ui) = with_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        let applied = ui.apply(&mut s, Command::Analyse, t(10));
        assert!(!applied.preferences_changed);
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Analyze { .. }))
        );
        assert_eq!(
            (ui.preferences().mode, s.mode()),
            (Mode::Normal, Mode::Analysis)
        );
        let View::Analysis(analysis) = shown(&s, &ui, t(20)) else {
            panic!("the analysis")
        };
        assert_eq!(
            commands(&analysis.actions),
            [
                Command::Home,
                Command::OpenNewGame,
                Command::SetMode(Mode::Normal)
            ]
        );
        // Not covered by the clock at rest, moves played or not.
        ui.activity(t(20));
        ui.rest(&s, t(20 + 120_000));
        assert!(!ui.resting());
        let effects = read(
            &mut s,
            &mut ui,
            &after(&[(Square::E2, Square::E4)]),
            t(130_000),
        );
        assert!(!effects.iter().any(|e| matches!(e, Effect::Search { .. })));
        let View::Analysis(analysis) = shown(&s, &ui, t(130_010)) else {
            panic!("the analysis")
        };
        assert_eq!(analysis.actions[0].command, Command::Home);
        assert_eq!(analysis.actions[1].command, Command::Undo);

        let applied = ui.apply(&mut s, Command::Home, t(131_000));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::GameFinished(f) if f.end.is_none()))
        );
        assert_eq!(
            (ui.preferences().mode, s.mode()),
            (Mode::Normal, Mode::Normal)
        );
        assert_eq!(s.phase(), Phase::WaitingForStart, "the board shows 1. e4");
        let home = home(&s, &ui, t(131_000));
        assert_eq!(home.opponent, "Maia 1500 · 15+10");
        read(&mut s, &mut ui, &Board::new(), t(132_000));
        assert!(matches!(shown(&s, &ui, t(132_010)), View::Game(_)));
        let effects = read(
            &mut s,
            &mut ui,
            &after(&[(Square::E2, Square::E4)]),
            t(133_000),
        );
        assert!(
            effects.iter().any(|e| matches!(e, Effect::Search { .. })),
            "Maia answers"
        );
    }

    /// The board's white queen on c5 chooses the analysis mode for good: Home over the analysis,
    /// whose next game, the starting position set up, Gaia analyses too; Analyse keeps it.
    #[test]
    fn the_c5_queen_chooses_the_analysis_for_good() {
        let (mut s, mut ui) = with_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(10));
        assert!(applied.preferences_changed);
        assert!(matches!(shown(&s, &ui, t(20)), View::Analysis(_)));
        read(
            &mut s,
            &mut ui,
            &after(&[(Square::E2, Square::E4)]),
            t(1000),
        );
        ui.apply(&mut s, Command::Home, t(2000));
        let _ = home(&s, &ui, t(2000));
        assert_eq!(
            (ui.preferences().mode, s.mode()),
            (Mode::Analysis, Mode::Analysis)
        );
        read(&mut s, &mut ui, &Board::new(), t(3000));
        assert!(matches!(shown(&s, &ui, t(3010)), View::Analysis(_)));
        ui.apply(&mut s, Command::Home, t(4000));
        ui.apply(&mut s, Command::Analyse, t(4000));
        ui.apply(&mut s, Command::Home, t(5000));
        assert_eq!(
            (ui.preferences().mode, s.mode()),
            (Mode::Analysis, Mode::Analysis)
        );
    }

    /// Analyse without a game to watch (no starting position on the board): the position setup,
    /// whose Start has Gaia analyse the board's position, for once; its Back, Home and the mode
    /// as it was.
    #[test]
    fn analyse_without_a_game_sets_one_up() {
        let (mut s, mut ui) = with_gaia();
        let ending: Board = "8/8/8/4k3/8/8/8/R2K4".parse().expect("a board");
        read(&mut s, &mut ui, &ending, t(0));
        assert_eq!(s.phase(), Phase::WaitingForStart);
        ui.apply(&mut s, Command::Analyse, t(10));
        assert!(matches!(shown(&s, &ui, t(10)), View::Setup(_)));
        assert_eq!(s.mode(), Mode::Analysis);
        // Back: Home, the mode as it was.
        ui.apply(&mut s, Command::CloseSetup, t(20));
        let _ = home(&s, &ui, t(20));
        assert_eq!(s.mode(), Mode::Normal);
        ui.apply(&mut s, Command::Analyse, t(30));
        let applied = ui.apply(&mut s, Command::StartFromSetup, t(40));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Analyze { .. }))
        );
        assert!(matches!(shown(&s, &ui, t(50)), View::Analysis(_)));
        assert_eq!(ui.preferences().mode, Mode::Normal);
    }

    /// The tiles: Analyse with Gaia's network, Online with Wi-Fi, Puzzles with their file, Settings; what
    /// the device lacks greyed, with the reason, and its touch does nothing.
    #[test]
    fn the_tiles_follow_the_device() {
        let tiles = |ui: &Ui, s: &Session| -> Vec<(String, String, bool)> {
            home(s, ui, t(0))
                .tiles
                .into_iter()
                .map(|t| (t.label, t.detail, t.enabled))
                .collect()
        };
        let row = |label: String, detail: String, enabled| (label, detail, enabled);
        let (mut s, mut ui) = with_gaia();
        assert_eq!(
            tiles(&ui, &s),
            [
                row(text::analyse(EN), text::GAIA.into(), true),
                row(text::games_title(EN), text::games_detail(EN), true),
                row(text::online(EN), text::LICHESS.into(), true),
                row(text::puzzles(EN), text::puzzles_missing(EN), false),
                row(text::openings(EN), text::openings_detail(EN), true),
                row(text::settings_tile(EN), text::settings_detail(EN), true),
            ]
        );
        assert_eq!(
            home(&s, &ui, t(0)).tiles[3].command,
            Some(Command::OpenPuzzles)
        );

        let mut capabilities: Capabilities = ui.capabilities().clone();
        capabilities.set(Part::Wifi, false);
        ui.set_capabilities(capabilities.clone());
        assert_eq!(
            tiles(&ui, &s)[2],
            row(
                text::online(EN),
                text::part_absent_short(EN, Part::Wifi),
                false
            )
        );
        capabilities.failed = vec![Part::Wifi];
        ui.set_capabilities(capabilities);
        assert_eq!(
            tiles(&ui, &s)[2],
            row(
                text::online(EN),
                text::part_failed_short(EN, Part::Wifi),
                false
            )
        );
        let applied = ui.apply(&mut s, Command::OpenLichess, t(0));
        assert!(applied.online.is_empty());
        let _ = home(&s, &ui, t(0));

        let (mut s, mut ui) = without_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        assert_eq!(
            tiles(&ui, &s)[0],
            row(text::analyse(EN), text::no_gaia(EN), false)
        );
        let applied = ui.apply(&mut s, Command::Analyse, t(0));
        assert!(applied.effects.is_empty() && !applied.preferences_changed);
        assert_eq!(ui.preferences().mode, Mode::Normal);
        let _ = home(&s, &ui, t(0));
    }

    /// The Play card: the opponent and the clock New game would start; Maia in place of Gaia
    /// the device cannot offer.
    #[test]
    fn the_play_card_says_the_next_game() {
        let blitz = Cadence::Game(TimeControl::fischer(5, 3));
        let prefs = Preferences {
            opponent: Opponent::Strong,
            cadence: blitz,
            ..Preferences::default()
        };
        let s = Session::new(Settings::default());
        let ui = Ui::new(
            prefs.clone(),
            vec![Opponent::HumanLike, Opponent::Strong],
            1,
        );
        assert_eq!(home(&s, &ui, t(0)).opponent, "Gaia · 5+3");
        let ui = Ui::new(prefs, vec![Opponent::HumanLike], 1);
        assert_eq!(home(&s, &ui, t(0)).opponent, "Maia 1500 · 5+3");
        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: "turochamp".into(),
            ..Preferences::default()
        };
        let ui = Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Vintage], 1);
        assert!(
            home(&s, &ui, t(0)).opponent.starts_with("Turochamp"),
            "{}",
            home(&s, &ui, t(0)).opponent
        );
    }

    /// The board's settings at Home: they apply (the game ready starts again with them), Home
    /// stays and its card says so for a moment; the analysis mode shows Gaia's analysis.
    #[test]
    fn board_commands_at_home() {
        let (mut s, mut ui) = with_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        let id = s.game_id();
        let applied = ui.on_board_command(&mut s, BoardCommand::Level(2), t(100));
        assert!(applied.preferences_changed);
        assert_ne!(s.game_id(), id, "the game ready, again at Maia's new level");
        let home_now = home(&s, &ui, t(200));
        assert_eq!(home_now.notice, text::maia_level_chosen(EN, 1200));
        let later = home(&s, &ui, t(5000));
        assert_eq!(
            (later.notice.as_str(), later.opponent.as_str()),
            ("", "Maia 1200 · 15+10")
        );
        let blitz = Cadence::Game(TimeControl::fischer(3, 2));
        ui.on_board_command(&mut s, BoardCommand::Time(blitz), t(6000));
        assert_eq!(home(&s, &ui, t(12_000)).opponent, "Maia 1200 · 3+2");
        ui.on_board_command(&mut s, BoardCommand::Engine(1), t(13_000));
        assert_eq!(home(&s, &ui, t(20_000)).opponent, "Gaia · 3+2");
        ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(21_000));
        assert!(matches!(shown(&s, &ui, t(21_100)), View::Analysis(_)));
    }

    /// A game ready at Home whose board is shown wrong: its corrections, then Home once right.
    #[test]
    fn a_wrong_board_at_home_gets_its_corrections() {
        let (mut s, mut ui) = without_gaia();
        read(&mut s, &mut ui, &Board::new(), t(0));
        let knocked = after(&[(Square::G1, Square::D5)]);
        read(&mut s, &mut ui, &knocked, t(1000));
        s.on_tick(t(4000));
        assert!(matches!(shown(&s, &ui, t(4000)), View::FixBoard(_)));
        read(&mut s, &mut ui, &Board::new(), t(5000));
        let _ = home(&s, &ui, t(5000));
    }
}
