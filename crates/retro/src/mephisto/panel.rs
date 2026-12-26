//! The keys of the modular Mephistos and what their players do with them, on every machine that
//! has these keys and a display of four digits, as Sandro Ronco's `mame-chessengine` interfaces do
//! (BSD-3-Clause).

use shakmaty::{Chess, Move, Role};

use crate::devices::seg7;
use crate::follow::{Clocked, Halt};
use crate::player::keypad::move_shown;
use crate::player::sensors::FINGER;

/// The keys, as MAME's `KEY.0` and `KEY.1` ports of the modular machines; the B&P's are the
/// same keys elsewhere ([`Key::bank_bit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Cl,
    Pos,
    Mem,
    Info,
    Lev,
    Ent,
    /// Right, White, 0.
    White,
    /// Left, Black, 9.
    Black,
    /// E, 5, Queen.
    E5,
    /// F, 6, King.
    F6,
    /// G, 7 (the B&P's BEST).
    G7,
    /// A, 1, Pawn.
    A1,
    /// H, 8 (the B&P's MON).
    H8,
    /// B, 2, Knight.
    B2,
    /// C, 3, Bishop.
    C3,
    /// D, 4, Rook.
    D4,
}

impl Key {
    /// The key's bank and bit, on the modular keyboard or the B&P's (`bup`).
    pub(super) fn bank_bit(self, bup: bool) -> (usize, u8) {
        if bup {
            return match self {
                Key::A1 => (0, 0x01),
                Key::B2 => (0, 0x02),
                Key::C3 => (0, 0x04),
                Key::D4 => (0, 0x08),
                Key::E5 => (0, 0x10),
                Key::F6 => (0, 0x20),
                Key::White => (0, 0x40),
                Key::Black => (0, 0x80),
                Key::Cl => (1, 0x01),
                Key::Ent => (1, 0x02),
                Key::G7 => (1, 0x04),
                Key::Info => (1, 0x08),
                Key::H8 => (1, 0x10),
                Key::Pos => (1, 0x20),
                Key::Lev => (1, 0x40),
                Key::Mem => (1, 0x80),
            };
        }
        match self {
            Key::Cl => (0, 0x01),
            Key::Pos => (0, 0x02),
            Key::Mem => (0, 0x04),
            Key::Info => (0, 0x08),
            Key::Lev => (0, 0x10),
            Key::Ent => (0, 0x20),
            Key::White => (0, 0x40),
            Key::Black => (0, 0x80),
            Key::E5 => (1, 0x01),
            Key::F6 => (1, 0x02),
            Key::G7 => (1, 0x04),
            Key::A1 => (1, 0x08),
            Key::H8 => (1, 0x10),
            Key::B2 => (1, 0x20),
            Key::C3 => (1, 0x40),
            Key::D4 => (1, 0x80),
        }
    }

    /// The key that tells a promotion's piece on most: F (queen), E (rook), D (bishop) or C
    /// (knight).
    pub(crate) fn piece(role: Role) -> Key {
        match role {
            Role::Rook => Key::E5,
            Role::Bishop => Key::D4,
            Role::Knight => Key::C3,
            _ => Key::F6,
        }
    }

    /// The key of a digit, 0 to 9.
    pub fn digit(n: u8) -> Key {
        [
            Key::White,
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
            Key::Black,
        ][usize::from(n.min(9))]
    }
}

/// How long a finger stays on a key while the machine is asked about its move.
const ASKING: f64 = 0.5;

/// How the machine is asked its own promotion's piece.
pub(crate) struct Question {
    /// The keys that open its information on the move.
    pub(crate) open: &'static [Key],
    /// The key to the next page.
    pub(crate) next: Key,
    pub(crate) close: Key,
}

/// A Mephisto with the modular keys and a display of four digits.
pub(crate) trait Panel: Clocked {
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;

    /// The display's digits, left to right, as 7-segment patterns.
    fn display(&self) -> [u8; 4];

    /// CL, which a machine showing TIME or A1A1 wants before a move (Ronco's interface for
    /// MM IV).
    fn clear_time(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.display().map(|digit| seg7::character(digit & 0x7f)) {
            ['T', 'I', '7', 'E'] | ['A', '1', 'A', '1'] => self.press(Key::Cl, FINGER, stop),
            _ => Ok(()),
        }
    }

    /// Tells a promotion's piece: its key, then ENT.
    fn tell_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::piece(role), FINGER, stop)?;
        self.press(Key::Ent, FINGER, stop)
    }

    /// The piece of the machine's own promotion: the information on the move, its pages turned
    /// until the display reads `Pr` (six at most), the piece in the last digit; `None` if no page
    /// tells it.
    fn ask_promotion(
        &mut self,
        question: &Question,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        for &key in question.open {
            self.press(key, ASKING, stop)?;
        }
        let mut piece = None;
        for _ in 0..6 {
            let digits = self.display();
            if digits[0] & 0x7f == 0x73 && digits[1] & 0x7f == 0x50 {
                piece = seg7::german_piece(digits[3]);
                break;
            }
            self.press(question.next, ASKING, stop)?;
        }
        self.press(question.close, ASKING, stop)?;
        Ok(piece)
    }

    /// The move on the display (`C2C4`).
    fn move_on_display(&self, position: &Chess) -> Option<Move> {
        let [a, b, c, d] = self.display();
        move_shown(position, seg7::square(a, b), seg7::square(c, d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEVER: fn() -> bool = || false;

    /// A panel whose display changes at each key.
    struct Toy {
        pages: Vec<[u8; 4]>,
        pressed: Vec<Key>,
    }

    impl Toy {
        fn new(pages: &[[u8; 4]]) -> Toy {
            Toy {
                pages: pages.to_vec(),
                pressed: Vec::new(),
            }
        }
    }

    impl Clocked for Toy {
        fn run(&mut self, _seconds: f64, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
            Ok(())
        }

        fn seconds(&self) -> f64 {
            0.0
        }
    }

    impl Panel for Toy {
        fn press(&mut self, key: Key, _: f64, _: &dyn Fn() -> bool) -> Result<(), Halt> {
            self.pressed.push(key);
            Ok(())
        }

        fn display(&self) -> [u8; 4] {
            let page = self.pressed.len().min(self.pages.len() - 1);
            self.pages[page]
        }
    }

    const BLANK: [u8; 4] = [0; 4];

    #[test]
    fn the_time_shown_is_cleared_before_a_move() {
        // `TI7E`, with its dots.
        let mut toy = Toy::new(&[[0x31, 0x30 | 0x80, 0x07, 0x79]]);
        assert!(toy.clear_time(&NEVER).is_ok());
        assert_eq!(toy.pressed, [Key::Cl]);
        let mut toy = Toy::new(&[BLANK]);
        assert!(toy.clear_time(&NEVER).is_ok());
        assert!(toy.pressed.is_empty());
    }

    #[test]
    fn the_pages_are_turned_until_one_names_the_piece() {
        let question = Question {
            open: &[Key::Info, Key::A1],
            next: Key::White,
            close: Key::Cl,
        };
        // `Pr t` after two more pages.
        let named = [0x73, 0x50, 0, 0x31];
        let mut toy = Toy::new(&[BLANK, BLANK, BLANK, BLANK, named]);
        let piece = toy.ask_promotion(&question, &NEVER);
        assert!(matches!(piece, Ok(Some(Role::Rook))));
        assert_eq!(
            toy.pressed,
            [Key::Info, Key::A1, Key::White, Key::White, Key::Cl]
        );
        let mut toy = Toy::new(&[BLANK]);
        assert!(matches!(toy.ask_promotion(&question, &NEVER), Ok(None)));
        assert_eq!(toy.pressed.len(), 9);
    }
}
