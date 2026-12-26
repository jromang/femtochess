//! Making the file of puzzles: for the PC's tools and the tests, never the boards' (the `builder`
//! feature).

use std::io::{self, Write};

use femtochess_polyglot as polyglot;
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Position};

use super::{MAGIC, ROOKS, Raw, STEPS, VERSION, step};

/// Makes a file of puzzles.
#[derive(Debug, Default)]
pub struct Builder {
    /// Each puzzle's step, an order without meaning within it, and its record.
    records: Vec<(usize, u64, Vec<u8>)>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder::default()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Adds a puzzle as Lichess writes it: the position, the moves in UCI separated by spaces.
    /// `None`, and nothing added, when it does not read back as it was.
    pub fn add(
        &mut self,
        id: &str,
        fen: &str,
        moves: &str,
        rating: u16,
        themes: u64,
    ) -> Option<()> {
        if id.len() != 5 || !id.is_ascii() {
            return None;
        }
        let start: Chess = fen
            .parse::<Fen>()
            .ok()?
            .into_position(CastlingMode::Standard)
            .ok()?;
        let setup = start.to_setup(EnPassantMode::Legal);
        let mut record = Vec::with_capacity(48);
        record.extend(rating.to_le_bytes());
        record.extend(&themes.to_le_bytes()[..5]);
        record.extend(id.as_bytes());
        let mut flags = u8::from(setup.turn == Color::Black);
        for (i, rook) in ROOKS.into_iter().enumerate() {
            if setup.castling_rights.contains(rook) {
                flags |= 2 << i;
            }
        }
        record.push(flags);
        record.push(setup.ep_square.map_or(255, |s| u8::from(s.file())));
        record.extend(setup.board.occupied().0.to_le_bytes());
        let codes: Vec<u8> = setup
            .board
            .occupied()
            .into_iter()
            .filter_map(|s| setup.board.piece_at(s))
            .map(|p| u8::from(p.role) | if p.color == Color::Black { 8 } else { 0 })
            .collect();
        record.extend(
            codes
                .chunks(2)
                .map(|pair| pair.iter().rev().fold(0, |byte, code| byte << 4 | code)),
        );
        let mut position = start.clone();
        let mut played = Vec::new();
        for uci in moves.split_whitespace() {
            let m = uci.parse::<UciMove>().ok()?.to_move(&position).ok()?;
            record.extend(polyglot::encode(m).to_le_bytes());
            position.play_unchecked(m);
            played.push(m);
        }
        if played.len() < 2 || u8::try_from(record.len()).is_err() {
            return None;
        }
        // What the card's reader makes of it.
        let raw = Raw::new(&record)?;
        let read = raw.puzzle()?;
        let mut first = start.clone();
        first.play_unchecked(*played.first()?);
        if read.start != start || read.moves != played || raw.puzzle_board()? != *first.board() {
            return None;
        }
        // The id's own bits, stirred: a step's puzzles in no order of quality.
        let order = id.bytes().fold(0xcbf2_9ce4_8422_2325, |h: u64, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        self.records.push((step(rating), order, record));
        Some(())
    }

    /// Writes the file; `source` says where the puzzles come from.
    pub fn write(mut self, source: &str, out: &mut impl Write) -> io::Result<()> {
        let small = |size: usize| u32::try_from(size).map_err(io::Error::other);
        self.records.sort();
        out.write_all(MAGIC)?;
        out.write_all(&VERSION.to_le_bytes())?;
        out.write_all(&small(self.records.len())?.to_le_bytes())?;
        let named = u16::try_from(source.len()).map_err(io::Error::other)?;
        out.write_all(&named.to_le_bytes())?;
        out.write_all(source.as_bytes())?;
        let mut sizes = [0; STEPS];
        let mut themes = [0u64; STEPS];
        for (step, _, record) in &self.records {
            if let (Some(size), Some(themes)) = (sizes.get_mut(*step), themes.get_mut(*step)) {
                *size += record.len() + 1;
                *themes |= Raw::new(record).map_or(0, Raw::themes);
            }
        }
        let mut at = 0;
        out.write_all(&small(at)?.to_le_bytes())?;
        for size in sizes {
            at += size;
            out.write_all(&small(at)?.to_le_bytes())?;
        }
        for bits in themes {
            out.write_all(&bits.to_le_bytes())?;
        }
        for (_, _, record) in &self.records {
            let length = u8::try_from(record.len()).map_err(io::Error::other)?;
            out.write_all(&[length])?;
            out.write_all(record)?;
        }
        out.flush()
    }
}
