use shakmaty::{Bitboard, Square};

/// A square shown for this many looks is the machine's.
pub(super) const STEADY: u32 = 3;

pub(super) struct Indication {
    pub square: Square,
    pub lit: Bitboard,
    pub at: f64,
}
