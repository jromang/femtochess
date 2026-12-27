//! The voice commands, from the sound of the microphones to the game: a made-up speech and the
//! network that understands it (`femtochess_test_support::Speech`).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use femtochess_core::eboard::{BoardEvent, Lost};
use femtochess_core::shakmaty::{Board, Position};
use femtochess_platform::{AudioIn, Microphone};
use femtochess_test_support::Speech;
use femtochess_ui_model::{Command, Language, TalkView, View};
use femtochess_voice_commands::{RATE, path, words};

use crate::support::{Card, Device, Setup, locked};

/// The samples of a tick.
const TICK: usize = RATE as usize / 20;

/// What is said near the device, and whether its microphones are open.
#[derive(Clone, Default)]
struct Room(Arc<Mutex<Heard>>);

#[derive(Default)]
struct Heard {
    said: VecDeque<f32>,
    open: usize,
    broken: bool,
}

impl Room {
    fn say(&self, sound: Vec<f32>) {
        locked(&self.0).said.extend(sound);
    }

    fn listens(&self) -> bool {
        locked(&self.0).open > 0
    }
}

impl Microphone for Room {
    fn open(&mut self) -> std::io::Result<Box<dyn AudioIn>> {
        let mut heard = locked(&self.0);
        if heard.broken {
            return Err(std::io::ErrorKind::OutOfMemory.into());
        }
        heard.open += 1;
        Ok(Box::new(Open(self.clone())))
    }
}

struct Open(Room);

impl AudioIn for Open {
    fn sample_rate(&self) -> u32 {
        RATE
    }

    /// What was said during a tick; silence once all of it is.
    fn take(&mut self, sound: &mut Vec<f32>) {
        let said = &mut locked(&(self.0).0).said;
        sound.extend((0..TICK).map(|_| said.pop_front().unwrap_or(0.0)));
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        locked(&(self.0).0).open -= 1;
    }
}

/// A device that understands English, without an e-board, in a game.
fn talking(card: &Card) -> (Device, Room, Speech) {
    card.add_engines();
    let speech = Speech::new("en", words(Language::En));
    card.write(&path(Language::En), speech.network());
    let room = Room::default();
    let mut setup = Setup::on(card);
    setup.capabilities.microphone = true;
    setup.microphone = Some(Box::new(room.clone()));
    let mut device = setup.start();
    device.send(BoardEvent::Disconnected(Lost::Unplugged));
    device.tick();
    device.touch(Command::OpenNewGame);
    device.touch(Command::Start);
    device.tick();
    assert!(device.players_turn());
    (device, room, speech)
}

fn talk(device: &Device) -> TalkView {
    match device.view() {
        View::Game(game) => game.talk,
        other => panic!("not the game: {other:?}"),
    }
}

/// Touches the microphone's button, says this, and waits for it to be understood.
fn say(device: &mut Device, room: &Room, speech: &Speech, words: &str) {
    device.touch(Command::Speak);
    assert!(room.listens());
    room.say(speech.say(words.split(' ')));
    // The phrase, the silence that ends it.
    device.until(|_| !room.listens());
    device.until_told(|d| !matches!(talk(d), TalkView::Listening { .. }));
}

#[test]
fn a_game_is_played_by_voice() {
    let card = Card::new("voice-commands");
    let (mut device, room, speech) = talking(&card);
    assert!(!device.session().board_lost(), "nothing waits for a board");
    assert!(matches!(talk(&device), TalkView::Offer(_)));
    say(&mut device, &room, &speech, "knight foxtrot 3");
    assert_eq!(device.plies(), 1);
    device.until(|d| d.plies() == 2);
    assert!(device.players_turn());
    say(&mut device, &room, &speech, "repeat");
    assert_eq!(device.plies(), 2);
    say(&mut device, &room, &speech, "take back");
    device.until(|d| d.players_turn() && d.plies() == 0);
}

#[test]
fn nothing_said_closes_the_microphones() {
    let card = Card::new("voice-silence");
    let (mut device, room, speech) = talking(&card);
    device.touch(Command::Speak);
    device.ticks(20);
    assert!(room.listens());
    device.until(|_| !room.listens());
    assert!(matches!(talk(&device), TalkView::Offer(_)));
    // Not a phrase of the game.
    say(&mut device, &room, &speech, "knight knight");
    let heard = talk(&device);
    assert!(matches!(heard, TalkView::Missed { .. }), "{heard:?}");
    // Closed by a touch, and by a failure.
    device.touch(Command::Speak);
    device.touch(Command::StopSpeaking);
    assert!(!room.listens());
    locked(&room.0).broken = true;
    device.touch(Command::Speak);
    assert!(matches!(talk(&device), TalkView::Offer(_)));
}

/// An e-board plugged in during a game led by voice takes it up once its pieces show it.
#[test]
fn a_board_takes_the_game_up() {
    let card = Card::new("voice-board");
    let (mut device, room, speech) = talking(&card);
    say(&mut device, &room, &speech, "echo 4");
    device.until(|d| d.plies() == 2);
    let trademark = "a board".to_string();
    device.send(BoardEvent::Connected { trademark });
    device.show(&Board::new());
    device.ticks(100);
    assert_eq!(device.plies(), 2, "no new game, nothing to put right");
    assert!(matches!(talk(&device), TalkView::Offer(_)));
    device.show(device.session().game().current().board());
    device.tick();
    assert_eq!(talk(&device), TalkView::Button);
    device.play("d2d4");
    device.until(|d| d.plies() == 3);
}

#[test]
fn a_card_without_the_network_offers_nothing() {
    let card = Card::new("voice-none");
    card.add_engines();
    let mut setup = Setup::on(&card);
    setup.capabilities.microphone = true;
    setup.microphone = Some(Box::new(Room::default()));
    let mut device = setup.start();
    device.touch(Command::OpenNewGame);
    device.touch(Command::Start);
    device.show(&Board::new());
    device.tick();
    assert_eq!(talk(&device), TalkView::Absent);
    device.touch(Command::Speak);
    assert_eq!(talk(&device), TalkView::Absent);
}
