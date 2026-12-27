//! The voice commands' screens: a game that the player's voice leads, without an e-board, and one
//! on an e-board, where it gives orders.

use std::time::Duration;

use femtochess_core::shakmaty::{Board, File, Move, Role};
use femtochess_i18n::Language;
use femtochess_voice_commands::{Answer, Meaning, Order, Understood, piece_name, radio_word};

use super::{Sample, Table, legal};
use crate::{Command, Found, HostEffect, HostEvent, VoiceNews};

/// A device that listens.
fn listening(language: Language) -> Table {
    let mut t = Table::new(language);
    let code = language.code().to_string();
    t.ui.found(Found::VoiceCommands(vec![code]));
    t
}

impl Table {
    /// The microphone's button touched, and this heard.
    fn hear(&mut self, answer: Answer) {
        self.touch([Command::Speak]);
        self.tell(HostEvent::Voice(VoiceNews::Understood(answer)));
    }

    fn say(&mut self, meaning: Meaning, words: &str) {
        let words = words.to_string();
        self.hear(Answer::Heard(Understood { meaning, words }));
    }

    /// The player says each of these moves, the opponent answers the next one.
    fn talk(&mut self, line: &str) {
        for pair in line.split_whitespace().collect::<Vec<_>>().chunks(2) {
            let [said, answered] = pair else {
                continue;
            };
            self.play_said(said, said);
            self.now += Duration::from_secs(7);
            let reply = self.legal(answered);
            if let Some((id, _)) = self.search.take() {
                self.session.on_engine_move(id, reply, self.now);
            }
            self.tell(HostEvent::Tick);
        }
    }

    fn play_said(&mut self, uci: &str, words: &str) {
        self.step();
        self.touch([Command::Speak]);
        let m = self.legal(uci);
        let words = words.to_string();
        let meaning = Meaning::Move(m);
        let heard = VoiceNews::Understood(Answer::Heard(Understood { meaning, words }));
        for effect in self.tell(HostEvent::Voice(heard)) {
            if let HostEffect::Session(effect) = effect {
                self.ask(std::slice::from_ref(&effect));
            }
        }
    }

    fn legal(&self, uci: &str) -> Move {
        legal(self.session.game().current(), uci)
    }
}

/// After 3... a6 of the Ruy Lopez, all said.
fn ruy_lopez(language: Language) -> Table {
    let mut t = listening(language);
    t.touch([Command::OpenNewGame, Command::Start]);
    t.tell(HostEvent::Tick);
    t.talk("e2e4 e7e5 g1f3 b8c6 f1b5 a7a6");
    t
}

pub(super) const SPOKEN: [Sample; 11] = [
    ("spoken-turn", ruy_lopez),
    ("spoken-listening", |l| {
        let mut t = ruy_lopez(l);
        t.touch([Command::Speak]);
        t.tell(HostEvent::Voice(VoiceNews::Level(80)));
        t
    }),
    ("spoken-heard", |l| {
        let mut t = ruy_lopez(l);
        let bishop = piece_name(l, Role::Bishop);
        let words = format!("{bishop} {} 4", radio_word(l, File::A));
        t.play_said("b5a4", &words);
        t
    }),
    ("spoken-which", |l| {
        let mut t = ruy_lopez(l);
        let two = [t.legal("b2b4"), t.legal("d2d4")];
        t.hear(Answer::Unsure(two));
        t
    }),
    ("spoken-which-piece", |l| {
        let mut t = ruy_lopez(l);
        let two = [t.legal("b5e2"), t.legal("d1e2")];
        t.hear(Answer::Unsure(two));
        t
    }),
    ("spoken-missed", |l| {
        let mut t = ruy_lopez(l);
        t.hear(Answer::Missed);
        t
    }),
    ("spoken-resign", |l| {
        let mut t = ruy_lopez(l);
        t.say(Meaning::Order(Order::Resign), "");
        t
    }),
    ("spoken-queens", |l| {
        let mut t = ruy_lopez(l);
        t.say(Meaning::Order(Order::WhereIsTheQueen), "");
        t
    }),
    // On an e-board: the microphone in its corner.
    ("spoken-with-a-board", |l| {
        let mut t = listening(l);
        t.tell(HostEvent::BoardLink(true));
        t.show(&Board::new());
        t.moves("e2e4 e7e5 g1f3 b8c6");
        t
    }),
    ("spoken-settings", |l| {
        let mut t = listening(l);
        t.touch([Command::OpenSettings, Command::OpenVoiceCommands]);
        t
    }),
    ("spoken-what-to-say", |l| {
        let mut t = listening(l);
        t.touch([Command::OpenSettings, Command::OpenWhatToSay]);
        t
    }),
];
