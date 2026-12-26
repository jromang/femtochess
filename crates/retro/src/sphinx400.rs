//! CXG Sphinx Junior, Royal, Granada and Supra. Wiring follows MAME's
//! newcrest/{junior,royal} (BSD-3-Clause, hap). Play follows Sandro Ronco's
//! chessengine interfaces. Only the board LEDs are needed on the Royal family.
use crate::{
    cpu::hmcs400::{Bus, Cpu, Part},
    devices::leds::Matrix,
    follow::{Clocked, Halt, Hands, Shown, target},
    opponent::Program,
    player::keypad::{self, Keypad},
    player::pressure::{self, PressureBoard},
    rom::VerifiedSet,
};
use shakmaty::{Chess, File, Move, Role, Square};

models! {
    pub(crate) enum JuniorModel {
        Junior = "sjunior",
    }
}

models! {
    pub(crate) enum RoyalModel {
        Royal = "sroyal",
        Granada = "granada",
        Supra = "supra",
    }
}

impl Machine<Junior> {
    pub(crate) fn new(_: JuniorModel, set: &VerifiedSet) -> Option<Self> {
        let io = Junior {
            segments: 0,
            common: false,
            key: 0,
            lcd: Matrix::new(30),
        };
        Machine::on(Part::Hd614140, set, io, 8_000_000)
    }
}

impl Machine<Royal> {
    pub(crate) fn new(model: RoyalModel, set: &VerifiedSet) -> Option<Self> {
        let io = Royal {
            mux: 0,
            rows: 0,
            key: 0,
            square: None,
            leds: Matrix::new(8),
            // D12 selects the second clock panel on the Royal.
            straps: if model == RoyalModel::Royal {
                0x140c
            } else {
                0x040c
            },
        };
        Machine::on(Part::Hd614042, set, io, 4_000_000)
    }
}

#[derive(Clone)]
pub(crate) struct Machine<B> {
    cpu: Cpu,
    io: B,
    hz: u64,
}

impl<B: Bus> Machine<B> {
    /// The machine on `io`, its program run by `part`; `None` if the part holds another size.
    fn on(part: Part, set: &VerifiedSet, mut io: B, oscillator: u64) -> Option<Self> {
        let cpu = Cpu::new(part, set.bytes(), &mut io)?;
        Some(Self {
            cpu,
            io,
            hz: oscillator / 8,
        })
    }

    fn press(
        &mut self,
        seconds: f64,
        stop: &dyn Fn() -> bool,
        contact: impl Fn(&mut B, bool),
    ) -> Result<(), Halt> {
        contact(&mut self.io, true);
        let held = self.run(seconds * 0.5, stop);
        contact(&mut self.io, false);
        held?;
        self.run(seconds * 0.5, stop)
    }

    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (s * self.hz as f64) as u64;
        while self.cpu.cycles() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let until = end.min(self.cpu.cycles() + 16384);
            while self.cpu.cycles() < until {
                self.cpu.step(&mut self.io).map_err(|_| Halt::Crashed)?;
            }
        }
        Ok(())
    }
}
impl<B: Bus> Clocked for Machine<B> {
    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.hz as f64
    }
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(s, stop)
    }
}
/// The levels are squares of the files c and d.
fn level_square(level: &str) -> Option<Square> {
    let square: Square = level.trim().parse().ok()?;
    matches!(square.file(), File::C | File::D).then_some(square)
}
fn check_promotion(m: Move) -> Result<(), Halt> {
    // Both programs automatically promote to a queen.
    if m.promotion().is_some_and(|r| r != Role::Queen) {
        Err(Halt::Crashed)
    } else {
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Junior {
    segments: u32,
    common: bool,
    key: u32,
    lcd: Matrix<30>,
}
impl Junior {
    fn display(&mut self, now: u64) {
        let lit = if self.common {
            !self.segments
        } else {
            self.segments
        };
        self.lcd.set(now, 1, lit & 0x3fff_ffff);
    }
}
impl Bus for Junior {
    fn read_r(&self, port: u8) -> u8 {
        if port >= 3 { 15 } else { 0 }
    }
    fn write_r(&mut self, now: u64, port: u8, pins: u8) {
        if port < 5 {
            let shift = 4 * port;
            self.segments = (self.segments & !(15 << shift)) | (u32::from(pins) << shift);
            self.display(now);
        }
    }
    fn read_d(&self) -> u16 {
        // D1 senses the keyboard scanned on the same pins as the LCD.
        let key = self.segments >> 3 & self.key != 0;
        9 | (u16::from(key) << 1) | ((!self.segments >> 10) as u16 & 4)
    }
    fn write_d(&mut self, now: u64, pins: u16) {
        self.common = pins & 1 != 0;
        self.segments = (self.segments & 0xfffff) | (u32::from(pins & 0x3ff0) << 16);
        self.display(now);
    }
}
impl Machine<Junior> {
    fn key(&mut self, key: u32, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(0.5, stop, |io, down| io.key = if down { key } else { 0 })
    }
    fn type_square(&mut self, sq: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        const KEYS: [u32; 8] = [16, 8, 4, 2, 256, 128, 64, 32];
        self.key(KEYS[usize::from(sq.file())], stop)?;
        self.key(KEYS[usize::from(sq.rank())], stop)
    }
}
const ENTER: u32 = 0x1000;
impl Program for Machine<Junior> {
    type Model = JuniorModel;
    type Level = Square;

    fn level(&self, text: &str) -> Option<Square> {
        level_square(text)
    }
    fn first_level(&self) -> Square {
        Square::C1
    }
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.key(0x10000, stop)?;
        self.type_square(level, stop)?;
        self.key(ENTER, stop)
    }
}
impl Keypad for Machine<Junior> {
    fn shown_move(&mut self, p: &Chess) -> Option<Move> {
        // LCD pins for segments a through g of each digit.
        let pins = [
            [26, 25, 24, 23, 22, 21, 20],
            [3, 2, 1, 0, 29, 28, 27],
            [11, 10, 9, 8, 7, 6, 5],
            [19, 18, 17, 16, 15, 14, 13],
        ];
        let duty = self.io.lcd.look(self.cpu.cycles());
        let [a, b, c, d] = pins.map(|digit| {
            digit.into_iter().enumerate().fold(0u8, |v, (i, pin)| {
                v | (u8::from(duty.lit(0, pin, 0.25)) << i)
            })
        });
        keypad::move_shown(p, keypad::square_shown(a, b), keypad::square_shown(c, d))
    }
}
impl Hands for Machine<Junior> {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        check_promotion(m)?;
        self.type_square(m.from().ok_or(Halt::Crashed)?, stop)?;
        self.type_square(target(p, m), stop)?;
        self.key(ENTER, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(0x8000, stop)
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        keypad::answer(self, p, longest, stop)
    }
}

#[derive(Clone)]
pub(crate) struct Royal {
    mux: u8,
    rows: u8,
    key: u8,
    square: Option<Square>,
    straps: u16,
    leds: Matrix<16>,
}
impl Royal {
    fn display(&mut self, now: u64) {
        self.leds
            .set(now, u32::from(self.rows & 3), u32::from(!self.mux));
    }
}
impl Bus for Royal {
    fn read_r(&self, port: u8) -> u8 {
        if port != 1 && port != 2 {
            return 15;
        }
        let Some(sq) = self.square else {
            return 0;
        };
        if self.mux & (1 << u8::from(sq.rank())) == 0 {
            return 0;
        }
        ((1u8 << u8::from(sq.file())) >> (4 * (port - 1))) & 15
    }
    fn write_r(&mut self, now: u64, port: u8, pins: u8) {
        match port {
            3 => self.mux = (self.mux & 0xf0) | pins,
            4 => self.mux = (self.mux & 15) | (pins << 4),
            _ => return,
        }
        self.display(now);
    }
    fn read_d(&self) -> u16 {
        self.straps | (u16::from(self.key & self.mux != 0) << 1)
    }
    fn write_d(&mut self, now: u64, pins: u16) {
        self.rows = (pins >> 4) as u8;
        self.display(now);
    }
}
impl Machine<Royal> {
    fn key(&mut self, key: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(0.5, stop, |io, down| io.key = if down { key } else { 0 })
    }
}
impl Program for Machine<Royal> {
    type Model = RoyalModel;
    type Level = Square;

    fn level(&self, text: &str) -> Option<Square> {
        level_square(text)
    }
    fn first_level(&self) -> Square {
        Square::C1
    }
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.key(0x20, stop)?;
        self.press_square(level, 0.5, stop)?;
        self.key(0x20, stop)
    }
}
impl PressureBoard for Machine<Royal> {
    fn press_square(&mut self, sq: Square, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(s, stop, |io, down| io.square = down.then_some(sq))
    }
    fn follows_extra_pieces(&self) -> bool {
        false
    }
    fn press_promotion(&mut self, _: Role, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let duty = self.io.leds.look(self.cpu.cycles());
        let axis = |row| {
            let mut active = (0..8).filter(|&i| duty.lit(row, i, 0.01));
            let n = active.next()?;
            active.next().is_none().then_some(n)
        };
        // D8 is the thinking indicator. Ignore coordinates while it is on.
        if self.io.rows & 0x10 != 0 {
            return (None, None);
        }
        let square = axis(1).zip(axis(0)).map(|(f, r)| Square::new(8 * r + f));
        (square, None)
    }
}
impl Hands for Machine<Royal> {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        check_promotion(m)?;
        pressure::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(0x10, stop)
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        pressure::answer(self, p, longest, stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_underpromotion_before_entry() {
        for piece in [Role::Rook, Role::Bishop, Role::Knight, Role::Queen] {
            let mv = Move::Normal {
                role: Role::Pawn,
                from: Square::A7,
                capture: None,
                to: Square::A8,
                promotion: Some(piece),
            };
            assert_eq!(check_promotion(mv).is_ok(), piece == Role::Queen);
        }
    }
}
