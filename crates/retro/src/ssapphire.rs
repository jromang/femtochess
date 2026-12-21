//! Novag Star Sapphire V1.01. The H8S runs the original program. Model the
//! undumped touch/LCD controller at the pins and SCI0 byte boundary, using
//! the reset sequence and RXI0 handler in the user's ROM. See tools/vintage/h8s.md.

use crate::{
    cpu::h8s::{Board, Cpu},
    follow::{Clocked, Halt, Hands, Shown, move_from_to, target},
    opponent::{self, Program},
};
use shakmaty::{Chess, File, Move, Rank, Role, Square};
use std::cell::Cell;

pub(crate) const SET: &str = "ssapphire";
const HZ: u64 = 25_000_000;
const GO: u8 = 0x87;

fn code(square: Square) -> u8 {
    ((7 - u8::from(square.rank())) << 4) | u8::from(square.file())
}

fn square(code: u8) -> Square {
    let code = u32::from(code);
    // Bits 7 and 3 also carry move flags (e.g. captures and promotions).
    Square::from_coords(File::new(code & 7), Rank::new(7 - (code >> 4 & 7)))
}

#[derive(Clone, Debug, Default)]
struct Panel {
    reset: Cell<u8>,
    power: Cell<bool>,
    request: bool,
    clock: bool,
    index: u8,
    frame: [u8; 6],
    shown: Option<[u8; 3]>,
    #[cfg(test)]
    serial: Vec<u8>,
    #[cfg(test)]
    lcd: Vec<u8>,
}

impl Board for Panel {
    fn pins(&self, _: u64, port: u8) -> u8 {
        match port {
            // At reset the H8S mirrors P34 and P32 inverted on P35 and P30.
            // Two low/high exchanges on each input, then PF0 falls.
            2 => {
                let step = self.reset.get();
                self.reset.set(step.saturating_add(1));
                match step {
                    2 | 4 => 0xef,
                    6 | 8 => 0xfb,
                    _ => 0xff,
                }
            }
            14 if self.power.replace(true) => 0xfe,
            _ => 0xff,
        }
    }

    fn drive(&mut self, _: u64, port: u8, data: u8, mask: u8) {
        if port == 2 {
            let request = data & mask & 0x20 != 0;
            if request != self.request {
                self.request = request;
                self.clock = request;
                self.index = 0;
            }
        }
    }

    fn serial(&mut self, _: u64, channel: u8, byte: u8) {
        if channel != 0 {
            #[cfg(test)]
            self.serial.push(byte);
        } else if self.request {
            #[cfg(test)]
            self.lcd.push(!byte);
            // One clocked transfer per byte while P35 is high. Invert the
            // queued bytes. The LCD move command has five payload bytes.
            if let Some(slot) = self.frame.get_mut(usize::from(self.index)) {
                *slot = !byte;
            }
            self.index = self.index.saturating_add(1);
            if self.index == 6
                && let [5, 0x81, from, to, piece, _] = self.frame
            {
                self.shown = Some([from, to, piece]);
            }
            self.clock = true;
        }
    }
}

#[derive(Clone, Debug)]
struct Machine {
    cpu: Cpu,
    panel: Panel,
}

pub(crate) fn engine(bytes: &[u8]) -> Option<Box<dyn femtochess_engines::Engine>> {
    if bytes.len() != 0x80000 {
        return None;
    }
    opponent::engine(SET, Machine::new(bytes))
}

impl Machine {
    fn new(bytes: &[u8]) -> Self {
        Self {
            cpu: Cpu::word_swapped(bytes),
            panel: Panel::default(),
        }
    }

    fn advance(&mut self, clocks: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let until = self.cpu.now() + clocks;
        while self.cpu.now() < until {
            if std::mem::take(&mut self.panel.clock) {
                self.cpu.receive(0, 0xaa);
            }
            // The exact external clock is unknown. Allow the RXI0 handler
            // to prepare each next byte before clocking it out.
            let step = if self.panel.request { 1_000 } else { 10_000 };
            self.cpu
                .run(&mut self.panel, step.min(until - self.cpu.now()), stop)?;
        }
        Ok(())
    }

    fn tap(&mut self, input: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let deadline = self.cpu.now() + HZ / 10;
        while self.panel.request {
            if self.cpu.now() >= deadline {
                return Err(Halt::Crashed);
            }
            self.advance(1_000, stop)?;
        }
        self.cpu.receive(0, input);
        self.advance(10_000, stop)?;
        self.cpu.receive(0, !input);
        self.advance(HZ / 5, stop)
    }

    fn shown(&mut self, position: &Chess) -> Option<Move> {
        let [from, to, piece] = self.panel.shown.take()?;
        let promotion = match piece & 7 {
            2 => Some(Role::Knight),
            3 => Some(Role::Bishop),
            4 => Some(Role::Rook),
            5 => Some(Role::Queen),
            _ => None,
        };
        move_from_to(position, square(from), square(to), promotion)
    }
}

impl Program for Machine {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let target = Square::from_ascii(level.as_bytes()).unwrap_or(Square::B2);
        self.advance(8_000_000, stop)?;
        self.tap(0x80, stop)?; // leave the display test
        self.advance(HZ, stop)?;
        for touch in [0x80, 0x83, code(target), GO] {
            self.tap(touch, stop)?;
        }
        Ok(())
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.cpu.now() as f64 / HZ as f64
    }
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance((seconds * HZ as f64) as u64, stop)
    }
}
impl Hands for Machine {
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tap(GO, stop)
    }

    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tap(code(m.from().ok_or(Halt::Crashed)?), stop)?;
        self.tap(code(target(position, m)), stop)?;
        if let Some(role) = m.promotion() {
            self.tap(
                match role {
                    Role::Knight => 0x81,
                    Role::Bishop => 0x82,
                    Role::Rook => 0x83,
                    Role::Queen => 0x84,
                    _ => return Err(Halt::Crashed),
                },
                stop,
            )?;
        }
        if self.shown(position) != Some(m) {
            return Err(Halt::Crashed);
        }
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let end = self.seconds() + longest;
        while self.panel.shown.is_none() {
            if self.seconds() >= end {
                return None;
            }
            self.run(0.05, stop).ok()?;
        }
        let m = self.shown(position)?;
        let at = self.seconds();
        self.run(0.25, stop).ok()?;
        Some(Shown { m, at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{Position, uci::UciMove};

    #[test]
    fn touch_coordinates_and_inverted_display_frames() {
        for sq in Square::ALL {
            assert_eq!(square(code(sq) | 0x88), sq);
        }
        let mut panel = Panel::default();
        for byte in [5, 0x81, 0x64, 0x44, 1, 13] {
            panel.serial(0, 0, !byte);
        }
        assert!(panel.shown.is_none());
        panel.drive(0, 2, 0x20, 0x23);
        for byte in [5, 0x81, 0x64, 0x44, 1] {
            panel.serial(0, 0, !byte);
        }
        assert!(panel.shown.is_none());
        panel.serial(0, 0, !13);
        assert_eq!(panel.shown.take(), Some([0x64, 0x44, 1]));
    }

    fn cold() -> Option<Machine> {
        let path =
            std::path::PathBuf::from(std::env::var_os("FEMTOCHESS_ROMS")?).join("ssapphire.zip");
        if !path.exists() {
            return None;
        }
        let bytes = crate::rom::load_set(&std::fs::read(path).expect("read ssapphire.zip"), SET)
            .expect("load Star Sapphire V1.01");
        Some(Machine::new(&bytes))
    }

    fn started() -> Option<Machine> {
        let mut m = cold()?;
        m.start("b2", &|| false).expect("select B2");
        assert!(m.panel.serial.starts_with(b"New Game"));
        Some(m)
    }

    #[test]
    #[ignore = "exhaustive SCI0 probe, requires FEMTOCHESS_ROMS/ssapphire.zip"]
    fn star_sapphire_sweep_panel_bytes() {
        let mut m = cold().expect("ssapphire.zip");
        let stop = || false;
        // Skip the reset pulses. Stop on the first display request before
        // providing its external clock, so every candidate sees the same CPU.
        m.advance(1_000_000, &stop).expect("reset handshake");
        while !m.panel.clock {
            assert!(m.cpu.now() < 7_000_000);
            m.cpu
                .run(&mut m.panel, 10_000, &stop)
                .expect("wait for P35");
        }
        for expected in b"\x0a\0\x0atest\x0a\0\0\0" {
            m.panel.clock = false;
            let mut accepted = Vec::new();
            for byte in 0..=u8::MAX {
                let mut trial = m.clone();
                trial.cpu.receive(0, byte);
                trial
                    .cpu
                    .run(&mut trial.panel, 1_000, &stop)
                    .expect("try SCI0 byte");
                if trial.panel.clock && trial.panel.index == m.panel.index + 1 {
                    accepted.push(byte);
                }
            }
            assert_eq!(accepted, [0xaa]);
            m.cpu.receive(0, 0xaa);
            m.cpu
                .run(&mut m.panel, 1_000, &stop)
                .expect("clock next LCD byte");
            assert_eq!(m.panel.lcd.last(), Some(expected));
        }

        m.advance(3_000_000, &stop)
            .expect("finish display test frame");
        m.cpu.receive(0, 0x80);
        m.advance(10_000, &stop).expect("echo touch code");
        let mut accepted = Vec::new();
        for byte in 0..=u8::MAX {
            let mut trial = m.clone();
            trial.cpu.receive(0, byte);
            trial
                .advance(1_000_000, &stop)
                .expect("try second touch byte");
            if trial.panel.serial.starts_with(b"New Game") {
                accepted.push(byte);
            }
        }
        assert_eq!(accepted, [0x7f]);
    }

    #[test]
    fn star_sapphire_lcd_confirms_the_selected_time_control() {
        let Some(cold) = cold() else { return };
        for (key, label) in [
            ("b2", "Av: 5s/mv"),
            ("b3", "Av:10s/mv"),
            ("b5", "Av:30s/mv"),
            ("b6", "Av: 1'/mv"),
            ("b8", "Av: 3'/mv"),
            ("c1", "SD: 3 min"),
            ("c2", "SD: 5 min"),
            ("c3", "SD:10 min"),
            ("c4", "SD:15 min"),
            ("c5", "SD:30 min"),
            ("a5", "Tr:40 90'"),
        ] {
            let mut m = cold.clone();
            m.start(key, &|| false).expect("select level");
            assert!(
                m.panel
                    .lcd
                    .windows(label.len())
                    .any(|w| w == label.as_bytes()),
                "{key} should display {label}"
            );
        }
    }

    #[test]
    fn star_sapphire_can_start_as_white() {
        let Some(mut m) = started() else { return };
        m.go(&|| false).expect("tap Go");
        let reply = m
            .answer_within(&Chess::default(), 10., &|| false)
            .expect("opening as White");
        assert_eq!(UciMove::from_standard(reply.m).to_string(), "e2e4");
    }

    #[test]
    fn star_sapphire_referee_echoes_special_moves_and_promotions() {
        let Some(mut m) = started() else { return };
        let stop = || false;
        for _ in 0..2 {
            m.tap(0xa0, &stop).expect("toggle referee mode");
        }
        assert!(m.panel.serial.ends_with(b".Referee on\r\n"));
        let mut position = Chess::default();
        // Both colours promote after en passant and a kingside castle.
        for token in "e2e4 a7a6 e4e5 d7d5 e5d6 e7e6 g1f3 b7b6 f1c4 c7c6 e1g1 h7h5 \
                      a2a4 h5h4 a4a5 h4h3 a5b6 h3g2 b6b7 g2f1n b7a8n f1d2 a8b6"
            .split_whitespace()
        {
            if token.len() == 5 {
                for piece in ['b', 'r', 'q'] {
                    let alternative = format!("{}{piece}", &token[..4]);
                    let mv = alternative
                        .parse::<UciMove>()
                        .expect("parse promotion")
                        .to_move(&position)
                        .expect("legal promotion");
                    m.clone()
                        .play(&position, mv, &stop)
                        .unwrap_or_else(|_| panic!("{alternative}"));
                }
            }
            let mv = token
                .parse::<UciMove>()
                .expect("parse referee game")
                .to_move(&position)
                .expect("legal referee move");
            m.play(&position, mv, &stop).expect(token);
            position.play_unchecked(mv);
        }
    }
}
