//! The chess boards of the machines as MAME's sensor board device models them
//! (`src/devices/machine/sensorboard.cpp`, BSD-3-Clause, copyright hap): a board of buttons,
//! where a pressed square reads pressed for a moment, and a board of magnets (or reed switches,
//! or plugs), where a square reads occupied while a piece stands on it.

use shakmaty::{Bitboard, Rank, Square};

/// A board of buttons: the square pressed last reads pressed until it lets go.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Buttons {
    pressed: Option<Square>,
    /// The cycle it lets go.
    release: u64,
}

impl Buttons {
    /// Presses `square` at cycle `now`, for `delay` cycles.
    pub(crate) fn press(&mut self, square: Square, now: u64, delay: u64) {
        self.pressed = Some(square);
        self.release = now + delay;
    }

    /// The pressed square of `file` (0 to 7): a bit a rank, rank 1 in bit 0.
    #[inline]
    pub(crate) fn file(&self, file: u8) -> u8 {
        match self.pressed {
            Some(square) if u8::from(square.file()) == file => 1 << u8::from(square.rank()),
            _ => 0,
        }
    }

    /// The cycle of its next event: the square let go.
    #[inline]
    pub(crate) fn next_event(&self) -> u64 {
        if self.pressed.is_some() {
            self.release
        } else {
            u64::MAX
        }
    }

    /// Brings it up to cycle `now`.
    #[inline]
    pub(crate) fn advance(&mut self, now: u64) {
        if self.pressed.is_some() && now >= self.release {
            self.pressed = None;
        }
    }
}

/// A click on a square of a board of magnets, as MAME's sensor board takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Click {
    /// A piece lifted into the hand.
    Lift,
    /// The hand's piece put on an empty square.
    Put,
    /// The hand's piece put on a piece, which is taken: the square reads empty for a moment.
    Take,
}

/// A board of magnets: a byte a file, a bit a rank (rank 1 in bit 0), and whether a piece is in
/// the hand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Magnets {
    files: [u8; 8],
    hand: bool,
}

impl Magnets {
    /// The pieces in the starting position.
    pub(crate) fn start() -> Magnets {
        let start = Bitboard::from_rank(Rank::First)
            | Bitboard::from_rank(Rank::Second)
            | Bitboard::from_rank(Rank::Seventh)
            | Bitboard::from_rank(Rank::Eighth);
        let mut files = [0u8; 8];
        for square in start {
            files[usize::from(square.file())] |= 1 << u8::from(square.rank());
        }
        Magnets { files, hand: false }
    }

    /// The occupied squares of `file` (0 to 7): a bit a rank.
    #[inline]
    pub(crate) fn file(&self, file: u8) -> u8 {
        self.files[usize::from(file & 7)]
    }

    /// The occupied squares of `rank` (0 to 7): a bit a file, file a in bit 0.
    #[inline]
    pub(crate) fn rank(&self, rank: u8) -> u8 {
        let mut data = 0;
        let mut f = 0;
        while f < 8 {
            data |= (self.files[f] >> (rank & 7) & 1) << f;
            f += 1;
        }
        data
    }

    /// Whether a piece stands on `square`.
    pub(crate) fn occupied(&self, square: Square) -> bool {
        self.files[usize::from(square.file())] >> u8::from(square.rank()) & 1 != 0
    }

    /// Sets whether a piece stands on `square`.
    pub(crate) fn set(&mut self, square: Square, occupied: bool) {
        let bit = 1 << u8::from(square.rank());
        let file = &mut self.files[usize::from(square.file())];
        if occupied {
            *file |= bit;
        } else {
            *file &= !bit;
        }
    }

    /// The hand's piece taken off the board (a pawn taken en passant): the hand empty.
    pub(crate) fn drop_hand(&mut self) {
        self.hand = false;
    }

    /// A click on `square`: a piece lifted, or the hand's piece put down. A piece taken
    /// ([`Click::Take`]) leaves the square empty: the caller puts the hand's piece there a
    /// moment later ([`Magnets::set`]).
    pub(crate) fn click(&mut self, square: Square) -> Click {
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
