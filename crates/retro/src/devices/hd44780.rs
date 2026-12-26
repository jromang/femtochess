//! Hitachi's HD44780 LCD controller, as the machines with a character display drive it (the
//! Mephistos' two lines of sixteen, the Super Expert's and the Diablo's two halves of a line, the
//! ATM18's four lines of twenty). It follows MAME's device
//! (`src/devices/video/hd44780.cpp`, BSD-3-Clause, copyright Sandro Ronco): the display data RAM
//! and its address counter, the commands that move them, the 4-bit interface. It is never busy:
//! nothing the programs do depends on how long it takes.

/// The controller's memory and registers.
#[derive(Clone, Debug)]
pub(crate) struct Hd44780 {
    /// The display data RAM: the first line at `$00`, the second at `$40`.
    ddram: [u8; 0x80],
    cgram: [u8; 0x40],
    /// The address counter.
    ac: u8,
    /// The counter points into the character generator RAM.
    cg: bool,
    /// The counter goes up after a data access (else down).
    increment: bool,
    two_lines: bool,
    /// One line of tall characters.
    tall: bool,
    /// No instruction came since the last function set, but those that move the counter: the
    /// lines and the characters' height can still be chosen.
    fresh: bool,
    /// The 4-bit interface, and the half of a byte expected next.
    four_bits: bool,
    nibble: bool,
    /// The register and direction of the last 4-bit access.
    last: (bool, bool),
    /// The instruction and the data being assembled from two nibbles.
    ir: u8,
    dr: u8,
}

impl Default for Hd44780 {
    fn default() -> Self {
        Hd44780 {
            ddram: [b' '; 0x80],
            cgram: [0; 0x40],
            ac: 0,
            cg: false,
            increment: true,
            two_lines: false,
            tall: false,
            fresh: true,
            four_bits: false,
            nibble: false,
            last: (false, false),
            ir: 0,
            dr: 0,
        }
    }
}

impl Hd44780 {
    /// The 16 characters of a line (0 or 1).
    pub(crate) fn line(&self, line: usize) -> [u8; 16] {
        let start = if line == 0 { 0 } else { 0x40 };
        let mut out = [b' '; 16];
        out.copy_from_slice(&self.ddram[start..start + 16]);
        out
    }

    /// The display data RAM's character at `address` (`$00`–`$7F`).
    pub(crate) fn ddram(&self, address: u8) -> u8 {
        self.ddram[usize::from(address & 0x7f)]
    }

    /// A line as text: its printable characters, `?` for the others.
    pub(crate) fn text(&self, line: usize) -> String {
        self.line(line)
            .iter()
            .map(|&c| {
                if (0x20..0x7f).contains(&c) {
                    char::from(c)
                } else {
                    '?'
                }
            })
            .collect()
    }

    /// Keeps the address counter in the memory it points into.
    fn correct(&mut self, up: bool) {
        if self.cg {
            self.ac &= 0x3f;
            return;
        }
        let max = if self.two_lines { 0x67 } else { 0x4f };
        if self.ac == 0xff {
            self.ac = max;
        } else if self.ac > max {
            self.ac -= max + 1;
        } else if self.two_lines && self.ac > 0x27 && self.ac < 0x40 {
            self.ac = if up { 0x40 + (self.ac - 0x28) } else { 0x27 };
        }
    }

    fn step(&mut self) {
        if self.increment {
            self.ac = self.ac.wrapping_add(1);
        } else {
            self.ac = self.ac.wrapping_sub(1);
        }
        self.correct(self.increment);
    }

    /// Counts the nibbles of a 4-bit access: `true` for the first.
    fn first_nibble(&mut self, data: bool, read: bool) -> bool {
        if self.last != (data, read) {
            self.last = (data, read);
            self.nibble = false;
        }
        self.nibble = !self.nibble;
        self.nibble
    }

    /// A write: an instruction, or data (`data`) into the RAM the counter points into.
    pub(crate) fn write(&mut self, data: bool, value: u8) {
        let first = self.four_bits && self.first_nibble(data, false);
        if data {
            if self.four_bits {
                if first {
                    self.dr = value & 0xf0;
                    return;
                }
                self.dr |= value >> 4;
            } else {
                self.dr = value;
            }
            let at = usize::from(self.ac);
            if self.cg {
                self.cgram[at & 0x3f] = self.dr;
            } else {
                self.ddram[at & 0x7f] = self.dr;
            }
            self.step();
            return;
        }
        if self.four_bits {
            if first {
                self.ir = value & 0xf0;
                return;
            }
            self.ir |= value >> 4;
        } else {
            self.ir = value;
        }
        let ir = self.ir;
        if ir & 0x80 != 0 {
            self.cg = false;
            self.ac = ir & 0x7f;
            self.correct(true);
            return;
        }
        if ir & 0x40 != 0 {
            self.cg = true;
            self.ac = ir & 0x3f;
            return;
        }
        if ir & 0x20 != 0 {
            self.function_set(ir);
            return;
        }
        if ir & 0x10 != 0 {
            // A cursor shift moves the counter; a display shift is not followed.
            if ir & 0x08 == 0 {
                let up = ir & 0x04 != 0;
                self.ac = if up {
                    self.ac.wrapping_add(1)
                } else {
                    self.ac.wrapping_sub(1)
                };
                self.correct(up);
            }
        } else if ir & 0x08 != 0 {
            // Display, cursor and blink on or off: nothing the machines are read by.
        } else if ir & 0x04 != 0 {
            self.increment = ir & 0x02 != 0;
        } else if ir & 0x02 != 0 {
            self.ac = 0;
            self.cg = false;
            self.increment = true;
        } else if ir & 0x01 != 0 {
            self.ac = 0;
            self.cg = false;
            self.increment = true;
            self.ddram = [b' '; 0x80];
            return;
        }
        self.fresh = false;
    }

    /// The function set: once other instructions came, one that keeps the interface's width
    /// cannot change the lines.
    fn function_set(&mut self, ir: u8) {
        let four_bits = ir & 0x10 == 0;
        let two_lines = ir & 0x08 != 0;
        let tall = !two_lines && ir & 0x04 != 0;
        let changed = (two_lines, tall) != (self.two_lines, self.tall);
        if !self.fresh && four_bits == self.four_bits && changed {
            return;
        }
        self.fresh = true;
        self.four_bits = four_bits;
        self.two_lines = two_lines;
        self.tall = tall;
        self.correct(true);
    }

    /// A read: the address counter (never busy), or data (`data`) from the RAM it points into.
    pub(crate) fn read(&mut self, data: bool) -> u8 {
        let first = self.four_bits && self.first_nibble(data, true);
        if !data {
            return if !self.four_bits {
                self.ac & 0x7f
            } else if first {
                self.ac & 0x70
            } else {
                self.ac << 4
            };
        }
        let at = usize::from(self.ac);
        let value = if self.cg {
            self.cgram[at & 0x3f]
        } else {
            self.ddram[at & 0x7f]
        };
        if self.four_bits && first {
            return value & 0xf0;
        }
        self.step();
        if self.four_bits { value << 4 } else { value }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_to_the_lines() {
        let mut lcd = Hd44780::default();
        lcd.write(false, 0x38); // 8 bits, two lines
        lcd.write(false, 0x06); // increment
        lcd.write(false, 0x01); // clear
        for &c in b"NORMAL" {
            lcd.write(true, c);
        }
        lcd.write(false, 0xc0 + 12);
        for &c in b"0:10" {
            lcd.write(true, c);
        }
        assert_eq!(lcd.text(0), "NORMAL          ");
        assert_eq!(lcd.text(1), "            0:10");
        // Past the first line's 40 characters, the second.
        lcd.write(false, 0x80 + 0x27);
        lcd.write(true, b'x');
        lcd.write(true, b'y');
        assert_eq!(lcd.line(1)[0], b'y');
    }

    #[test]
    fn the_counter_goes_back_from_the_second_line_to_the_first() {
        let mut lcd = Hd44780::default();
        lcd.write(false, 0x38);
        lcd.write(false, 0x04); // decrement
        lcd.write(false, 0xc0);
        lcd.write(true, b'a');
        lcd.write(true, b'b');
        assert_eq!((lcd.ddram(0x40), lcd.ddram(0x27)), (b'a', b'b'));
        lcd.write(false, 0x80);
        lcd.write(true, b'c');
        lcd.write(true, b'd');
        assert_eq!((lcd.ddram(0), lcd.ddram(0x67)), (b'c', b'd'));
        // The cursor shifted left does the same.
        lcd.write(false, 0xc0);
        lcd.write(false, 0x10);
        assert_eq!(lcd.read(false), 0x27);
    }

    #[test]
    fn the_character_generator_is_apart() {
        let mut lcd = Hd44780::default();
        lcd.write(false, 0x40 + 0x3f);
        lcd.write(true, 0x15);
        lcd.write(true, 0x0a);
        assert_eq!(lcd.text(0), " ".repeat(16));
        lcd.write(false, 0x40 + 0x3f);
        assert_eq!((lcd.read(true), lcd.read(true)), (0x15, 0x0a));
        // Home: back to the display's RAM.
        lcd.write(false, 0x02);
        lcd.write(true, b'x');
        assert_eq!(lcd.line(0)[0], b'x');
    }

    #[test]
    fn the_lines_are_chosen_before_anything_else() {
        let mut lcd = Hd44780::default();
        lcd.write(false, 0x30); // one line
        lcd.write(false, 0x0c); // display on
        lcd.write(false, 0x38); // two lines: too late
        lcd.write(false, 0x80 + 0x27);
        lcd.write(true, b'x');
        assert_eq!(lcd.read(false), 0x28);
        lcd.write(false, 0x28); // two lines, with four bits: taken
        lcd.write(false, 0xa0);
        lcd.write(false, 0x70);
        lcd.write(true, 0x70);
        lcd.write(true, 0x90);
        assert_eq!(lcd.read(false), 0x40);
    }

    #[test]
    fn four_bits_take_two_writes() {
        let mut lcd = Hd44780::default();
        lcd.write(false, 0x20); // 4 bits (one write: still 8 bits)
        lcd.write(false, 0x20); // two lines, in two nibbles
        lcd.write(false, 0x80);
        lcd.write(false, 0xc0); // the second line's fourth character
        lcd.write(false, 0x30);
        lcd.write(true, 0x40);
        lcd.write(true, 0x10);
        assert_eq!(lcd.line(1)[3], b'A');
        assert_eq!(lcd.read(false), 0x40);
        assert_eq!(lcd.read(false), 0x40);
    }
}
