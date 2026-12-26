//! A phone's chess app on the e-board, through the Pegasus emulation.

use femtochess_audio::Cue;
use femtochess_eboard_proto::pegasus::{self, PegasusBoard};
use femtochess_platform::{BleEvent, BleUart};
use log::info;

use crate::App;

/// The board that a phone's app sees, and its link.
pub(crate) struct Phone {
    uart: Box<dyn BleUart>,
    pub(crate) board: PegasusBoard,
}

impl Phone {
    pub(crate) fn new(uart: Box<dyn BleUart>) -> Phone {
        Phone {
            uart,
            board: PegasusBoard::new(*b"10001", *b"1000000001"),
        }
    }

    fn send_notifications(&mut self) {
        for message in self.board.take_notifications() {
            self.uart.notify(&message);
        }
    }
}

impl App {
    /// The app's connection, its commands, and what to send it.
    pub(super) fn serve_phone(&mut self) {
        while let Some(event) = self.phone.as_mut().and_then(|phone| phone.uart.poll()) {
            let now = self.now();
            match event {
                BleEvent::Connected => {
                    info!("phone app connected");
                    if let (Some(phone), Some(codes)) = (self.phone.as_mut(), self.board.pieces()) {
                        phone.board.set_pieces(codes);
                    }
                    let effects = self.ui.phone_connected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Disconnected => {
                    info!("phone app disconnected");
                    let effects = self.ui.phone_disconnected(&mut self.session, now);
                    self.run(effects);
                }
                BleEvent::Received(data) => {
                    let events = self.phone.as_mut().map(|phone| phone.board.receive(&data));
                    for event in events.unwrap_or_default() {
                        self.follow_phone(event);
                    }
                }
            }
        }
        if let Some(phone) = self.phone.as_mut() {
            phone.send_notifications();
        }
    }

    fn follow_phone(&mut self, event: pegasus::Event) {
        match event {
            pegasus::Event::Unlocked => info!("phone app unlocked the board"),
            pegasus::Event::Leds(leds) => {
                let orientation = self.session.field_orientation();
                let squares = leds.fields.iter().map(|&f| orientation.square(f)).collect();
                self.ui.phone_lights(squares);
                self.sound.play(Cue::EngineMove);
            }
            pegasus::Event::LedsOff => self.ui.phone_lights(Vec::new()),
        }
    }
}
