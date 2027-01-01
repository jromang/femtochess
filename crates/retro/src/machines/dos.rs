//! DOS opponents. Only the executable and the files it reads are mounted.
//! Keyboard input goes through BIOS or DOS. Read the game's board at a known program
//! boundary, since the programs also put hypothetical positions there during search.

use std::sync::Arc;

use shakmaty::{CastlingSide, Chess, Color, Move, Piece, Position, Role, Square};

use crate::cpu::i86::pc::wide::Wide;
use crate::cpu::i86::pc::{File, HZ, Pc};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, target};
use crate::opponent::{Program, number_in};
use crate::player::board_reply;
use crate::rom::{VerifiedSet, set_files};
mod cache;
mod wide;

models! {
    pub enum Model {
        Bluebush = "bluebush",
        Trainer = "bftc",
        Cyrus = "cyrus",
        KnightStalker = "kstalker",
        Advantage = "mephadv",
        Patzer = "patzer",
        Spoc = "spoc",
        Mirage = "mirage174",
        Gandalf = "gandalf21",
        Diep = "diep140",
        Virtua = "vchess",
        Centaur = "centaur3",
        Colossus = "colossus",
        Comet = "comet",
        Diogenes = "diogenes501",
        Fritz = "fritz2",
        Fritz3 = "fritz3",
        Genius = "genius1",
        Genius2 = "genius2",
        Genius3 = "genius3",
        Genius4 = "genius4",
        Genius5 = "genius5",
        Gideon = "gideon",
        Hiarcs = "hiarcs1",
        Hiarcs2 = "hiarcs2",
        Hiarcs3 = "hiarcs3",
        Hiarcs4 = "hiarcs4",
        Hiarcs6 = "hiarcs6",
        Hiarcs7 = "hiarcs71",
        Isi = "isichess25",
        Kallisto = "kallisto2",
        KChess12 = "kchess12",
        KChess15 = "kchess15",
        KChess20 = "kchess20",
        KChess22 = "kchess22",
        Siberian106 = "siberian106",
        Siberian201 = "siberian201",
        Siberian215 = "siberian215",
        Wappler = "wappler",
        World = "wcc87",
        Chess88 = "chess88",
        ChessFiz14 = "chessfiz14",
        ChessFiz16 = "chessfiz16",
        EdChess202 = "edchess202",
        EdChess230 = "edchess230",
        EdChess3 = "edchess3",
        MyChess = "mychess",
        Nova100 = "nova100",
        Nova111 = "nova111",
        Nova112 = "nova112",
        Now = "now100",
        Phil1360 = "phil1360",
        Phil1420 = "phil1420",
        Phil1502 = "phil1502",
        Power53 = "power53",
        Power60 = "power60",
        YChess108 = "ychess108",
        YChess109 = "ychess109",
        YChess110 = "ychess110",
        Nero = "nero53",
        Nimzo = "nimzo35",
        Psion = "psion213",
        Rex = "rex230",
        Socrates = "socrates95",
        Tiger = "tiger10",
        Tal = "cstal",
        TascBase = "tascbase",
        MChess = "mchess171",
        MChess4 = "mcp4",
        MChess5 = "mcp5",
        MChess6 = "mcp6",
        MChess7 = "mcp7",
        MChess8 = "mcp8",
        Champion = "cc2175",
        Grandmaster = "gmchess",
        ChessPlayer = "cp2150",
        Quest = "quest31",
        Complete = "ccs",
        Battle = "battle",
        Battle4000 = "battle4000",
        Gambit = "kgambit",
        Chessmaster3000 = "cm3000",
        Chessmaster2000 = "cm2000",
        Chessmaster = "cm2100",
        Sargon3 = "sargon3",
        Sargon4 = "sargon4",
        Sargon5 = "sargon5",
        Rebel7 = "rebel7",
        Rebel8 = "rebel8",
        Rebel9 = "rebel9",
        Rebel10 = "rebel10",
        Decade = "decade3",
        Century = "century12",
        Rebel = "rebel12",
        WChess = "wchess105",
        Zarkov = "zarkov304",
        Zeus = "zeus31",
    }
}

impl Model {
    fn wide_hiarcs(self) -> bool {
        matches!(
            self,
            Self::Hiarcs2 | Self::Hiarcs3 | Self::Hiarcs4 | Self::Hiarcs6 | Self::Hiarcs7
        )
    }

    fn mchess(self) -> bool {
        matches!(
            self,
            Self::MChess
                | Self::MChess4
                | Self::MChess5
                | Self::MChess6
                | Self::MChess7
                | Self::MChess8
        )
    }
}

// Code offsets relative to the relocated MZ image. Diogenes returns from making a
// recorded move here, before starting its permanent brain.
const DIOGENES_KEY: u32 = 0x2cd9;
const DIOGENES_MOVE: u32 = 0x4408;
const NERO_KEY: u32 = 0x1b508;
const PSION_KEY: u32 = 0xe56;
const HIARCS_KEY: u32 = 0x245b8;
const HIARCS_DIALOG: u32 = 0x210b1;
const CENTAUR_KEY: u32 = 0x27121;
const COLOSSUS_KEY: u32 = 0x1027;
// Before Colossus puts the expected human reply on its board for pondering.
const COLOSSUS_MOVE: u32 = 0x631;
const FILE_KEYS: [u8; 8] = [0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23];
// Zarkov calls the same keyboard routine from the search and the game loop.
// Only the latter has the top-level stack frame and a stable board.
const ZARKOV_KEY: u32 = 0x25764;
const ZARKOV_FRAME: u16 = 0xd9c8;
// A modal message after announcing a check can hold the game loop until Enter.
const ZARKOV_DIALOG: u16 = 0xd8da;
const ZARKOV_READ: u32 = 0x25793;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
enum State {
    Off(#[serde(skip)] Arc<[File]>),
    On(Box<Pc>),
    Wide(Box<Wide>),
}

#[derive(Clone)]
pub struct Machine {
    model: Model,
    state: State,
    cache: Option<cache::Cache>,
}

debug_by_time!(Machine);

/// The 86Box controls omit the opening books after verifying the complete set.
/// A normal firmware build always mounts the player's files.
pub fn depth_control() -> bool {
    cfg!(feature = "board-bench") && option_env!("FEMTOCHESS_BENCH_FIXED") == Some("1")
}

fn castle_or_coordinates(m: Move, keys: &str) -> &str {
    match m.castling_side() {
        Some(CastlingSide::KingSide) => "o-o",
        Some(CastlingSide::QueenSide) => "o-o-o",
        None => keys,
    }
}

impl Machine {
    fn zarkov_input(&mut self, m: Move, keys: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let input = castle_or_coordinates(m, keys);
        // While pondering Zarkov can poll several times per key. Wait
        // for each actual DOS read before sending the next character.
        for key in input.bytes().chain(std::iter::once(b'\r')) {
            self.pc()?.type_keys(&[key]);
            self.reach(ZARKOV_READ, stop)?;
        }
        Ok(())
    }

    pub fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        if set.set() != model.set() {
            return None;
        }
        let mut bytes = set.shared_bytes();
        let mut files = Vec::new();
        for file in set_files(model.set()) {
            if file.size > bytes.len() {
                return None;
            }
            files.push(File {
                name: file.file,
                data: bytes.split_to(file.size),
            });
        }
        if depth_control() && matches!(model, Model::Comet | Model::Rex) {
            files.retain(|file| !matches!(file.name, "REX.BOK" | "COMET.SBK" | "COMET.LBK"));
        } else if model == Model::Comet {
            // Comet requires an empty companion to the opening book.
            files.push(File {
                name: "COMET.HBK",
                data: Vec::new().into(),
            });
        }
        Some(Self {
            model,
            state: State::Off(files.into()),
            cache: None,
        })
    }

    fn pc(&mut self) -> Result<&mut Pc, Halt> {
        match &mut self.state {
            State::Off(_) | State::Wide(_) => Err(Halt::Refused),
            State::On(pc) => Ok(pc),
        }
    }

    fn reach(&mut self, offset: u32, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.pc()?.run_until(HZ * 8, Some(offset), stop)? {
            Ok(())
        } else {
            Err(Halt::Refused)
        }
    }

    fn zarkov_reply(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Move, FollowError> {
        let end = self
            .pc()?
            .cycles()
            .saturating_add((longest * HZ as f64) as u64);
        // The game loop polls once after accepting the player's move, and again
        // when starting to ponder. The first poll still shows the input position.
        for _ in 0..4 {
            let pc = self.pc()?;
            loop {
                if !pc.run_until(end.saturating_sub(pc.cycles()), Some(ZARKOV_KEY), stop)? {
                    return Err(FollowError::Silent);
                }
                if matches!(pc.stack_pointer(), ZARKOV_FRAME | ZARKOV_DIALOG) {
                    break;
                }
            }
            if pc.stack_pointer() == ZARKOV_DIALOG {
                // A mating move opens the result menu instead of returning to play.
                if let Ok(m) = board_reply(position, |sq| self.piece(sq)) {
                    let mut after = position.clone();
                    after.play_unchecked(m);
                    if after.is_game_over() {
                        return Ok(m);
                    }
                }
                let pc = self.pc()?;
                pc.type_keys(b"\r");
                if !pc.run_until(end.saturating_sub(pc.cycles()), Some(ZARKOV_READ), stop)? {
                    return Err(FollowError::Silent);
                }
                continue;
            }
            if let Ok(m) = board_reply(position, |sq| self.piece(sq)) {
                return Ok(m);
            }
        }
        Err(FollowError::Misread)
    }

    fn polled_reply(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Move, FollowError> {
        let centaur = self.model == Model::Centaur;
        let model = self.model;
        let end = self
            .pc()?
            .cycles()
            .saturating_add((longest * HZ as f64) as u64);
        // Centaur polls between characters. HIARCS polls while switching sides.
        let pc = self.pc()?;
        pc.run_until(HZ.min(end.saturating_sub(pc.cycles())), None, stop)?;
        loop {
            let pc = self.pc()?;
            let remaining = end.saturating_sub(pc.cycles());
            let poll = match model {
                Model::Centaur => pc.run_to(remaining, [CENTAUR_KEY], stop),
                Model::Psion => pc.run_to(remaining, [PSION_KEY], stop),
                _ => pc.run_to(remaining, [HIARCS_KEY, HIARCS_DIALOG], stop),
            };
            match poll {
                Ok(None) => return Err(FollowError::Silent),
                Ok(Some(HIARCS_DIALOG)) => {
                    if let Ok(m) = board_reply(position, |sq| self.piece(sq)) {
                        let mut after = position.clone();
                        after.play_unchecked(m);
                        if after.is_game_over() {
                            return Ok(m);
                        }
                    }
                    continue;
                }
                Ok(Some(_)) => {}
                // A game-ending move opens a modal result box with a blocking BIOS read.
                Err(Halt::Refused) if centaur => {
                    let m = board_reply(position, |sq| self.piece(sq))?;
                    let mut after = position.clone();
                    after.play_unchecked(m);
                    return if after.is_game_over() {
                        Ok(m)
                    } else {
                        Err(Halt::Refused.into())
                    };
                }
                Err(halt) => return Err(halt.into()),
            }
            // Only the book and main command loop have a stable board.
            if centaur && !matches!(pc.stack_pointer(), 0x293e | 0x3fe0) {
                continue;
            }
            if let Ok(m) = board_reply(position, |sq| self.piece(sq)) {
                return Ok(m);
            }
            let pc = self.pc()?;
            pc.run_until((HZ / 100).min(end.saturating_sub(pc.cycles())), None, stop)?;
        }
    }

    fn arrow(&mut self, scan: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.pc()?.scan(scan);
        if self.model == Model::Nero {
            self.reach(NERO_KEY, stop)?;
        }
        Ok(())
    }

    fn scan_move(&mut self, from: Square, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for sq in [from, to] {
            self.wide()?.key(
                FILE_KEYS[usize::from(sq.file())],
                b'a' + u8::from(sq.file()),
                stop,
            )?;
            self.wide()?
                .key(2 + u8::from(sq.rank()), b'1' + u8::from(sq.rank()), stop)?;
        }
        if self.model.wide_hiarcs() {
            self.wide()?.key(0x1c, 13, stop)?;
        }
        Ok(())
    }

    fn type_move(&mut self, from: Square, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for sq in [from, to] {
            self.pc()?
                .keystroke(FILE_KEYS[usize::from(sq.file())], stop)?;
            self.pc()?.keystroke(2 + u8::from(sq.rank()), stop)?;
            if self.model == Model::Colossus || sq == to {
                self.pc()?.keystroke(0x1c, stop)?;
            }
        }
        Ok(())
    }

    fn cursor_move(
        &mut self,
        from: Square,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        // The cursor stops at the edge. Anchor it at a1 even after a side switch.
        let mut cursor = Square::A1;
        for key in [0x4b, 0x50].into_iter().cycle().take(14) {
            self.arrow(key, stop)?;
        }
        for dest in [from, to] {
            let dx = i32::from(dest.file()) - i32::from(cursor.file());
            let dy = i32::from(dest.rank()) - i32::from(cursor.rank());
            for (delta, back, forward) in [(dx, 0x4b, 0x4d), (dy, 0x50, 0x48)] {
                for _ in 0..delta.abs() {
                    self.arrow(if delta < 0 { back } else { forward }, stop)?;
                }
            }
            self.pc()?.type_keys(b"\r");
            if dest == from && self.model == Model::Nero {
                self.reach(NERO_KEY, stop)?;
            }
            cursor = dest;
        }
        Ok(())
    }

    fn piece(&self, sq: Square) -> Option<Piece> {
        let State::On(pc) = &self.state else {
            return None;
        };
        let file = usize::from(sq.file());
        let rank = usize::from(sq.rank());
        let ram = pc.ram();
        match self.model {
            Model::Psion => {
                // Psion keeps a display copy independent of the search board.
                let code = *ram.get(0x1ea73 + 8 * (7 - rank) + file)?;
                let role = match code & 0x38 {
                    0 if code != 0 => Role::King,
                    8 => Role::Rook,
                    16 => Role::Queen,
                    24 => Role::Bishop,
                    32 => Role::Knight,
                    40 => Role::Pawn,
                    _ => return None,
                };
                Some(role.of(Color::from_white(code & 0x80 == 0)))
            }
            Model::Diogenes | Model::Nero => {
                let (code, white) = if self.model == Model::Nero {
                    let signed = *ram.get(0x2f988 + 8 * file + rank)? as i8;
                    (signed.unsigned_abs(), signed > 0)
                } else {
                    let at = 0x20602 + 32 * rank + 2 * file;
                    (*ram.get(at)?, *ram.get(at + 1)? == 0)
                };
                let role = match code {
                    1 => Role::King,
                    2 => Role::Queen,
                    3 => Role::Rook,
                    4 => Role::Bishop,
                    5 => Role::Knight,
                    6 => Role::Pawn,
                    _ => return None,
                };
                Some(role.of(Color::from_white(white)))
            }
            Model::Zarkov | Model::Hiarcs | Model::Colossus | Model::Centaur => {
                let (code, white) = if self.model == Model::Hiarcs {
                    let at = 0x37429 + 16 * usize::from(sq);
                    (*ram.get(at)?, *ram.get(at + 1)? == 0)
                } else if self.model == Model::Centaur {
                    let code = *ram.get(0x48222 + usize::from(sq))?;
                    (code & 7, code & 0x10 == 0)
                } else if self.model == Model::Colossus {
                    let signed = *ram.get(0x1cfbb + 10 * rank + file)? as i8;
                    (signed.unsigned_abs().checked_sub(1)?, signed > 0)
                } else {
                    let code = *ram.get(0x43b5a + 32 * rank + 2 * file)?;
                    (code & 7, code & 0x10 != 0)
                };
                let role = match code {
                    1 => Role::Pawn,
                    2 => Role::Knight,
                    3 => Role::Bishop,
                    4 => Role::Rook,
                    5 => Role::Queen,
                    6 => Role::King,
                    _ => return None,
                };
                Some(role.of(Color::from_white(white)))
            }
            // The other profiles read their position from the 386.
            _ => None,
        }
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;
    fn first_level(&self) -> u8 {
        1
    }
    fn level(&self, text: &str) -> Option<u8> {
        match self.model {
            Model::Rex => number_in(text, 1..=4),
            Model::MChess8 if matches!(text, "2" | "4") => number_in(text, 2..=4),
            _ if text == "default" => Some(self.first_level()),
            _ => None,
        }
    }

    fn wake(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let State::Off(files) = &self.state else {
            return Ok(());
        };
        if stop() {
            return Err(Halt::Stopped);
        }
        if let Some(cache) = &self.cache
            && let Some(state) = cache.load(files)
        {
            self.state = state;
            return Ok(());
        }
        if wide::goal(self.model).is_some() {
            self.state = State::Wide(wide::boot(files.clone(), self.model, stop)?);
            self.save_boot(stop);
            return Ok(());
        }
        let mut pc = Pc::load(&files.first().ok_or(Halt::Crashed)?.data, files.clone())?;
        let start = match self.model {
            Model::Psion => {
                pc.type_keys(b"C");
                PSION_KEY
            }
            Model::Centaur => {
                pc.enable_ega();
                CENTAUR_KEY
            }
            Model::Colossus => COLOSSUS_KEY,
            Model::Diogenes => DIOGENES_KEY,
            Model::Hiarcs => {
                pc.command_tail(b" -s")?;
                pc.enable_ega();
                HIARCS_KEY
            }
            Model::Nero => {
                pc.enable_ega();
                NERO_KEY
            }
            Model::Zarkov => ZARKOV_KEY,
            _ => return Err(Halt::Refused),
        };
        if !pc.run_until(HZ * 40, Some(start), stop)? {
            return Err(Halt::Refused);
        }
        match self.model {
            Model::Colossus => {
                // Ctrl-Q, then Insert on the centred option in both dialogs.
                // Disable background search to keep the keyboard available.
                pc.keyboard_events(&[0x1d, 0x10, 0x90, 0x9d], stop)?;
                for _ in 0..2 {
                    pc.run_until(HZ, None, stop)?;
                    pc.keystroke(0x52, stop)?;
                }
            }
            Model::Centaur => {
                pc.type_keys(b"\r");
                if !pc.run_until(HZ * 8, Some(start), stop)? {
                    return Err(Halt::Refused);
                }
                // F4, Level, 1. The game loop polls between typed characters.
                pc.scan(0x3e);
                pc.type_keys(b"l1\r");
                pc.run_until(HZ, None, stop)?;
            }
            Model::Hiarcs => {
                // Alt, Level > Instant.
                for code in [0x38, 0x4d, 0x50, 0x1c] {
                    pc.keystroke(code, stop)?;
                }
            }
            _ => {}
        }
        if matches!(self.model, Model::Centaur | Model::Hiarcs | Model::Colossus)
            && !pc.run_until(HZ * 8, Some(start), stop)?
        {
            return Err(Halt::Refused);
        }
        pc.compact();
        self.state = State::On(Box::new(pc));
        self.save_boot(stop);
        Ok(())
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.wake(stop)?;
        if self.model == Model::Rex {
            wide::rex_level(self.wide()?, level, stop)?;
        } else if self.model == Model::MChess8 && level != self.first_level() {
            wide::mcp8_depth(self.wide()?, level, stop)?;
        }
        Ok(())
    }
}

impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        match &self.state {
            State::Off(_) => 0.0,
            State::On(pc) => pc.cycles() as f64 / HZ as f64,
            State::Wide(pc) => pc.cycles() as f64 / HZ as f64,
        }
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let State::Wide(pc) = &mut self.state {
            pc.run((seconds * HZ as f64) as u64, None, stop)?;
            return Ok(());
        }
        self.pc()?
            .run_until((seconds * HZ as f64) as u64, None, stop)?;
        Ok(())
    }
}

impl Machine {
    fn swap_hiarcs(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Alt, then HIARCS > Swap.
        for code in [0x38, 0x4d, 0x4d, 0x4d, 0x50, 0x50, 0x1c] {
            self.pc()?.keystroke(code, stop)?;
        }
        Ok(())
    }

    fn start_search(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        match self.model {
            Model::Diogenes => self.pc()?.type_keys(b"s\r"),
            Model::Trainer
            | Model::Genius
            | Model::Genius2
            | Model::Genius3
            | Model::Genius4
            | Model::Genius5
            | Model::Socrates => {
                self.wide()?.key(0x2e, 0, stop)?;
            }
            Model::Kallisto => self.wide()?.key(0x14, 0, stop)?,
            Model::WChess => self.wide()?.text(b"g\r"),
            Model::Tiger => self.wide()?.key(0x40, 0, stop)?,
            model if model.mchess() => self.wide()?.text(b"m"),
            Model::Gideon => self.wide()?.key(0x3c, 0, stop)?,
            Model::Tal => self.wide()?.key(0x1f, 0, stop)?, // Alt-S, change sides.
            Model::TascBase => wide::tasc_click(self.wide()?, 486, 94, stop)?,
            Model::Grandmaster => self.wide()?.text(&[0, 0x22]), // DOS extended Alt-G.
            Model::ChessPlayer => self.wide()?.key(0x32, 0, stop)?, // Alt-M, swap sides.
            Model::Quest => wide::quest::search(self.wide()?, stop)?,
            Model::Wappler => self.wide()?.text(b"w\r"),
            Model::World => wide::keyboard::world::white(self.wide()?, stop)?,
            Model::Chess88 => wide::chess88::white(self.wide()?),
            Model::EdChess202 | Model::EdChess230 | Model::EdChess3 => self.wide()?.text(b"p"),
            Model::ChessFiz14 | Model::ChessFiz16 => {
                wide::keyboard::chessfiz::command(self.wide()?, "sp", stop)?;
            }
            Model::MyChess => wide::mychess::white(self.wide()?),
            Model::Nova100 | Model::Nova111 | Model::Nova112 => {
                wide::keyboard::nova::white(self.wide()?, stop)?;
            }
            Model::Now => self.wide()?.text(b"s\r"),
            Model::Phil1360 | Model::Phil1420 | Model::Phil1502 => {
                self.wide()?.key(0x3e, 0, stop)?; // Menu 1, F4 selects White.
            }
            Model::YChess108 | Model::YChess109 | Model::YChess110 => {
                self.wide()?.key(0x19, b'p', stop)?;
            }
            Model::Power53 | Model::Power60 => {
                let game = wide::keyboard::power::profile(self.model).ok_or(Halt::Refused)?;
                game.search(self.wide()?, stop)?;
            }
            Model::KChess12 | Model::KChess15 | Model::KChess20 | Model::KChess22 => {
                wide::keyboard::kchess::search(self.wide()?, stop)?;
            }
            Model::Siberian106 | Model::Siberian201 | Model::Siberian215 => {
                wide::keyboard::siberian::search(self.wide()?, stop)?;
            }
            Model::Champion | Model::Complete => self.wide()?.alt_key(0x1f, stop)?,
            Model::Battle => wide::battle::sides(self.wide()?, stop)?,
            Model::Battle4000 => self.wide()?.alt_key(0x1f, stop)?,
            Model::Gambit => wide::expanded::gambit_white(self.wide()?, stop)?,
            Model::Chessmaster3000 => self.wide()?.alt_key(0x22, stop)?,
            Model::Chessmaster2000 => wide::chessmaster_sides(self.wide()?, stop)?,
            Model::Chessmaster => self.wide()?.control_key(0x22, stop)?,
            Model::Sargon3 => self.wide()?.text(&[0x13]), // Ctrl-S
            Model::Sargon4 => self.wide()?.control_text(b'C', stop)?,
            Model::Sargon5 => self.wide()?.control_key(0x2e, stop)?,
            model if wide::is_rebel(model) => self.wide()?.key(0x32, 0, stop)?,
            Model::Nimzo => wide::nimzo_go(self.wide()?, stop)?,
            Model::Zeus => {
                let pc = self.wide()?;
                pc.pointer(525, 380, true);
                pc.run(HZ / 4, None, stop)?;
                pc.pointer(525, 380, false);
            }
            Model::Comet => wide::command(self.wide()?, b"sp\r", stop)?,
            Model::Fritz | Model::Fritz3 | Model::Isi => self.wide()?.key(0x39, 32, stop)?,
            model if model.wide_hiarcs() => wide::swap(self.wide()?, model, stop)?,
            Model::Psion => self.pc()?.type_keys(b"c"),
            Model::Centaur => {
                self.pc()?.scan(0x3d); // F3, Force move
                self.pc()?.type_keys(b"f");
            }
            Model::Colossus => {
                // Ctrl-G (Go) swaps the players.
                self.pc()?
                    .keyboard_events(&[0x1d, 0x22, 0xa2, 0x9d], stop)?;
            }
            Model::Hiarcs => self.swap_hiarcs(stop)?,
            Model::Nero => self.pc()?.scan(0x3c), // F2
            Model::Rex => self.wide()?.key(0x19, 0, stop)?, // Alt-P
            Model::Zarkov => self.pc()?.scan(0x32), // Alt-M
            other => wide::keyboard::classic::driver(other)?.white(self.wide()?, stop)?,
        }
        Ok(())
    }

    fn diogenes_input(
        &mut self,
        position: &Chess,
        m: Move,
        keys: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.pc()?.type_keys(keys.as_bytes());
        self.reach(DIOGENES_MOVE, stop)?;
        if board_reply(position, |sq| self.piece(sq)) != Ok(m) {
            return Err(Halt::Refused);
        }
        Ok(())
    }

    fn enter_coordinates(&mut self, keys: &str) -> Result<(), Halt> {
        let pc = self.wide()?;
        pc.text(keys.as_bytes());
        pc.text(b"\r");
        Ok(())
    }

    fn click_move(
        &mut self,
        from: Square,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let model = self.model;
        for sq in [from, to] {
            wide::click(self.wide()?, model, sq, stop)?;
        }
        Ok(())
    }

    fn kallisto_input(&mut self, keys: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.wide()?.run(HZ * 2, None, stop)?;
        self.wide()?.text(keys.as_bytes());
        Ok(())
    }

    fn centaur_input(&mut self, keys: &str) -> Result<(), Halt> {
        self.pc()?.type_keys(keys.as_bytes());
        self.pc()?.type_keys(b"\r");
        Ok(())
    }

    fn mychess_input(
        &mut self,
        position: &Chess,
        m: Move,
        from: Square,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let input = castle_or_coordinates(m, &format!("{from}-{to}")).to_ascii_uppercase();
        wide::mychess::play(self.wide()?, position, &input, stop)
    }

    fn input(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let from = m.from().ok_or(Halt::Refused)?;
        let to = target(position, m);
        let keys = format!("{from}{to}");
        let model = self.model;
        match model {
            Model::Kallisto => self.kallisto_input(&keys, stop)?,
            Model::WChess
            | Model::YChess108
            | Model::YChess109
            | Model::YChess110
            | Model::Siberian106
            | Model::Siberian201
            | Model::Siberian215
            | Model::ChessPlayer
            | Model::Trainer
            | Model::Genius
            | Model::Genius2
            | Model::Genius3
            | Model::Genius4
            | Model::Genius5
            | Model::MChess4
            | Model::MChess6
            | Model::MChess7
            | Model::MChess8 => self.wide()?.text(keys.as_bytes()),
            Model::Socrates
            | Model::Chessmaster2000
            | Model::Champion
            | Model::Zeus
            | Model::MChess
            | Model::MChess5
            | Model::Phil1360
            | Model::Phil1420
            | Model::Phil1502
            | Model::Sargon3
            | Model::Sargon4 => self.enter_coordinates(&keys)?,
            Model::Battle => wide::battle::play(self.wide()?, from, to, stop)?,
            Model::Battle4000 => wide::expanded::battle_move(self.wide()?, from, to, stop)?,
            Model::Gambit => wide::expanded::gambit_move(self.wide()?, from, to, stop)?,
            Model::Complete => wide::complete::play(self.wide()?, position, m),
            Model::Chessmaster | Model::Chessmaster3000 | Model::Grandmaster | Model::Sargon5 => {
                wide::slow_keys(self.wide()?, &format!("{keys}\r"), model, stop)?;
            }
            model if wide::is_rebel(model) || model == Model::Gideon => {
                wide::slow_keys(self.wide()?, &keys, model, stop)?;
            }
            Model::Tiger => wide::tiger_move(self.wide()?, &keys, stop)?,
            Model::Nimzo => wide::command(self.wide()?, format!("{keys}\r").as_bytes(), stop)?,
            Model::TascBase => {
                wide::tasc_drag(self.wide()?, position.turn(), from, to, stop)?;
            }
            Model::Fritz | Model::Fritz3 | Model::Tal => self.click_move(from, to, stop)?,
            model if model.wide_hiarcs() || matches!(model, Model::Comet | Model::Isi) => {
                self.scan_move(from, to, stop)?;
            }
            Model::Centaur => self.centaur_input(&keys)?,
            Model::Nero | Model::Psion => self.cursor_move(from, to, stop)?,
            Model::Hiarcs | Model::Colossus => self.type_move(from, to, stop)?,
            Model::Diogenes => self.diogenes_input(position, m, &keys, stop)?,
            Model::Rex => wide::rex_move(self.wide()?, &keys, stop)?,
            Model::Wappler => wide::wappler::play(self.wide()?, &keys, m.is_promotion()),
            Model::World => {
                wide::keyboard::world::play(self.wide()?, position.turn(), from, to, stop)?;
            }
            Model::Now => wide::keyboard::now::play(self.wide()?, &keys, m.is_promotion()),
            Model::Chess88 => wide::chess88::play(self.wide()?, position, from, to, stop)?,
            Model::EdChess202 | Model::EdChess230 | Model::EdChess3 => {
                let input = castle_or_coordinates(m, &keys);
                wide::keyboard::edchess::play(self.wide()?, position, input);
            }
            Model::Nova100 | Model::Nova111 | Model::Nova112 => {
                wide::keyboard::nova::play(self.wide()?, from, to, stop)?;
            }
            Model::ChessFiz14 | Model::ChessFiz16 => {
                wide::keyboard::chessfiz::command(self.wide()?, &keys, stop)?;
            }
            Model::Power53 | Model::Power60 => {
                let game = wide::keyboard::power::profile(model).ok_or(Halt::Refused)?;
                game.play(self.wide()?, from, to, stop)?;
            }
            Model::MyChess => self.mychess_input(position, m, from, to, stop)?,
            Model::Quest => wide::quest::play(self.wide()?, &keys, stop)?,
            Model::KChess12 | Model::KChess15 | Model::KChess20 | Model::KChess22 => {
                wide::keyboard::kchess::play(self.wide()?, &keys, stop)?;
            }
            Model::Zarkov => self.zarkov_input(m, &keys, stop)?,
            other => {
                let game = wide::keyboard::classic::driver(other)?;
                game.play(self.wide()?, position, from, to, stop)?;
            }
        }
        Ok(())
    }
}

impl Hands for Machine {
    fn snapshot_limit(&self) -> Option<usize> {
        // Zeus rewrites up to two MiB of hash pages per search. Keep the
        // preceding reply, the player's input and the latest reply.
        Some(if self.model == Model::Zeus { 3 } else { 6 })
    }

    fn compact(&mut self) {
        match &mut self.state {
            State::On(pc) => pc.compact(),
            State::Wide(pc) => pc.compact(),
            State::Off(_) => {}
        }
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.start_search(stop)?;
        if let State::Wide(pc) = &mut self.state {
            pc.compact();
        }
        Ok(())
    }

    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|p| p != Role::Queen) {
            return Err(Halt::Refused);
        }
        self.input(position, m, stop)?;
        // The follower clones the input state before asking for a reply.
        // Share its pages instead of allocating another contiguous DOS heap.
        if let State::Wide(pc) = &mut self.state {
            pc.compact();
        }
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let m = if let State::Wide(pc) = &mut self.state {
            let reply = wide::reply(pc, self.model, position, (longest * HZ as f64) as u64, stop)?;
            pc.compact();
            reply
        } else if self.model == Model::Zarkov {
            self.zarkov_reply(position, longest, stop)?
        } else if matches!(self.model, Model::Centaur | Model::Hiarcs | Model::Psion) {
            self.polled_reply(position, longest, stop)?
        } else {
            let reply = match self.model {
                Model::Colossus => COLOSSUS_MOVE,
                Model::Nero => NERO_KEY,
                Model::Hiarcs => HIARCS_KEY,
                _ => DIOGENES_MOVE,
            };
            if !self
                .pc()?
                .run_until((longest * HZ as f64) as u64, Some(reply), stop)?
            {
                return Err(FollowError::Silent);
            }
            // Colossus keeps its own army at the top even when playing White.
            if self.model == Model::Colossus && position.turn() == Color::White {
                board_reply(position, |sq| {
                    let piece = self.piece(sq.flip_vertical())?;
                    Some(piece.role.of(!piece.color))
                })?
            } else {
                board_reply(position, |sq| self.piece(sq))?
            }
        };
        if self.model == Model::Colossus {
            self.reach(COLOSSUS_KEY, stop)?;
        }
        Ok(Shown {
            m,
            at: self.seconds(),
        })
    }
}
