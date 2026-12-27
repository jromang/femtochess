use super::*;
use crate::{HostEffect, HostEvent, View, view};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::{ColorChoice, Preferences};
use femtochess_core::session::{Effect, Settings};
use femtochess_core::shakmaty::Board;
use femtochess_core::shakmaty::uci::UciMove;

/// A player without an e-board, a device that listens in French.
struct Player {
    session: Session,
    ui: Ui,
    now: Duration,
    search: Option<u64>,
    aloud: Vec<Aloud>,
    listening: Option<Question>,
}

impl Player {
    fn new() -> Player {
        let prefs = Preferences {
            language: "fr".into(),
            ..Preferences::default()
        };
        let mut player = Player {
            session: Session::new(Settings::default()),
            ui: Ui::new(prefs, vec![Opponent::HumanLike, Opponent::Strong], 1),
            now: Duration::ZERO,
            search: None,
            aloud: Vec::new(),
            listening: None,
        };
        player.tell(HostEvent::Found(crate::Found::VoiceCommands(vec![
            "fr".into(),
        ])));
        player
    }

    /// In a game, with the white pieces.
    fn playing() -> Player {
        let mut player = Player::new();
        player.touch(Command::OpenNewGame);
        player.touch(Command::Start);
        player.tick();
        player
    }

    fn tell(&mut self, event: HostEvent) {
        self.now += Duration::from_millis(50);
        for effect in self.ui.on(&mut self.session, event, self.now) {
            match effect {
                HostEffect::Session(Effect::Search { id, .. }) => self.search = Some(id),
                HostEffect::Listen(Listening::To(question)) => self.listening = Some(question),
                HostEffect::Listen(Listening::Stop) => {
                    assert!(self.listening.take().is_some(), "it did not listen");
                }
                HostEffect::SayAloud(aloud) => self.aloud.push(aloud),
                _ => {}
            }
        }
    }

    fn tick(&mut self) {
        self.tell(HostEvent::Tick);
    }

    fn touch(&mut self, command: Command) {
        self.tell(HostEvent::Command(command));
    }

    fn uci(&self, uci: &str) -> Move {
        let uci: UciMove = uci.parse().expect("uci");
        uci.to_move(self.session.game().current()).expect("legal")
    }

    /// The host's microphones heard this, and stopped.
    fn hears(&mut self, answer: Answer) {
        assert!(self.listening.take().is_some(), "it does not listen");
        self.tell(HostEvent::Voice(VoiceNews::Understood(answer)));
    }

    fn says(&mut self, meaning: Meaning, words: &str) {
        self.hears(Answer::Heard(Understood {
            meaning,
            words: words.into(),
        }));
    }

    /// Touches the microphone's button, and says a move.
    fn says_move(&mut self, uci: &str, words: &str) {
        self.touch(Command::Speak);
        let m = self.uci(uci);
        self.says(Meaning::Move(m), words);
    }

    fn orders(&mut self, order: Order) {
        self.touch(Command::Speak);
        self.says(Meaning::Order(order), "");
    }

    fn opponent_plays(&mut self, uci: &str) {
        let (id, m) = (self.search.take().expect("a search"), self.uci(uci));
        self.session.on_engine_move(id, m, self.now);
        self.tick();
    }

    fn game(&self) -> crate::GameView {
        match view(&self.session, &self.ui, "Maia 1500", self.now) {
            View::Game(game) => game,
            other => panic!("not the game: {other:?}"),
        }
    }

    fn moves(&self) -> usize {
        self.session.game().ply_count()
    }
}

#[test]
fn a_game_is_played_without_a_board() {
    let mut p = Player::playing();
    assert!(p.ui.led_by_voice(&p.session));
    assert_eq!(p.game().talk, TalkView::Offer("Toucher et parler".into()));
    p.says_move("e2e4", "Echo 4");
    let game = p.game();
    assert_eq!(
        (game.headline.as_str(), game.detail.as_str()),
        ("e4", "« Echo 4 »")
    );
    assert_eq!(game.actions.len(), 1);
    // The opponent's move needs nobody to make it.
    p.opponent_plays("e7e5");
    let game = p.game();
    assert_eq!(
        (game.headline.as_str(), p.session.phase()),
        ("e5", Phase::HumanToMove)
    );
    assert_eq!(game.actions[1].command, Command::Undo);
    assert!(p.session.clock().running().is_some());
}

#[test]
fn the_opponent_begins_when_the_player_has_black() {
    let mut p = Player::new();
    p.touch(Command::OpenNewGame);
    p.touch(Command::Color(ColorChoice::Black));
    p.touch(Command::Start);
    p.tick();
    p.opponent_plays("d2d4");
    assert_eq!((p.moves(), p.session.phase()), (1, Phase::HumanToMove));
}

#[test]
fn a_move_misheard_is_taken_back() {
    let mut p = Player::playing();
    p.says_move("d2d4", "Delta 4");
    p.touch(Command::NotWhatISaid);
    p.tick();
    assert_eq!((p.moves(), p.session.phase()), (0, Phase::HumanToMove));
    assert!(!p.session.aids().taken_back, "no help to the player");
    // Or by saying "no", even once the opponent has answered: a takeback then.
    p.says_move("b2b4", "Bravo 4");
    p.opponent_plays("e7e5");
    p.orders(Order::No);
    p.tick();
    assert_eq!((p.moves(), p.session.aids().taken_back), (0, true));
    assert_eq!(
        p.game().caption,
        "2 coups repris",
        "nothing was wrong on a board"
    );
}

#[test]
fn two_moves_alike_are_asked_about() {
    let mut p = Player::playing();
    p.touch(Command::Speak);
    let two = [p.uci("b2b4"), p.uci("d2d4")];
    p.hears(Answer::Unsure(two));
    assert!(matches!(&p.listening, Some(Question::Which(_, moves)) if *moves == two));
    let TalkView::Which { title, moves } = p.game().talk else {
        panic!("not asked");
    };
    assert_eq!(title, "Bravo ou Delta ?");
    assert_eq!(
        moves,
        [
            ("Bravo 4".into(), "b4".into()),
            ("Delta 4".into(), "d4".into())
        ]
    );
    // Nobody answers: the question stays, a touch answers it.
    p.listening = None;
    p.tell(HostEvent::Voice(VoiceNews::Nothing));
    assert!(matches!(p.game().talk, TalkView::Which { .. }));
    p.touch(Command::PickSaid(1));
    assert_eq!((p.moves(), p.game().headline.as_str()), (1, "d4"));
}

#[test]
fn what_tells_two_moves_apart() {
    let mut p = Player::playing();
    p.session.new_game_from(
        femtochess_test_support::position("4k3/8/8/8/R7/5N2/8/RN2K3 w - - 0 1"),
        Orientation::WhiteBottom,
        p.now,
    );
    let asked = |a: &str, b: &str| match which_view(Language::En, &p.session, [p.uci(a), p.uci(b)])
    {
        TalkView::Which { title, moves } => (title, moves.map(|(long, _)| long)),
        other => panic!("{other:?}"),
    };
    let of = |title: &str, a: &str, b: &str| (title.to_string(), [a.to_string(), b.to_string()]);
    assert_eq!(
        asked("b1d2", "f3d2"),
        of("Bravo or Foxtrot?", "Bravo", "Foxtrot")
    );
    assert_eq!(asked("a1a2", "a4a2"), of("1 or 4?", "1", "4"));
    assert_eq!(
        asked("b1c3", "a4c4"),
        of("Knight or Rook?", "Knight", "Rook")
    );
    assert_eq!(asked("a4a5", "a4a6"), of("5 or 6?", "Alpha 5", "Alpha 6"));
}

#[test]
fn giving_up_is_asked_twice() {
    let mut p = Player::playing();
    p.says_move("e2e4", "e4");
    p.opponent_plays("e7e5");
    for (answer, over) in [(Order::No, false), (Order::Yes, true)] {
        p.orders(Order::Resign);
        let TalkView::Sure { hint, .. } = p.game().talk else {
            panic!("not asked");
        };
        assert_eq!(hint, "Dites « oui » ou « non »");
        assert_eq!(p.game().actions.len(), 2);
        p.says(Meaning::Order(answer), "");
        assert_eq!(matches!(p.session.phase(), Phase::Over(_)), over);
        assert_eq!(p.moves(), 2, "\"no\" takes nothing back here");
    }
    assert_eq!(p.game().talk, TalkView::Absent, "the game is over");
}

#[test]
fn questions_are_answered() {
    let mut p = Player::playing();
    p.orders(Order::Repeat);
    assert_eq!(p.aloud, [], "nothing was played");
    p.says_move("d2d4", "d4");
    p.opponent_plays("d7d5");
    p.orders(Order::LastMove);
    let [Aloud::Move(before, m)] = &p.aloud[..] else {
        panic!("{:?}", p.aloud);
    };
    assert!(before.is_legal(*m));
    p.orders(Order::WhereIsTheQueen);
    assert_eq!(p.aloud[1], Aloud::Piece(Role::Queen, Square::D1));
    assert_eq!(p.game().caption, "Votre dame : d1 · la sienne : d8");
    p.orders(Order::TimeLeft);
    assert!(p.game().caption.starts_with("Il vous reste "));
}

#[test]
fn nobody_speaks_or_nothing_is_understood() {
    let mut p = Player::playing();
    p.touch(Command::Speak);
    p.tell(HostEvent::Voice(VoiceNews::Level(40)));
    assert!(matches!(
        p.game().talk,
        TalkView::Listening { level: 40, .. }
    ));
    p.hears(Answer::Missed);
    let TalkView::Missed { hint, .. } = p.game().talk else {
        panic!("understood?");
    };
    assert_eq!(hint, "Essayez « fou Alpha 4 », avec les mots radio");
    p.touch(Command::Speak);
    p.listening = None;
    p.tell(HostEvent::Voice(VoiceNews::Nothing));
    assert!(matches!(p.game().talk, TalkView::Offer(_)));
    // What comes too late is not listened to any more.
    let m = p.uci("e2e4");
    let words = String::new();
    let late = Understood {
        meaning: Meaning::Move(m),
        words,
    };
    p.tell(HostEvent::Voice(VoiceNews::Understood(Answer::Heard(late))));
    assert_eq!(p.moves(), 0);
}

#[test]
fn any_other_touch_and_any_change_of_the_game_stop_it() {
    let mut p = Player::playing();
    p.touch(Command::Speak);
    p.touch(Command::OpenMore);
    assert_eq!(p.listening, None);
    p.touch(Command::CloseMore);
    p.touch(Command::Speak);
    let m = p.uci("e2e4");
    p.session.keyboard_position(Some(m), p.now);
    p.tick();
    assert_eq!(p.listening, None);
}

/// With an e-board, the pieces say the moves: the voice asks and orders.
#[test]
fn with_a_board_the_voice_gives_orders_only() {
    let mut p = Player::new();
    p.tell(HostEvent::BoardLink(true));
    let codes = codes_from_board(&Board::new(), Orientation::WhiteBottom);
    p.session.on_board(&codes, p.now);
    p.tell(HostEvent::BoardRead);
    p.ui.show_game();
    assert!(!p.ui.led_by_voice(&p.session));
    assert_eq!(p.game().talk, TalkView::Button);
    p.touch(Command::Speak);
    assert!(matches!(p.listening, Some(Question::Orders(_))));
    let m = p.uci("e2e4");
    p.says(Meaning::Move(m), "e4");
    assert_eq!(p.moves(), 0);
    // It is unplugged: the player may go on without it.
    p.tell(HostEvent::BoardLink(false));
    p.session.on_board_lost(p.now);
    p.tick();
    assert!(p.session.board_lost(), "nothing goes on by itself");
    p.says_move("e2e4", "e4");
    assert_eq!((p.moves(), p.ui.led_by_voice(&p.session)), (1, true));
    assert!(!p.session.board_lost());
}

/// Someone who plays from a browser is not to have moves taken back under their eyes.
#[test]
fn a_game_against_a_browser_is_played_on_the_board() {
    let mut p = Player::playing();
    p.session.invite_browser(Color::White, p.now);
    p.tick();
    assert!(!p.ui.led_by_voice(&p.session));
    assert_eq!(p.game().talk, TalkView::Absent);
    p.touch(Command::Speak);
    assert_eq!(p.listening, None);
}

#[test]
fn without_the_language_or_the_microphones_there_is_nothing_to_touch() {
    for spoil in [
        |p: &mut Player| p.ui.spoken.languages.clear(),
        |p: &mut Player| p.ui.capabilities.microphone = false,
        |p: &mut Player| p.ui.prefs.voice_commands = VoiceCommands::Off,
    ] {
        let mut p = Player::playing();
        spoil(&mut p);
        assert_eq!(p.game().talk, TalkView::Absent);
        p.touch(Command::Speak);
        assert_eq!(p.listening, None);
    }
}

#[test]
fn the_settings_say_what_there_is() {
    let mut p = Player::new();
    p.touch(Command::OpenSettings);
    let row = |p: &Player| p.ui.spoken_row().expect("a row");
    assert_eq!(row(&p).value, "Toucher pour parler");
    p.touch(Command::OpenVoiceCommands);
    let View::Settings(page) = view(&p.session, &p.ui, "", p.now) else {
        panic!("not its page");
    };
    let kinds: Vec<_> = page.rows.iter().map(|r| (r.kind, r.enabled)).collect();
    assert_eq!(
        kinds,
        [
            (RowKind::Choice(true), true),
            (RowKind::Choice(false), false),
            (RowKind::Choice(false), false),
            (RowKind::Choice(false), true),
            (RowKind::Link, true),
        ]
    );
    p.touch(Command::OpenWhatToSay);
    let View::Sayings(says) = view(&p.session, &p.ui, "", p.now) else {
        panic!("not what to say");
    };
    assert_eq!(says.sayings[0].1, "cavalier f3 · Delta 4 · petit roque");
    p.touch(Command::CloseSettings);
    p.touch(Command::SetVoiceCommands(VoiceCommands::Off));
    assert_eq!(row(&p).value, "Désactivées");
    p.ui.spoken.languages.clear();
    assert!(!row(&p).enabled);
}
