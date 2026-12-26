//! A phone's chess app on the e-board, through the Pegasus emulation.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use femtochess_core::shakmaty::{Board, Position};
use femtochess_platform::{BleEvent, BleUart};
use femtochess_ui_model::View;

use crate::support::{Card, Device, Setup, locked};

/// The app: what it does next, and what the board told it.
#[derive(Clone, Debug, Default)]
struct PhoneApp(Arc<Mutex<Link>>);

#[derive(Debug, Default)]
struct Link {
    events: VecDeque<BleEvent>,
    told: Vec<Vec<u8>>,
}

impl PhoneApp {
    fn does(&self, event: BleEvent) {
        locked(&self.0).events.push_back(event);
    }

    /// What the board told it since the last time.
    fn told(&self) -> Vec<Vec<u8>> {
        std::mem::take(&mut locked(&self.0).told)
    }
}

impl BleUart for PhoneApp {
    fn poll(&mut self) -> Option<BleEvent> {
        locked(&self.0).events.pop_front()
    }

    fn notify(&mut self, message: &[u8]) {
        locked(&self.0).told.push(message.to_vec());
    }
}

/// The app takes the e-board over from the game: it hears of the moves, and the squares it lights
/// are lit; gone, it leaves the game as it was.
#[test]
fn a_phone_app_takes_the_board_over_for_a_while() {
    let card = Card::new("phone");
    let app = PhoneApp::default();
    let mut setup = Setup::on(&card);
    setup.capabilities.ble = true;
    let mut device = setup.start_with(|parts| parts.phone = Some(Box::new(app.clone())));
    let start = Board::new();
    device.show(&start);
    device.until(Device::players_turn);

    app.does(BleEvent::Connected);
    // The key that unlocks the board, as the apps send it.
    app.does(BleEvent::Received(vec![
        99, 7, 190, 245, 174, 221, 169, 95, 0,
    ]));
    device.tick();
    assert!(matches!(device.view(), View::PhoneApp(_)));
    app.told();
    device.play("e2e4");
    device.tick();
    assert!(!app.told().is_empty(), "the move");
    assert_eq!(device.plies(), 0, "not the game's");
    // Two squares lit, in the board's numbering: 0 is a8, 63 is h1.
    app.does(BleEvent::Received(vec![96, 7, 5, 7, 0, 1, 62, 45, 0]));
    device.tick();
    let View::PhoneApp(asks) = device.view() else {
        panic!("the app's screen: {:?}", device.view())
    };
    assert_eq!(asks.from, "g1");
    assert!(asks.to.ends_with("f3"), "{}", asks.to);
    assert_eq!(device.board_lights().len(), 2);

    app.does(BleEvent::Disconnected);
    device.show(&start);
    device.tick();
    assert!(!matches!(device.view(), View::PhoneApp(_)));
    assert!(device.board_lights().is_empty());
    device.until(Device::players_turn);
    device.play("d2d4");
    device.until(|device| device.plies() == 1);
}

/// An app that connects while the engine thinks: the search stops, a browser may start nothing,
/// and the game goes on once the app is gone.
#[test]
fn a_phone_app_waits_for_no_engine() {
    let card = Card::new("phone-thinking");
    card.add_engines();
    let app = PhoneApp::default();
    let mut setup = Setup::on(&card);
    setup.capabilities.ble = true;
    let mut device = setup.start_with(|parts| parts.phone = Some(Box::new(app.clone())));
    device.show(&Board::new());
    device.until(Device::players_turn);
    device.cast.hold("Maia");
    device.play("e2e4");
    device.until(|device| device.cast.holds_one());
    app.does(BleEvent::Connected);
    device.tick();
    assert!(!device.cast.holds_one(), "stopped");
    assert!(device.session().suspended());
    let state = device.state();
    assert_eq!(state.review_ready, Some(false));
    assert_eq!(state.practice_ready, Some(false));
    device.cast.release("Maia");
    device.ticks(20);
    assert!(!device.engine_moved());
    app.does(BleEvent::Disconnected);
    device.tick();
    device.show(device.session().game().current().board());
    device.until(Device::engine_moved);
    assert_eq!(device.plies(), 1);
}
