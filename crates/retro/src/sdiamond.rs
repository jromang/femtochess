//! Novag Star Diamond, 25 MHz. Pin assignments follow MAME's
//! novag/sdiamond.cpp (BSD-3-Clause, hap). Level keys and LCD icons
//! follow Sandro Ronco's chessengine interface.
use crate::{
    cpu::h8s::{Board, Cpu},
    follow::{Clocked, Halt, Hands, Shown},
    leds::Matrix,
    opponent::{self, Program},
    pressure::{self, PressureBoard},
};
use shakmaty::{Chess, File, Move, Rank, Role, Square};
const HZ: u64 = 25_000_000;
pub(crate) const SET: &str = "sdiamond";

#[derive(Clone, Debug)]
struct Panel {
    key: Option<(u8, u8)>,
    square: Option<Square>,
    mux: u8,
    rows: u8,
    leds: Matrix<16>,
    shift: u16,
    clock: bool,
    common: u8,
    enabled: bool,
    icons: Matrix<16>,
    #[cfg(test)]
    output: Vec<u8>,
}

impl Panel {
    fn new() -> Self {
        Self {
            key: None,
            square: None,
            mux: 0,
            rows: 0,
            leds: Matrix::new(8),
            shift: 0,
            clock: false,
            common: 0,
            enabled: false,
            icons: Matrix::new(16),
            #[cfg(test)]
            output: Vec::new(),
        }
    }

    // All four promotion icons are on LCD common 0. Opposite polarity
    // lights a segment, a floating common blanks it.
    fn lcd(&mut self, now: u64) {
        let lit = if self.common & 1 == 0 {
            self.shift
        } else {
            !self.shift
        };
        self.icons.set(now, u32::from(self.enabled), lit.into())
    }
}

impl Board for Panel {
    #[cfg(test)]
    fn serial(&mut self, _now: u64, _channel: u8, byte: u8) {
        self.output.push(byte)
    }

    fn pins(&self, _now: u64, port: u8) -> u8 {
        match port {
            1 => 0x0f, // power on, battery healthy
            3 => match self.square {
                Some(s) if self.mux & (0x80 >> u8::from(s.rank())) != 0 => {
                    !(1 << u8::from(s.file()))
                }
                _ => 255,
            },
            14 => match self.key {
                Some((row, mask)) if self.mux & mask != 0 => !(1 << row),
                _ => 255,
            },
            _ => 255,
        }
    }

    fn drive(&mut self, now: u64, port: u8, data: u8, mask: u8) {
        match port {
            0 => self.mux = !data,
            1 => {
                self.common = data;
                self.enabled = mask & 1 != 0;
                return self.lcd(now);
            }
            2 => {
                let high = data & 32 != 0;
                if high && !self.clock {
                    self.shift = self.shift << 1 | u16::from(data >> 4 & 1);
                    self.lcd(now)
                }
                self.clock = high;
                return;
            }
            15 => self.rows = !data & 3,
            _ => return,
        }
        self.leds.set(now, self.rows.into(), self.mux.into());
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
    opponent::engine(
        SET,
        Machine {
            cpu: Cpu::word_swapped(bytes),
            panel: Panel::new(),
        },
    )
}

impl Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.run(&mut self.panel, (s * HZ as f64) as u64, stop)
    }

    fn key(&mut self, row: u8, mask: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.panel.key = Some((row, mask));
        let pressed = self.run(0.3, stop);
        self.panel.key = None;
        pressed?;
        self.run(0.2, stop)
    }
}

impl Program for Machine {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let target = Square::from_ascii(level.as_bytes()).unwrap_or(Square::B2);
        self.run(1.4, stop)?;
        self.key(2, 32, stop)?;
        self.press_square(target, 0.5, stop)?;
        self.key(2, 1, stop)
    }
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.cpu.now() as f64 / HZ as f64
    }

    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(s, stop)
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(s, stop)
    }

    fn seconds(&self) -> f64 {
        Clocked::seconds(self)
    }

    fn press_square(&mut self, sq: Square, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.panel.square = Some(sq);
        let held = self.run(s * 0.5, stop);
        self.panel.square = None;
        held?;
        self.run(s * 0.5, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Queen => 8,
            Role::Rook => 16,
            Role::Bishop => 32,
            Role::Knight => 64,
            _ => return Err(Halt::Crashed),
        };
        self.key(1, key, stop)
    }

    fn promotion_after(
        &mut self,
        _to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        self.panel.icons.look(self.cpu.now());
        for _ in 0..8 {
            self.run(0.25, stop)?;
            let icons = self.panel.icons.look(self.cpu.now());
            for (bit, role) in [
                (7, Role::Queen),
                (9, Role::Rook),
                (12, Role::Bishop),
                (14, Role::Knight),
            ] {
                if icons.lit(0, bit, 0.02) {
                    return Ok(Some(role));
                }
            }
        }
        Err(Halt::Crashed)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let duty = self.panel.leds.look(self.cpu.now());
        let line = |row| {
            let mut pins = (0..8).filter(|&i| duty.lit(row, i, 0.015));
            let bit = pins.next()?;
            pins.next().is_none().then_some(7 - bit)
        };
        (
            line(1)
                .zip(line(0))
                .map(|(f, r)| Square::from_coords(File::new(f), Rank::new(r))),
            None,
        )
    }
}

impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, p, m, stop)
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(2, 1, stop)
    }

    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        pressure::answer(self, p, longest, stop)
    }
}

#[test]
fn referee_records_both_knight_promotions_castling_and_en_passant() {
    use shakmaty::{Position, uci::UciMove};
    let Some(dir) = std::env::var_os("FEMTOCHESS_ROMS") else {
        return;
    };
    let path = std::path::Path::new(&dir).join("sdiamond.zip");
    if !path.exists() {
        return;
    }
    let data = std::fs::read(path).expect("ROM archive");
    let mut machine = Machine {
        cpu: Cpu::word_swapped(&crate::rom::load_set(&data, SET).expect("Star Diamond")),
        panel: Panel::new(),
    };
    let stop = || false;
    machine.start("b2", &stop).expect("start");
    machine.key(0, 128, &stop).expect("referee");
    machine.key(0, 128, &stop).expect("referee");
    machine.run(1.0, &stop).expect("settle");
    let mut p = Chess::default();
    let game = "e2e4 a7a6 e4e5 d7d5 e5d6 e7e6 g1f3 b7b6 f1c4 c7c6 e1g1 h7h5 \
                a2a4 h5h4 a4a5 h4h3 a5b6 h3g2 b6b7 g2f1n b7a8n f1d2 a8b6";
    for token in game.split_whitespace() {
        // A snapshot lets the ROM choose its own promotion on each side.
        // Confirm that the LCD follower reads the piece before continuing
        // the referee game with our own choice of a knight.
        if token.ends_with('n') {
            let mut probe = machine.clone();
            probe.go(&stop).expect("Go");
            let reply = probe.answer_within(&p, 40.0, &stop).expect("promotion");
            assert_eq!(
                UciMove::from_standard(reply.m).to_string(),
                token.replace('n', "q")
            );
        }
        let m = UciMove::from_ascii(token.as_bytes())
            .expect(token)
            .to_move(&p)
            .expect(token);
        machine.play(&p, m, &stop).expect(token);
        p.play_unchecked(m);
    }

    // Ask the ROM to print the game over SCI. Its own move list checks
    // every special move independently of the follower's chess position.
    machine.key(2, 16, &stop).expect("second function");
    machine.key(0, 2, &stop).expect("print game");
    machine.run(1.0, &stop).expect("settle");
    let record = String::from_utf8_lossy(&machine.panel.output);
    for notation in [
        "New Game", "e5xd6ep", "O-O", "g2xf1/n", "b7xa8/n", "Nf1xd2", "Na8-b6",
    ] {
        assert!(record.contains(notation), "{record}");
    }
}
