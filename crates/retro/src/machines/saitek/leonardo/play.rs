//! How the machine is played, as an engine plays it: its hands, its levels, its answer.

use super::{Host, Key, Kind, Machine};
use crate::devices::leds::Duty;
use crate::devices::seg7;
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::machines::saitek::osa::Module;
use crate::opponent::Program;
use crate::player::sensory::{self, FINGER, LOOK, PAUSE, Sensory};
use crate::rom::VerifiedSet;
use shakmaty::{Bitboard, Chess, File, Move, Rank, Role, Square};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A press while setting a level, as Ronco's interfaces press.
const TAP: f64 = 0.6;

/// Module charts extend the host’s four columns to seven or eight.
fn level_of(level: &str, columns: u8) -> Option<(u8, u8)> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let column = File::from_char(chars.next()?)?;
    let row = Rank::from_char(chars.next()?)?;
    (chars.next().is_none() && (column as u8) < columns).then_some((column as u8, row as u8))
}

impl Machine {
    fn columns(&self) -> u8 {
        match self.core.board.slot.as_ref().map(|s| s.model) {
            None => 4,
            Some(Module::BruteForce) => 8,
            _ => 7,
        }
    }
    /// The level the LEDs show after Level: the lit file LED and rank LED in their
    /// second colour; on the Renaissance the square whose four corners are lit.
    pub fn shown_level(&mut self) -> Option<String> {
        let leds = self.leds();
        let shown = if self.model.kind() == Kind::Renaissance {
            (0..self.columns())
                .flat_map(|x| (0..8u8).map(move |y| (x, y)))
                .find(|&(x, y)| {
                    let (x, y) = (usize::from(x), usize::from(y));
                    [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                        .iter()
                        .all(|&(r, c)| leds.duty(r, c) > LIT)
                })
        } else {
            let x = (0..self.columns()).find(|&x| leds.duty(usize::from(x), 1) > LIT);
            let y = (0..8u8).find(|&y| leds.duty(usize::from(y), 3) > LIT);
            x.zip(y)
        };
        shown.map(|(x, y)| format!("{}{}", char::from(b'a' + x), y + 1))
    }

    /// Sets the level as Ronco's interfaces do: Level, the level shown read, Tab to the level's
    /// column and + or − to its row (or + and − alone when it is close), then Normal.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((x, y)) = level_of(level, self.columns()) else {
            return Ok(());
        };
        // Give the module time to process each change, especially the Analyst LCD.
        let tap = if self.core.board.slot.is_some() {
            0.8
        } else {
            TAP
        };
        self.press(Key::Level, 1.0, stop)?;
        self.leds();
        self.run(0.5, stop)?;
        if let Some((cx, cy)) = self
            .shown_level()
            .as_deref()
            .and_then(|v| level_of(v, self.columns()))
            && (cx, cy) != (x, y)
        {
            let (x, y, cx, cy) = (i32::from(x), i32::from(y), i32::from(cx), i32::from(cy));
            let steps = (x * 8 + y) - (cx * 8 + cy);
            let (tabs, ups) = if (-5..=4).contains(&steps) {
                (0, steps)
            } else {
                ((x - cx).rem_euclid(i32::from(self.columns())), y - cy)
            };
            for _ in 0..tabs {
                self.press(Key::Tab, tap, stop)?;
            }
            let key = if ups > 0 { Key::Plus } else { Key::Minus };
            for _ in 0..ups.abs() {
                self.press(key, tap, stop)?;
            }
        }
        if self.core.board.slot.is_some() {
            self.leds();
        }
        self.run(0.5, stop)?;
        // A bare host can play on its own. Verify that the expansion actually
        // requested transfers and that the host displays the module level.
        if self.core.board.slot.is_some()
            && (self.module_requests() == 0
                || self
                    .shown_level()
                    .as_deref()
                    .and_then(|v| level_of(v, self.columns()))
                    != Some((x, y)))
        {
            return Err(Halt::Crashed);
        }
        self.press(Key::Normal, 1.0, stop)
    }

    /// The squares of the board its LEDs show: a file's LED and a rank's (Ronco's interfaces);
    /// on the Renaissance a square whose four corners are lit and that its LCD spells. The LEDs
    /// are the machine's, turned with the board; the LCD spells the game's squares.
    fn lit_squares(&self, leds: &Duty<256>) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        let renaissance = self.model.kind() == Kind::Renaissance;
        for x in 0..8usize {
            if !renaissance && leds.duty(x, 0) <= LIT {
                continue;
            }
            for y in 0..8usize {
                let on = if renaissance {
                    [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)]
                        .iter()
                        .all(|&(r, c)| leds.duty(r, c) > LIT)
                } else {
                    leds.duty(y, 2) > LIT
                };
                if on {
                    let square = Square::from_coords(File::new(x as u32), Rank::new(y as u32));
                    lit.add(self.board_square(square));
                }
            }
        }
        if renaissance {
            lit &= self.renaissance_shown(self.lcd_digits());
        }
        lit
    }

    /// The squares the Renaissance's LCD spells: `e2e4`, or a castling's `O-O` (the king's
    /// squares, on the rank of the side the LEDs say moves).
    fn renaissance_shown(&self, d: [u8; 4]) -> Bitboard {
        let square = |f: u8, r: u8| seg7::square_in(f, r, &seg7::FILES_LOW_C_H, &seg7::RANKS);
        let [d1, d2, d3, d4] = d;
        if d2 == 0x3f && d3 == 0x40 && d4 == 0x3f {
            // Black to move when its LED is lit.
            let black = self.core.board.led_data[1] & 0x02 != 0;
            let rank = if black { Rank::Eighth } else { Rank::First };
            let to = if d1 == 0x40 { File::C } else { File::G };
            return Bitboard::from_square(Square::from_coords(File::E, rank))
                | Bitboard::from_square(Square::from_coords(to, rank));
        }
        [square(d1, d2), square(d3, d4)]
            .into_iter()
            .flatten()
            .collect()
    }
}

impl Sensory for Machine {
    fn magnets(&self) -> bool {
        self.model.magnets()
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::of_role(role), FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        let (leds, buttons) = self.leds_and_buttons();
        self.last_buttons = Some(buttons);
        self.lit_squares(&leds)
    }

    /// The piece's button LED at the last look (Ronco's interfaces: the Turbo S-24K lights it, the
    /// Leonardo lit none in these tests, a queen then); on the Renaissance its symbol on the LCD.
    fn promotion(&mut self, _to: Square) -> Result<Option<Role>, Halt> {
        if self.model.kind() == Kind::Renaissance {
            return Ok(seg7::piece_symbol(self.lcd_piece()));
        }
        let Some(buttons) = self.last_buttons else {
            return Ok(None);
        };
        let lit = |column: usize| buttons.duty(0, column) > LIT || buttons.duty(1, column) > LIT;
        let columns: [(usize, Role); 4] = if self.model.kind() == Kind::Turbo {
            [
                (5, Role::Queen),
                (3, Role::Rook),
                (4, Role::Bishop),
                (6, Role::Knight),
            ]
        } else {
            [
                (5, Role::Queen),
                (4, Role::Rook),
                (6, Role::Bishop),
                (2, Role::Knight),
            ]
        };
        let lit = columns.into_iter().find(|&(c, _)| lit(c));
        Ok(lit.map(|(_, role)| role))
    }

    /// The Renaissance's announcements (a mate it sees…) are cleared with Normal (Ronco's
    /// interface).
    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.kind() == Kind::Renaissance && self.lcd_digits()[0] == 0x04 {
            self.run(1.5, stop)?;
            self.press(Key::Normal, 1.0, stop)?;
        }
        Ok(())
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(module) = &self.core.board.slot else {
            return self.core.run(seconds, stop);
        };
        let end = self.core.cycles() + self.core.cycles_in(seconds);
        let mut check = 0;
        let mut slice = module.slice();
        while self.core.cycles() < end {
            let now = self.core.cycles();
            if now >= check {
                if stop() {
                    return Err(Halt::Stopped);
                }
                check = now + 16384;
            }
            self.core.run_until(end.min(now + slice), stop)?;
            let now = self.core.cycles();
            let module = self
                .core
                .board
                .slot
                .as_mut()
                .expect("the module should stay in its slot during a run");
            let transition = module.poll(now)?;
            slice = module.slice();
            if let Some((edge, high)) = transition {
                if edge {
                    self.core.set_is3(true);
                    self.core.set_is3(false);
                }
                self.core.set_is3(high);
            }
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}

impl Hands for Machine {
    fn compact(&mut self) {
        if let Some(slot) = &mut self.core.board.slot {
            slot.compact();
        }
    }

    /// The other side's move; a promotion's piece key pressed between lifting the pawn and
    /// putting it down (Ronco's interfaces).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (Some(role), Some(from)) = (m.promotion(), m.from()) else {
            return sensory::play(self, position, m, stop);
        };
        let to = m.to();
        if self.model.magnets() {
            self.set_square(from, false, FINGER, stop)?;
            self.press(Key::of_role(role), FINGER, stop)?;
            if m.is_capture() {
                self.set_square(to, false, PAUSE, stop)?;
            }
            self.set_square(to, true, FINGER, stop)
        } else {
            self.press_square(from, FINGER, stop)?;
            self.run(PAUSE, stop)?;
            self.press(Key::of_role(role), FINGER, stop)?;
            self.press_square(to, FINGER, stop)
        }
    }

    /// Play: the machine plays White from the starting position, the board turned around so
    /// that its pieces are at the top (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = true;
        self.press(Key::Play, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        sensory::answer(self, position, longest, stop)
    }
}

impl Program for Machine {
    type Model = Host;
    type Level = String;

    /// `Level`: a square of the level chart, `a1` to `d8`.
    fn level(&self, text: &str) -> Option<String> {
        level_of(text, self.columns()).map(|_| text.trim().to_ascii_lowercase())
    }

    fn first_level(&self) -> String {
        // The modules' levels are on another chart.
        if self.core.board.slot.is_some() {
            "e1".to_owned()
        } else {
            self.model.first_level().to_owned()
        }
    }

    /// The machine switched on, its game new and set to `level` (Ronco's interfaces: some seconds
    /// to wake, New Game, the level set if it is not the first).
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(8.0, stop)?;
        self.go();
        self.press(Key::NewGame, 1.0, stop)?;
        self.run(1.5, stop)?;
        if self.core.board.slot.is_some() || level != self.model.first_level() {
            self.set_level(&level, stop)?;
        }
        self.run(LOOK, stop)?;
        Ok(())
    }

    /// Whether it has a slot, and the module in it a socket for an openings or an endgame ROM.
    fn insert(&mut self, cartridge: &VerifiedSet) -> bool {
        let slot = self.core.board.slot.as_mut();
        slot.is_some_and(|slot| slot.insert(cartridge.bytes()))
    }
}
