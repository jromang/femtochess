//! Saitek RISC 2500, Mephisto Montreux and Tasc R30/R40. Hardware references:
//! MAME saitek/risc2500.cpp, tasc/tasc.cpp and machine/smartboard.cpp
//! (BSD-3-Clause, Sandro Ronco and hap). All engines run from user ROMs.
use crate::{
    cpu::arm::{Board, Core, Port},
    follow::{Clocked, Halt, Hands, Shown},
    opponent::Program,
    pressure::{self, PressureBoard},
};
use shakmaty::{Chess, Move, Role, Square};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Model {
    Saitek,
    Montreux,
    R30,
    R40,
}
impl Model {
    pub fn of_set(set: &str) -> Option<Self> {
        match set {
            "risc2500" | "risc2500a" => Some(Self::Saitek),
            "montreux" => Some(Self::Montreux),
            "tascr30" | "tascr30a" | "tascr30b" | "tascr30g" => Some(Self::R30),
            "tascr40" | "tascr40a" | "tascr40b" | "tascr40g" => Some(Self::R40),
            _ => None,
        }
    }
    fn image(self, set: &[u8]) -> Arc<[u8]> {
        if matches!(self, Self::R30 | Self::R40) {
            let (low, high) = set.split_at(set.len() / 2);
            low.as_chunks::<2>()
                .0
                .iter()
                .zip(high.as_chunks::<2>().0)
                .flat_map(|(l, h)| [l[0], l[1], h[1], h[0]])
                .collect()
        } else {
            set.into()
        }
    }
    pub(crate) fn size(self) -> usize {
        if matches!(self, Self::Saitek) {
            131072
        } else {
            262144
        }
    }
}

// The SB30 returns a one-hot identifier per piece, one bit per scan
// of all 64 squares. Both the serial scan and the LEDs start at h8.
#[derive(Clone)]
struct SmartBoard {
    pieces: [u8; 64],
    scan: [u8; 64],
    pending: bool,
    index: u32,
    held: u8,
    lit: u64,
    nvram: Vec<u8>,
    history: crate::cpu::arm::Pages,
}
impl SmartBoard {
    fn new() -> Self {
        let mut pieces = [0; 64];
        pieces[..8].copy_from_slice(&[9, 1, 13, 6, 4, 14, 2, 10]);
        pieces[56..].copy_from_slice(&[7, 15, 11, 5, 3, 12, 16, 8]);
        for i in 0..8 {
            pieces[8 + i] = 17 + i as u8;
            pieces[48 + i] = 25 + i as u8
        }
        Self {
            pieces,
            scan: [0; 64],
            pending: false,
            index: 0,
            held: 0,
            lit: 0,
            history: Default::default(),
            nvram: vec![0; 131072],
        }
    }
    fn square(&self) -> usize {
        63 - ((self.index as usize & 7) * 8 + ((self.index as usize >> 3) & 7))
    }
    fn data(&self) -> u32 {
        u32::from(self.scan[self.square()] == 1 + (self.index >> 6 & 31) as u8)
    }
    fn pins(&mut self, old: u32, new: u32) {
        let falling = old & !new;
        if falling & 0x40000000 != 0 {
            if self.pending {
                self.scan = self.pieces;
                self.pending = false;
                self.index = 0;
            } else if old & 0x80000000 != 0 {
                self.lit |= 1 << self.square()
            }
        }
        if falling & 0x80000000 != 0 {
            self.index = (self.index + 1) & 2047;
            self.pending |= new & 0x40000000 != 0;
        }
    }
    fn touch(&mut self, sq: Square) {
        let piece = &mut self.pieces[usize::from(sq)];
        if self.held == 0 {
            self.held = std::mem::take(piece)
        } else {
            *piece = std::mem::take(&mut self.held)
        }
    }
}

#[derive(Clone, Default)]
struct Panel {
    control: u32,
    row: u32,
    key: u32,
    leds: [u8; 2],
    smart: Option<Box<SmartBoard>>,
}
impl Port for Panel {
    fn read(&mut self, a: u32) -> u32 {
        match a {
            0x01000000 => {
                let key = if self.row & self.control != 0 {
                    self.key
                } else {
                    0
                };
                key | self.smart.as_ref().map_or(0, |s| s.data())
            }
            0x03000000..=0x0307ffff => self
                .smart
                .as_ref()
                .map_or(0, |s| u32::from(s.nvram[(a as usize & 0x7ffff) >> 2])),
            _ => 0,
        }
    }
    fn write(&mut self, a: u32, x: u32, mask: u32) {
        if a == 0x01000000 {
            let old = self.control;
            self.control = (old & !mask) | x;
            if let Some(s) = &mut self.smart {
                s.pins(old, self.control)
            } else {
                for (i, led) in self.leds.iter_mut().enumerate() {
                    if self.control & (1 << (30 + i)) != 0 {
                        *led |= !self.control as u8
                    }
                }
            }
        } else if (0x03000000..0x03080000).contains(&a)
            && mask & 255 != 0
            && let Some(s) = &mut self.smart
        {
            s.nvram[(a as usize & 0x7ffff) >> 2] = x as u8;
        }
    }
}

#[derive(Clone)]
pub struct Machine {
    core: Core<Panel>,
    clock: u64,
    elapsed: u64,
    tick: u64,
}
impl Machine {
    pub fn new(model: Model, set: &[u8]) -> Self {
        let mut panel = Panel::default();
        let (board, clock) = match model {
            Model::R30 => (Board::Tasc30, 30_000_000),
            Model::R40 => (Board::Tasc40, 40_000_000),
            Model::Saitek | Model::Montreux => (Board::Saitek, 14_160_000),
        };
        if board.is_tasc() {
            panel.smart = Some(Box::new(SmartBoard::new()));
        }
        Self {
            core: Core::new(board, model.image(set), panel),
            clock,
            elapsed: 0,
            tick: 1,
        }
    }
    fn advance(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Some(b) = &mut self.core.io.smart
            && b.nvram.is_empty()
        {
            b.history.restore(&mut b.nvram)
        }
        let end = self.elapsed + (self.clock as f64 * seconds).round() as u64;
        while self.elapsed < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let interrupt = self.tick * self.clock / 256;
            if self.elapsed >= interrupt {
                self.core.fiq = true;
                self.tick += 1;
                continue;
            }
            self.elapsed += u64::from(self.core.run((interrupt.min(end) - self.elapsed) as u32)?);
        }
        Ok(())
    }
    fn press(
        &mut self,
        row: u32,
        data: u32,
        time: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.io.row = 1 << row;
        self.core.io.key = data;
        let result = self.advance(time.min(0.35), stop);
        self.core.io.row = 0;
        result?;
        self.advance((time - 0.35).max(0.), stop)
    }
}
impl Program for Machine {
    fn start(&mut self, _: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(
            if self.core.io.smart.is_some() {
                12.
            } else {
                10.
            },
            stop,
        )
    }
}
impl Clocked for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(s, stop)
    }
    fn seconds(&self) -> f64 {
        self.elapsed as f64 / self.clock as f64
    }
}
impl PressureBoard for Machine {
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(s, stop)
    }
    fn seconds(&self) -> f64 {
        Clocked::seconds(self)
    }
    fn press_square(&mut self, sq: Square, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Some(smart) = &mut self.core.io.smart {
            smart.touch(sq);
            self.advance(s, stop)
        } else {
            self.press(u32::from(sq.rank()), 128 >> u32::from(sq.file()), s, stop)
        }
    }
    fn press_promotion(&mut self, r: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match r {
            Role::Queen => 4,
            Role::Rook => 3,
            Role::Bishop => 2,
            Role::Knight => 1,
            _ => return Err(Halt::Stopped),
        };
        if self.core.io.smart.is_some() {
            for _ in key..4 {
                self.press(1, 0x40000000, 0.5, stop)?
            }
            self.press(3, 0x20000000, 0.5, stop)
        } else {
            self.press(key, 0x40000000, 1., stop)
        }
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let panel = &mut self.core.io;
        let lit = if let Some(s) = &mut panel.smart {
            std::mem::take(&mut s.lit)
        } else {
            let [file, rank] = std::mem::take(&mut panel.leds);
            if file.count_ones() == 1 && rank.count_ones() == 1 {
                1 << (rank.trailing_zeros() * 8 + file.trailing_zeros())
            } else {
                0
            }
        };
        let square = (lit.count_ones() == 1).then(|| Square::new(lit.trailing_zeros()));
        (square, None)
    }
}
impl Hands for Machine {
    fn compact(&mut self) {
        self.core.compact();
        if let Some(b) = &mut self.core.io.smart {
            b.history.save(&mut b.nvram)
        }
    }
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, p, m, stop)?;
        // The last touch for en passant removes a pawn from the SB30.
        if m.is_en_passant()
            && let Some(smart) = &mut self.core.io.smart
        {
            smart.held = 0;
        }
        Ok(())
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.core.io.smart.is_some() {
            self.press(0, 0x20000000, 0.5, stop)
        } else {
            self.press(5, 0x80000000, 1., stop)
        }
    }
    fn answer_within(&mut self, p: &Chess, t: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        if self.core.io.smart.is_none() {
            return pressure::answer(self, p, t, stop);
        }
        // The SB30 alternates source and destination every quarter second.
        let start = Clocked::seconds(self);
        while Clocked::seconds(self) - start < t {
            self.core.io.smart.as_mut()?.lit = 0;
            self.advance(0.55, stop).ok()?;
            let lit = shakmaty::Bitboard(self.core.io.smart.as_ref()?.lit);
            if lit.count() != 2 {
                continue;
            }
            let Some(m) = lit.into_iter().find_map(|from| {
                let to = lit.without(from).single_square()?;
                crate::follow::move_from_to(p, from, to, None)
            }) else {
                continue;
            };
            let at = Clocked::seconds(self);
            self.play(p, m, stop).ok()?;
            return Some(Shown { m, at });
        }
        None
    }
}
impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("pc", &self.core.pc())
            .field("elapsed", &self.elapsed)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires local ROM sets"]
    fn r40_programs_use_the_extra_ram_during_search() {
        use shakmaty::{Position, uci::UciMove};
        let root = std::env::var("FEMTOCHESS_ROMS").expect("FEMTOCHESS_ROMS");
        for set in ["tascr40", "tascr40a", "tascr40b", "tascr40g"] {
            let archive = crate::rom::archive_set(set);
            let zip = std::fs::read(format!("{root}/{archive}.zip")).expect(archive);
            let rom = crate::rom::load_set(&zip, set).expect(set);
            let mut board = Machine::new(Model::of_set(set).expect(set), &rom);
            let stop = &|| false;
            board.start("", stop).expect("boot");
            let mut pos = Chess::default();
            let mv = "b1a3"
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(&pos)
                .expect("legal move");
            let before = board.core.ram()[0x80000..].to_vec();
            board.play(&pos, mv, stop).expect("1.Na3");
            pos.play_unchecked(mv);
            let reply = board.answer_within(&pos, 60., stop).expect(set);
            assert!(pos.is_legal(reply.m));
            let changed = before
                .iter()
                .zip(&board.core.ram()[0x80000..])
                .filter(|(a, b)| a != b)
                .count();
            eprintln!("{set} changed {changed} bytes above 512 KiB");
            assert!(changed > 0, "{set}");
        }
    }

    #[test]
    fn sb30_serial_scan_is_latched_and_piece_ids_are_unique() {
        let mut s = SmartBoard::new();
        let mut ids = s.pieces;
        ids.sort_unstable();
        assert!(ids[32..].iter().copied().eq(1..=32));
        s.pins(0xc0000000, 0x40000000);
        s.pins(0x40000000, 0);
        assert_eq!(s.square(), usize::from(Square::H8));
        s.touch(Square::H8);
        s.touch(Square::A3);
        assert_eq!(s.pieces[usize::from(Square::A3)], 8);
        for _ in 0..7 * 64 {
            s.pins(0x80000000, 0)
        }
        assert_eq!(s.data(), 1);
        s.pins(0xc0000000, 0x80000000);
        assert_eq!(s.lit, 1 << 63);
    }
}
