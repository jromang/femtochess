//! The chess boards of the machines as MAME's sensor board device models them
//! (`src/devices/machine/sensorboard.cpp`, BSD-3-Clause, copyright hap): a board of buttons,
//! where a pressed square reads pressed for a moment, and a board of magnets (or reed switches,
//! or plugs), where a square reads occupied while a piece stands on it.

use shakmaty::{Bitboard, Square};

/// The pieces of the starting position.
pub const START: Bitboard = Bitboard(0xffff_0000_0000_ffff);

/// The ranks a selection reaches (a low bit selects): `0xff` in each of their bytes.
fn ranks_of(mux: u8) -> u64 {
    let mut mask = 0;
    for rank in 0..8 {
        if mux & (1 << rank) == 0 {
            mask |= 0xff << (8 * rank);
        }
    }
    mask
}

/// Mephisto boards select ranks low. Any selected magnet pulls its file low.
#[inline]
pub fn scan_ranks(occupied: Bitboard, mux: u8) -> u8 {
    let rows = occupied.0 & ranks_of(mux);
    let four = rows as u32 | (rows >> 32) as u32;
    let two = four as u16 | (four >> 16) as u16;
    !(two as u8 | (two >> 8) as u8)
}

/// Each selected rank lights the same files on the square LED matrix.
#[inline]
pub fn lit_ranks(files: u8, mux: u8) -> Bitboard {
    Bitboard(u64::from_le_bytes([files; 8]) & ranks_of(mux))
}

/// A board of buttons: the square pressed last reads pressed until it lets go.
#[derive(Clone, Copy, Debug, Default)]
pub struct Buttons {
    pressed: Option<Square>,
    /// The cycle it lets go.
    release: u64,
}

impl Buttons {
    /// Presses `square` at cycle `now`, for `delay` cycles.
    pub fn press(&mut self, square: Square, now: u64, delay: u64) {
        self.pressed = Some(square);
        self.release = now + delay;
    }

    /// The pressed square.
    #[inline]
    pub fn pressed(&self) -> Option<Square> {
        self.pressed
    }

    /// Lets it go before its time.
    #[inline]
    pub fn let_go(&mut self) {
        self.pressed = None;
    }

    /// The pressed square, if it is on one of the files `selected` (bit 0 for the a-file): a bit
    /// a rank, rank 1 in bit 0.
    #[inline]
    pub fn on_files(&self, selected: u8) -> u8 {
        match self.pressed {
            Some(square) if selected >> u8::from(square.file()) & 1 != 0 => {
                1 << u8::from(square.rank())
            }
            _ => 0,
        }
    }

    /// The pressed square, if it is on one of the ranks `selected` (bit 0 for rank 1): a bit a
    /// file, the a-file in bit 0.
    #[inline]
    pub fn on_ranks(&self, selected: u8) -> u8 {
        match self.pressed {
            Some(square) if selected >> u8::from(square.rank()) & 1 != 0 => {
                1 << u8::from(square.file())
            }
            _ => 0,
        }
    }

    /// The pressed square of `file` (0 to 7, another line holds none), as [`Buttons::on_files`].
    #[inline]
    pub fn file(&self, file: u8) -> u8 {
        self.on_files(line(file))
    }

    /// The pressed square of `rank` (0 to 7, another line holds none), as [`Buttons::on_ranks`].
    #[inline]
    pub fn rank(&self, rank: u8) -> u8 {
        self.on_ranks(line(rank))
    }

    /// The cycle of its next event: the square let go.
    #[inline]
    pub fn next_event(&self) -> u64 {
        if self.pressed.is_some() {
            self.release
        } else {
            u64::MAX
        }
    }

    /// Brings it up to cycle `now`.
    #[inline]
    pub fn advance(&mut self, now: u64) {
        if now >= self.next_event() {
            self.pressed = None;
        }
    }
}

/// The selection of the line `n` alone, of none past the eighth.
#[inline]
fn line(n: u8) -> u8 {
    1u8.checked_shl(u32::from(n)).unwrap_or(0)
}

/// A click on a square of a board of magnets, as MAME's sensor board takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    /// A piece lifted into the hand.
    Lift,
    /// The hand's piece put on an empty square.
    Put,
    /// The hand's piece put on a piece, which is taken: the square reads empty for a moment.
    Take,
}

/// A board of magnets, its pieces by file and by rank for the programs that read either, and
/// whether a piece is in the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Magnets {
    /// A byte a file, a bit a rank (rank 1 in bit 0).
    files: [u8; 8],
    /// A byte a rank, a bit a file (the a-file in bit 0).
    ranks: [u8; 8],
    hand: bool,
}

impl Magnets {
    /// The pieces in the starting position.
    pub fn start() -> Magnets {
        let mut board = Magnets::default();
        for square in START {
            board.set(square, true);
        }
        board
    }

    /// The occupied squares of `file` (0 to 7): a bit a rank.
    #[inline]
    pub fn file(&self, file: u8) -> u8 {
        self.files[usize::from(file & 7)]
    }

    /// The occupied squares of `rank` (0 to 7): a bit a file, file a in bit 0.
    #[inline]
    pub fn rank(&self, rank: u8) -> u8 {
        self.ranks[usize::from(rank & 7)]
    }

    /// Whether a piece stands on `square`.
    pub fn occupied(&self, square: Square) -> bool {
        self.files[usize::from(square.file())] >> u8::from(square.rank()) & 1 != 0
    }

    /// Sets whether a piece stands on `square`.
    pub fn set(&mut self, square: Square, occupied: bool) {
        let (file, rank) = (square.file(), square.rank());
        let (on_file, on_rank) = (1 << u8::from(rank), 1 << u8::from(file));
        let (files, ranks) = (
            &mut self.files[usize::from(file)],
            &mut self.ranks[usize::from(rank)],
        );
        if occupied {
            *files |= on_file;
            *ranks |= on_rank;
        } else {
            *files &= !on_file;
            *ranks &= !on_rank;
        }
    }

    /// The hand's piece taken off the board (a pawn taken en passant): the hand empty.
    pub fn drop_hand(&mut self) {
        self.hand = false;
    }

    /// A click on `square`: a piece lifted, or the hand's piece put down. A piece taken
    /// ([`Click::Take`]) leaves the square empty: the caller puts the hand's piece there a
    /// moment later ([`Magnets::set`]).
    pub fn click(&mut self, square: Square) -> Click {
        let occupied = self.occupied(square);
        if occupied && self.hand {
            self.set(square, false);
            self.hand = false;
            Click::Take
        } else if occupied {
            self.set(square, false);
            self.hand = true;
            Click::Lift
        } else {
            self.set(square, true);
            self.hand = false;
            Click::Put
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_ranks_share_file_lines() {
        let board = Bitboard::from_square(Square::A1)
            .with(Square::C4)
            .with(Square::H8)
            .with(Square::C7);
        let lifted = board.without(Square::C4);
        let captured = lifted.without(Square::H8);
        for mux in 0..=u8::MAX {
            for occupied in [Bitboard::EMPTY, Bitboard::FULL, board, lifted, captured] {
                let mut expected = 0xff;
                let mut lights = Bitboard::EMPTY;
                for square in Square::ALL {
                    if mux & (1 << u8::from(square.rank())) == 0 {
                        let file = 1 << u8::from(square.file());
                        if occupied.contains(square) {
                            expected &= !file;
                        }
                        if file & 0x85 != 0 {
                            lights.add(square);
                        }
                    }
                }
                assert_eq!(scan_ranks(occupied, mux), expected);
                assert_eq!(lit_ranks(0x85, mux), lights);
            }
        }
    }

    #[test]
    fn a_button_reads_pressed_until_it_lets_go() {
        let mut board = Buttons::default();
        assert_eq!(board.next_event(), u64::MAX);
        board.press(Square::C5, 100, 50);
        assert_eq!((board.file(2), board.rank(4)), (1 << 4, 1 << 2));
        assert_eq!((board.file(3), board.rank(5)), (0, 0));
        assert_eq!((board.file(10), board.rank(12)), (0, 0));
        assert_eq!(board.on_files(0b0000_0110), 1 << 4);
        assert_eq!(board.on_ranks(0b1110_1111), 0);
        board.advance(149);
        assert_eq!(board.pressed(), Some(Square::C5));
        assert_eq!(board.next_event(), 150);
        board.advance(150);
        assert_eq!(board.pressed(), None);
        assert_eq!(board.file(2), 0);
    }

    #[test]
    fn magnets_see_a_piece_moved_and_taken() {
        let mut board = Magnets::start();
        assert_eq!(START, shakmaty::Board::default().occupied());
        assert_eq!((board.file(4), board.rank(1)), (0xc3, 0xff));
        assert_eq!(board.click(Square::E2), Click::Lift);
        assert_eq!(board.click(Square::E4), Click::Put);
        assert!(board.occupied(Square::E4));
        assert_eq!(board.rank(1), 0xef);
        assert_eq!(board.click(Square::E4), Click::Lift);
        assert_eq!(board.click(Square::D7), Click::Take);
        assert!(!board.occupied(Square::D7));
    }
}
