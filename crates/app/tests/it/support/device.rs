//! The application on its hardware in memory.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use femtochess_app::{App, Config, Makers, Network, NewsFrom, OpenSpeaker, Parts, TICK};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::eboard::{BoardEvent, BoardRequest};
use femtochess_core::preferences::Opponent;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Position, Role, Square};
use femtochess_platform::{
    Capabilities, MemorySecrets, Microphone, Secrets, Threads, Update, Uptime,
};
use femtochess_ui_model::{Command, UpdateState, WifiState};
use femtochess_web::api::{self, Anchor, Answer, Question, Reply, Settings, State, WebError};
use femtochess_web::{Job, Outcome, Request};

use super::{Card, Cast, DEC_15_2330, HANG, Human, Plain, SharedStore, TestClock};
use super::{Time, silent_network};

/// How many ticks a test waits for something: twenty seconds of the device's time.
const PATIENCE: usize = 400;

/// A board with a screen and an e-board link, nothing else: no sound, no radio.
pub(crate) fn capabilities(eboard: bool) -> Capabilities {
    Capabilities {
        screen: Some(femtochess_platform::Screen {
            width: 480,
            height: 480,
            pixel_pitch_um: 99,
            touch: true,
        }),
        eboard,
        card: true,
        ble: false,
        wifi: false,
        audio_out: false,
        microphone: false,
        engine_memory: 32 << 20,
        maia_and_gaia: false,
        cores: 2,
        failed: Vec::new(),
    }
}

/// A device to switch on: a test changes what it needs to.
pub(crate) struct Setup<'a> {
    card: &'a Card,
    pub(crate) capabilities: Capabilities,
    pub(crate) config: Config,
    pub(crate) cast: Cast,
    pub(crate) store: SharedStore,
    pub(crate) secrets: MemorySecrets,
    pub(crate) clock: TestClock,
    /// The threads, when they are not the cast's.
    pub(crate) threads: Option<Arc<dyn Threads>>,
    /// The time since the start, when it is not the test's.
    pub(crate) uptime: Option<Box<dyn Uptime>>,
    pub(crate) network: Option<Network>,
    pub(crate) update: Option<Box<dyn Update>>,
    pub(crate) speaker: Option<OpenSpeaker>,
    pub(crate) microphone: Option<Box<dyn Microphone>>,
}

impl<'a> Setup<'a> {
    /// A device with an e-board, `card` in it. Maia and Gaia are stand-ins, there when the card
    /// has their files ([`Card::add_engines`]); else the provisional engine plays.
    pub(crate) fn on(card: &'a Card) -> Setup<'a> {
        let cast = Cast::default();
        let config = Config {
            seed: 1,
            makers: cast.makers(Human::maia, Plain::gaia),
            ..Config::default()
        };
        Setup {
            card,
            capabilities: capabilities(true),
            config,
            cast,
            store: SharedStore::default(),
            secrets: MemorySecrets::default(),
            clock: TestClock::at(Some(DEC_15_2330)),
            threads: None,
            uptime: None,
            network: None,
            update: None,
            speaker: None,
            microphone: None,
        }
    }

    /// The same without a link to an e-board.
    pub(crate) fn without_board(card: &'a Card) -> Setup<'a> {
        let mut setup = Setup::on(card);
        setup.capabilities.eboard = false;
        setup
    }

    /// With these engines in place of the usual stand-ins.
    pub(crate) fn engines(mut self, makers: impl FnOnce(&Cast) -> Makers) -> Setup<'a> {
        self.config.makers = makers(&self.cast);
        self
    }

    /// Maia and Gaia fit in memory together, or not.
    pub(crate) fn together(mut self, together: bool) -> Setup<'a> {
        self.capabilities.maia_and_gaia = together;
        self
    }

    pub(crate) fn store(mut self, store: &SharedStore) -> Setup<'a> {
        self.store = store.clone();
        self
    }

    /// Switches the device on.
    pub(crate) fn start(self) -> Device {
        self.start_with(|_| {})
    }

    /// The same, the host's parts changed first.
    pub(crate) fn start_with(self, change: impl FnOnce(&mut Parts)) -> Device {
        let time = Time::default();
        let (events, board) = mpsc::channel();
        let (asked, requests) = mpsc::channel();
        let secrets = self.secrets;
        let mut parts = Parts {
            capabilities: self.capabilities,
            card: self.card.to_path_buf(),
            store: Box::new(self.store),
            clock: Box::new(self.clock),
            uptime: self.uptime.unwrap_or_else(|| Box::new(time.clone())),
            secrets: Box::new(move || Box::new(secrets.clone()) as Box<dyn Secrets>),
            threads: self.threads.unwrap_or_else(|| Arc::new(self.cast.clone())),
            board: Some(board),
            board_requests: Some(asked),
            speaker: self.speaker,
            microphone: self.microphone,
            phone: None,
            // Its radio is off, unless the capabilities have Wi-Fi.
            network: Some(self.network.unwrap_or_else(silent_network)),
            free_space: Some(Arc::new(|| Ok(1 << 30))),
            update: self.update,
        };
        change(&mut parts);
        let app = App::new(self.config, parts).expect("the application starts");
        self.cast.settle();
        Device {
            app,
            time,
            cast: self.cast,
            events,
            requests,
        }
    }

    /// Switches it on, the pieces on their squares: the player has White, and the move.
    pub(crate) fn play(self) -> Device {
        let mut device = self.start();
        device.show(&Board::new());
        device.until(Device::players_turn);
        device
    }
}

/// A device switched on: [`App`], and what is around it.
pub(crate) struct Device {
    app: App,
    pub(crate) time: Time,
    pub(crate) cast: Cast,
    events: Sender<BoardEvent>,
    /// What the application asks of the e-board.
    pub(crate) requests: Receiver<BoardRequest>,
}

impl Deref for Device {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for Device {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

impl Device {
    /// A tick, as a host's loop does it; then the engines do what they were asked.
    pub(crate) fn tick(&mut self) {
        self.pass(TICK);
    }

    /// Ticks once, `time` after the last tick.
    pub(crate) fn pass(&mut self, time: Duration) {
        self.time.pass(time);
        self.app.tick();
        self.cast.settle();
    }

    pub(crate) fn ticks(&mut self, count: usize) {
        for _ in 0..count {
            self.tick();
        }
    }

    /// Ticks until `done`.
    #[track_caller]
    pub(crate) fn until(&mut self, done: impl Fn(&Device) -> bool) {
        for _ in 0..PATIENCE {
            if done(self) {
                return;
            }
            self.tick();
        }
        panic!(
            "still not done: {:?}, {:?}",
            self.session().phase(),
            self.view()
        );
    }

    /// Ticks until `done`, which comes from a thread that the cast does not know (a small engine's):
    /// the device's time stands still meanwhile.
    #[track_caller]
    pub(crate) fn until_told(&mut self, done: impl Fn(&Device) -> bool) {
        let begun = Instant::now();
        while !done(self) {
            assert!(begun.elapsed() < HANG, "nothing came: {:?}", self.view());
            self.pass(Duration::ZERO);
            std::thread::yield_now();
        }
    }

    /// A touch on the screen, what the engines are asked for it done.
    pub(crate) fn touch(&mut self, command: Command) {
        self.app.command(command);
        self.cast.settle();
    }

    /// A new game against `opponent`, from the New game screen.
    pub(crate) fn new_game_against(&mut self, opponent: Opponent) {
        for command in [
            Command::OpenNewGame,
            Command::Opponent(opponent),
            Command::Start,
        ] {
            self.touch(command);
        }
    }

    pub(crate) fn send(&self, event: BoardEvent) {
        self.events.send(event).expect("the application listens");
    }

    /// The e-board shows `board`, White at its bottom.
    pub(crate) fn show(&self, board: &Board) {
        self.show_from(board, Orientation::WhiteBottom);
    }

    pub(crate) fn show_from(&self, board: &Board, orientation: Orientation) {
        self.send(BoardEvent::Pieces(codes_from_board(board, orientation)));
    }

    /// The player moves on the e-board, from the game's position.
    pub(crate) fn play(&self, uci: &str) {
        let mut position = self.session().game().current().clone();
        let uci: UciMove = uci.parse().expect("UCI");
        let m = uci.to_move(&position).expect("legal");
        position.play_unchecked(m);
        self.show(position.board());
    }

    /// The engine's move, made on the e-board.
    pub(crate) fn play_engines_move(&self) {
        self.show(&self.session().expected_board());
    }

    /// The kings alone in the centre: White wins.
    #[track_caller]
    pub(crate) fn end_the_game(&mut self) {
        let mut kings = Board::empty();
        kings.set_piece_at(Square::E4, Role::King.of(Color::White));
        kings.set_piece_at(Square::D5, Role::King.of(Color::Black));
        self.show(&kings);
        self.until(|device| matches!(device.session().phase(), Phase::Over(_)));
    }

    pub(crate) fn players_turn(&self) -> bool {
        self.session().phase() == Phase::HumanToMove
    }

    pub(crate) fn engine_moved(&self) -> bool {
        matches!(self.session().phase(), Phase::EngineMoveToPlay(_))
    }

    pub(crate) fn plies(&self) -> usize {
        self.session().game().ply_count()
    }

    /// What the Web server asks the application, and its outcome.
    pub(crate) fn web(&mut self, job: Job) -> Outcome {
        let (request, answer) = Request::new(job);
        self.app.answer_web(request);
        answer.try_recv().expect("an answer at once")
    }

    /// The game as the paired browser sees it.
    pub(crate) fn state(&mut self) -> State {
        self.state_for(false)
    }

    pub(crate) fn state_for(&mut self, spectator: bool) -> State {
        match self.web(Job::State { spectator }) {
            Ok(Reply::State(state)) => *state,
            other => panic!("no state: {other:?}"),
        }
    }

    pub(crate) fn settings(&mut self) -> Settings {
        match self.web(Job::Settings) {
            Ok(Reply::Settings(settings)) => *settings,
            other => panic!("no settings: {other:?}"),
        }
    }

    pub(crate) fn ask(&mut self, question: Question) -> Result<Answer, WebError> {
        match self.web(Job::Ask(question))? {
            Reply::Answer(answer) => Ok(answer),
            other => panic!("no answer: {other:?}"),
        }
    }

    /// The game as it is, for a browser's command.
    pub(crate) fn anchor(&mut self) -> Anchor {
        let State { id, ply, fen, .. } = self.state();
        Anchor { id, ply, fen }
    }

    /// A browser's command for the game as it is.
    pub(crate) fn order(&mut self, command: api::Command) -> Outcome {
        let game = self.anchor();
        self.order_for(&game, command)
    }

    /// A browser's command for the game that it saw.
    pub(crate) fn order_for(&mut self, game: &Anchor, command: api::Command) -> Outcome {
        self.web(Job::Command {
            game: game.clone(),
            command: Box::new(command),
        })
    }

    /// Follows the updates' news until `done`.
    #[track_caller]
    pub(crate) fn until_update(&mut self, done: impl Fn(&UpdateState) -> bool) {
        while !done(self.ui().update_state()) {
            let came = self.wait_for(NewsFrom::Updates, HANG);
            assert!(came, "no news after {:?}", self.ui().update_state());
        }
    }

    /// Follows the radio's news until it is on a network.
    pub(crate) fn until_connected(&mut self) {
        while !matches!(self.ui().wifi(), WifiState::Connected { .. }) {
            assert!(self.wait_for(NewsFrom::Wifi, HANG), "no news of Wi-Fi");
        }
    }
}
