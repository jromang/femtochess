//! Fidelity's chess computers on a 68000, 68020, 68030 or 68040, Dan and Kathe Spracklen's programs:
//! the Excel 68000 (1987) and its Mach II, Mach III and Mach IV upgrades, the Elite Avant
//! Garde 2265 (1989) and 2325 (1989, 1990, and Wilfried Bucke's V11 of 2001), and the Elite
//! Premiere (1992) with Richard Lang's Vancouver program. The hardware follows MAME's driver
//! (`src/mame/fidelity/eag68k.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! yoyo_chessboard):
//!
//! - the CPU at 12 to 72 MHz, the program's ROM at 0, RAM for the program and RAM for its hash
//!   table;
//!   the 2265 models V2, V3 and V4 have 128 KiB, 512 KiB and 1 MiB of hash RAM, respectively;
//!   the V6 has 512 KiB and the V7 and V9 have 1 MiB.
//! - an interrupt 600 times a second at level 2, a pulse of a few µs;
//! - a 74259 latch written a bit at a time: its low four bits drive a 74145 whose outputs 0 to
//!   7 select a line of the board (and of the LEDs and digits), 8 the keys, 9 the beeper;
//! - the Excel 68000: a pressure-sensory board read a file at a time, an LED on each square,
//!   four 7-segment digits, eight keys;
//! - the Elite Avant Garde: the magnet board of the Elite A/S read a rank at a time, an LED on
//!   each square and a row of eight more (the promotion's piece among them), eight digits, eleven
//!   keys, three of them read through the DSR line of an 8251 USART, and EEPROM for its
//!   settings. The V5 has a second 68000 that searches with the first, through two latches.
//!
//! The 68040 runs the V10's program on rc-m68k's integer unit: the program sets the transparent
//! translation registers (its caches) and uses neither the FPU nor the MMU's instructions. The
//! hash tables are shared by a machine's snapshots (`bus68k::Shared`): a takeback finds
//! the entries of the line taken back, as a real machine would.
//!
//! The ROMs are the user's own (`engines/retro/feagv7.zip`… on the card), never in this
//! repository.

mod dual;
#[cfg(feature = "m68k-jit")]
mod profile;
#[cfg(feature = "m68k-jit")]
pub(crate) use dual::Handoff;
pub use dual::install_v5_worker;
#[cfg(any(
    feature = "m68k-jit-check",
    all(feature = "m68k-jit", any(test, feature = "board-bench"))
))]
pub(crate) use profile::EAG_040;
#[cfg(feature = "m68k-jit")]
pub(crate) use profile::{STATUS_PORTS, V5};
use std::sync::Arc;
use std::time::Duration;

use m68k::{IackResponse, Processor, Size};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::bus68k::{self, Bus68k, Io68k, Matrix, Pins, Shared};
pub use crate::follow::Halt;

/// The hash table's largest size.
const HASH: usize = 0x10_0000;

#[cfg(all(test, feature = "m68k-jit"))]
#[test]
fn elite_2265_maps_only_the_installed_hash_ram() {
    for (model, archive, bytes) in [
        (Model::EagV2, "feagv4b", 128 * 1024),
        (Model::EagV3, "feagv4a", 512 * 1024),
        (Model::Eag2265B, "feagv4a", 1024 * 1024),
        (Model::Eag2265C, "feagv4b", 1024 * 1024),
    ] {
        assert_eq!(crate::rom::archive_set(model.set()), archive);
        assert_eq!(model.clock(), 16_000_000);
        let mut m = Machine::new(model, &vec![0; 0x2_0000]);
        let mut hash = m.hash.lock();
        let mut bus = m.mem.bus(&mut m.pins, &mut m.io, &mut hash);
        let base = 0x20_0000;
        let end = base + bytes;
        assert_eq!(bus.span(base).unwrap().0.len(), bytes as usize);
        let (last, wait) = bus.writable(end - 1).unwrap();
        assert_eq!((last.len(), wait), (1, 0));
        last[0] = 0xa5;
        assert_eq!(bus.span(end - 1).unwrap().0, &[0xa5]);
        assert!(bus.span(end).is_none());
        assert!(bus.writable(end).is_none());
    }
}

#[cfg(all(test, feature = "m68k-jit"))]
#[test]
fn elite_2325_uses_the_profile_clock_and_hash_ram() {
    for (model, archive, mhz, kib) in [
        (Model::EagV6, "feagv7b", 20, 512),
        (Model::EagV6Fast, "feagv7b", 25, 512),
        (Model::Eag2325C, "feagv7b", 20, 1024),
        (Model::Eag2325B, "feagv7a", 20, 1024),
        (Model::Eag2325BFast, "feagv7a", 28, 1024),
        (Model::Eag2325D, "feagv7c", 20, 1024),
        (Model::Eag2325DFast, "feagv7c", 28, 1024),
    ] {
        assert_eq!(crate::rom::archive_set(model.set()), archive);
        assert!(model.m68020());
        assert_eq!(model.clock(), bus68k::m68020_clock(mhz * 1_000_000));
        let mut m = Machine::new(model, &vec![0; 0x2_0000]);
        let mut hash = m.hash.lock();
        let mut bus = m.mem.bus(&mut m.pins, &mut m.io, &mut hash);
        let end = 0x20_0000 + kib * 1024;
        bus.writable(end - 1).expect("last hash byte").0[0] = 0xa5;
        assert_eq!(bus.span(end - 1).expect("hash RAM").0, &[0xa5]);
        assert!(bus.span(end).is_none());
        assert!(bus.writable(end).is_none());
    }
}

#[cfg(all(test, feature = "m68k-jit"))]
#[test]
fn elite_v9_runs_each_v7_program_on_a_68030() {
    for (base, fast, archive) in [
        (Model::EagV9, Model::EagV9Fast, "feagv7"),
        (Model::EagV9A, Model::EagV9AFast, "feagv7a"),
        (Model::EagV9B, Model::EagV9BFast, "feagv7b"),
        (Model::EagV9C, Model::EagV9CFast, "feagv7c"),
    ] {
        for (model, mhz) in [(base, 32), (fast, 40)] {
            assert_eq!(Model::of_set(model.set()), Some(model));
            assert_eq!(crate::rom::archive_set(model.set()), archive);
            assert!(
                matches!(model.cpu(), Processor::M68k(cpu) if cpu.model == m68k::Model::M68030)
            );
            assert_eq!(model.clock(), bus68k::m68020_clock(mhz * 1_000_000));
            let map = Map::of(model);
            assert_eq!((map.fast_base, map.fast_len), (0x80_0000, 0x8000));
            assert_eq!((map.hash_base, map.hash_len), (0x20_0000, 0x10_0000));
        }
    }
}

/// Machine profiles. The 2265 and 2325 revisions can share archives at different RAM sizes and clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Excel68k,
    Excel68kB,
    Excel68kC,
    MachII,
    MachIIB,
    MachIII,
    MachIIIB,
    MachIIIC,
    MachIV,
    MachIVB,
    EagV2,
    EagV3,
    Eag2265,
    Eag2265B,
    Eag2265C,
    /// The V5: two 68000s.
    EagV5,
    EagV6,
    EagV6Fast,
    Eag2325,
    Eag2325B,
    Eag2325C,
    Eag2325D,
    Eag2325BFast,
    Eag2325DFast,
    /// The V9 uses the four V7 programs on a 68030 at 32 or 40 MHz.
    EagV9,
    EagV9Fast,
    EagV9A,
    EagV9AFast,
    EagV9B,
    EagV9BFast,
    EagV9C,
    EagV9CFast,
    /// The V10: a 68040 at 25 MHz.
    EagV10,
    /// Wilfried Bucke's V11: a 68060 at 72 MHz (emulated as a 68040).
    EagV11,
    /// The Elite Premiere, its program switch on Vancouver (Richard Lang's program).
    Premiere,
}

/// The boards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The Excel 68000's: pressure sensors, I/O at `$100000` and `$140000`.
    Excel,
    /// The Elite Avant Garde's: magnets, I/O at `$300000` and `$400000`.
    Eag,
    /// The V10's and V11's: the same, at `$B00000` and `$C00000`.
    Eag040,
    /// The Elite Premiere's: the Elite Avant Garde's, its memory elsewhere.
    Premiere,
}

impl Model {
    pub const ALL: [Model; 35] = [
        Model::Excel68k,
        Model::Excel68kB,
        Model::Excel68kC,
        Model::MachII,
        Model::MachIIB,
        Model::MachIII,
        Model::MachIIIB,
        Model::MachIIIC,
        Model::MachIV,
        Model::MachIVB,
        Model::EagV2,
        Model::EagV3,
        Model::Eag2265,
        Model::Eag2265B,
        Model::Eag2265C,
        Model::EagV5,
        Model::EagV6,
        Model::EagV6Fast,
        Model::Eag2325BFast,
        Model::Eag2325DFast,
        Model::Eag2325,
        Model::Eag2325B,
        Model::Eag2325C,
        Model::Eag2325D,
        Model::EagV9,
        Model::EagV9Fast,
        Model::EagV9A,
        Model::EagV9AFast,
        Model::EagV9B,
        Model::EagV9BFast,
        Model::EagV9C,
        Model::EagV9CFast,
        Model::EagV10,
        Model::EagV11,
        Model::Premiere,
    ];

    /// Machine ID. Use [`crate::rom::archive_set`] for the archive on the card.
    pub fn set(self) -> &'static str {
        match self {
            Model::Excel68k => "fex68k",
            Model::Excel68kB => "fex68ka",
            Model::Excel68kC => "fex68kb",
            Model::MachII => "fex68km2",
            Model::MachIIB => "fex68km2a",
            Model::MachIII => "fex68km3",
            Model::MachIIIB => "fex68km3a",
            Model::MachIIIC => "fex68km3b",
            Model::MachIV => "fex68km4",
            Model::MachIVB => "fex68km4a",
            Model::EagV2 => "feagv2",
            Model::EagV3 => "feagv3",
            Model::Eag2265 => "feagv4",
            Model::Eag2265B => "feagv4a",
            Model::Eag2265C => "feagv4b",
            Model::EagV5 => "feagv5",
            Model::EagV6 => "feagv6",
            Model::EagV6Fast => "feagv6_oc",
            Model::Eag2325BFast => "feagv7a_oc",
            Model::Eag2325DFast => "feagv7c_oc",
            Model::Eag2325 => "feagv7",
            Model::Eag2325B => "feagv7a",
            Model::Eag2325C => "feagv7b",
            Model::Eag2325D => "feagv7c",
            Model::EagV9 => "feagv9",
            Model::EagV9Fast => "feagv9_oc",
            Model::EagV9A => "feagv9a",
            Model::EagV9AFast => "feagv9a_oc",
            Model::EagV9B => "feagv9b",
            Model::EagV9BFast => "feagv9b_oc",
            Model::EagV9C => "feagv9c",
            Model::EagV9CFast => "feagv9c_oc",
            Model::EagV10 => "feagv10",
            Model::EagV11 => "feagv11",
            Model::Premiere => "premiere",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Excel68k => "Excel 68000 1987",
            Model::Excel68kB => "Excel 68000 (2) 1987",
            Model::Excel68kC => "Excel 68000 (3) 1987",
            Model::MachII => "Excel Mach II 1988",
            Model::MachIIB => "Excel Mach II (2) 1988",
            Model::MachIII => "Excel Mach III 1988",
            Model::MachIIIB => "Excel Mach III (2) 1988",
            Model::MachIIIC => "Excel Mach III (3) 1988",
            Model::MachIV => "Excel Mach IV 1989",
            Model::MachIVB => "Excel Mach IV (2) 1989",
            Model::EagV2 => "Elite Avant Garde V2 1989",
            Model::EagV3 => "Elite Avant Garde V3 1989",
            Model::Eag2265 => "Elite Avant Garde 2265 1989",
            Model::Eag2265B => "Elite Avant Garde 2265 (2) 1989",
            Model::Eag2265C => "Elite Avant Garde 2265 (3) 1989",
            Model::EagV5 => "Elite Avant Garde V5 1989",
            Model::EagV6 => "Elite Avant Garde V6 20 MHz 1989",
            Model::EagV6Fast => "Elite Avant Garde V6 25 MHz 1989",
            Model::Eag2325BFast => "Elite Avant Garde V7 (2) 28 MHz 1989",
            Model::Eag2325DFast => "Elite Avant Garde V7 (4) 28 MHz 1989",
            Model::Eag2325 => "Elite Avant Garde 2325 1989",
            Model::Eag2325B => "Elite Avant Garde 2325 (2) 1989",
            Model::Eag2325C => "Elite Avant Garde 2325 (3) 1989",
            Model::Eag2325D => "Elite Avant Garde 2325 (4) 1989",
            Model::EagV9 => "Elite Avant Garde V9 (1) 32 MHz 1989",
            Model::EagV9Fast => "Elite Avant Garde V9 (1) 40 MHz 1989",
            Model::EagV9A => "Elite Avant Garde V9 (2) 32 MHz 1989",
            Model::EagV9AFast => "Elite Avant Garde V9 (2) 40 MHz 1989",
            Model::EagV9B => "Elite Avant Garde V9 (3) 32 MHz 1989",
            Model::EagV9BFast => "Elite Avant Garde V9 (3) 40 MHz 1989",
            Model::EagV9C => "Elite Avant Garde V9 (4) 32 MHz 1989",
            Model::EagV9CFast => "Elite Avant Garde V9 (4) 40 MHz 1989",
            Model::EagV10 => "Elite Avant Garde V10 1990",
            Model::EagV11 => "Elite Avant Garde V11 2001",
            Model::Premiere => "Elite Premiere 1992",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn kind(self) -> Kind {
        match self {
            Model::Excel68k
            | Model::Excel68kB
            | Model::Excel68kC
            | Model::MachII
            | Model::MachIIB
            | Model::MachIII
            | Model::MachIIIB
            | Model::MachIIIC
            | Model::MachIV
            | Model::MachIVB => Kind::Excel,
            Model::EagV10 | Model::EagV11 => Kind::Eag040,
            Model::Premiere => Kind::Premiere,
            _ => Kind::Eag,
        }
    }

    /// A 68020 (Mach IV, the 2325 of 1989).
    fn m68020(self) -> bool {
        matches!(
            self,
            Model::MachIV
                | Model::MachIVB
                | Model::EagV6
                | Model::EagV6Fast
                | Model::Eag2325BFast
                | Model::Eag2325DFast
                | Model::Eag2325
                | Model::Eag2325B
                | Model::Eag2325C
                | Model::Eag2325D
        )
    }

    /// The V9 retains the V7 memory map and uses the 68030 instruction set.
    fn v9_mhz(self) -> Option<u64> {
        match self {
            Self::EagV9 | Self::EagV9A | Self::EagV9B | Self::EagV9C => Some(32),
            Self::EagV9Fast | Self::EagV9AFast | Self::EagV9BFast | Self::EagV9CFast => Some(40),
            _ => None,
        }
    }

    /// The family engine counts the same clocks on a 68020 and a 68030.
    /// Keep the 68000's own clock and scale the 68020 and 68030 to
    /// account for the difference (7.35 clocks per instruction compared with 3.4).
    /// The 68040 (V10, 25 MHz) and the 68060 (V11, 72 MHz) 2.3 times a 68020 of their clock,
    /// as MAME's driver says they run (2.3 times its 68030 timing).
    pub fn clock(self) -> u64 {
        if let Some(mhz) = self.v9_mhz() {
            return bus68k::m68020_clock(mhz * 1_000_000);
        }
        match self {
            Model::Excel68k
            | Model::Excel68kB
            | Model::Excel68kC
            | Model::MachII
            | Model::MachIIB => 12_000_000,
            Model::EagV6Fast => bus68k::m68020_clock(25_000_000),
            Model::Eag2325BFast | Model::Eag2325DFast => bus68k::m68020_clock(28_000_000),
            _ if self.m68020() => bus68k::m68020_clock(20_000_000),
            Model::EagV10 => bus68k::m68020_clock(25_000_000 * 23 / 10),
            Model::EagV11 => bus68k::m68020_clock(72_000_000 * 23 / 10),
            _ => 16_000_000,
        }
    }

    /// The CPU.
    fn cpu(self) -> Processor {
        match self {
            Model::EagV10 | Model::EagV11 => bus68k::family(m68k::Model::M68040),
            _ if self.v9_mhz().is_some() => bus68k::family(m68k::Model::M68030),
            _ if self.m68020() => bus68k::family(m68k::Model::M68020),
            _ => Processor::new(m68k::Model::M68000),
        }
    }

    /// How long the interrupt pulse lasts, in nanoseconds.
    fn pulse_ns(self) -> u64 {
        match self.kind() {
            Kind::Excel if self.m68020() => 10_000,
            Kind::Excel => 1_525,
            Kind::Eag040 => 1_000,
            _ => 8_250,
        }
    }

    /// Where the hash table is, and its size: the RAM added for it (MAME's `hashtable` RAM);
    /// the Premiere's 256 KB, but for the 32 KB its program keeps its state in (`fast`, read
    /// first): Vancouver writes the rest evenly as it searches, or not after it starts.
    fn hash(self) -> (u32, u32) {
        match self {
            Model::MachII | Model::MachIIB => (0x20_0000, 0x2_0000),
            Model::MachIII | Model::MachIIIB | Model::MachIIIC => (0x20_0000, 0x1_0000),
            Model::MachIV | Model::MachIVB | Model::EagV3 | Model::EagV6 | Model::EagV6Fast => {
                (0x20_0000, 0x8_0000)
            }
            Model::EagV2 | Model::EagV5 => (0x20_0000, 0x2_0000),
            Model::EagV10 | Model::EagV11 => (0x28_0000, 0x10_0000),
            Model::Premiere => (0x10_0000, 0x4_0000),
            Model::Excel68k | Model::Excel68kB | Model::Excel68kC => (NONE, 0),
            _ => (0x20_0000, 0x10_0000),
        }
    }

    /// The 128 KB the CPU reads from 0, from the set's ROMs in order (`rom::load_set`): the
    /// even and odd bytes' ROMs (the V10's four, a byte of each long each), the Premiere's half
    /// that holds Vancouver; the V5's second CPU's 64 KB after them.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        match self {
            Model::EagV10 | Model::EagV11 => {
                let quarter = set.len() / 4;
                (0..quarter)
                    .flat_map(|i| [0, 1, 2, 3].map(|k| set[k * quarter + i]))
                    .collect()
            }
            Model::EagV5 => {
                let main = set.len().min(0x2_0000);
                let (even, odd) = set[..main].split_at(main / 2);
                let mut image = crate::mephisto68k::interleave(even, odd);
                let (even, odd) = set[main..].split_at((set.len() - main) / 2);
                image.extend(crate::mephisto68k::interleave(even, odd));
                image
            }
            Model::Premiere => {
                let (even, odd) = set.split_at(set.len() / 2);
                let mut image = crate::mephisto68k::interleave(even, odd);
                image.truncate(0x2_0000);
                image
            }
            _ => {
                let (even, odd) = set.split_at(set.len() / 2);
                crate::mephisto68k::interleave(even, odd)
            }
        }
    }
}

/// The keys, by what they do; each board has some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    NewGame,
    Clear,
    /// Move (Excel), RV (Elite Avant Garde): the machine plays the side to move.
    Move,
    /// Level, LV.
    Level,
    /// Options, Option.
    Option,
    /// Verify (Excel).
    Verify,
    /// Take Back, TB.
    TakeBack,
    /// Hint (Excel).
    Hint,
    /// ST (Elite Avant Garde).
    Step,
    /// TM (Elite Avant Garde).
    Time,
    /// PV (Elite Avant Garde).
    Pv,
    /// PB (Elite Avant Garde).
    Pb,
    /// DM (Elite Avant Garde).
    Dm,
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
}

impl Key {
    /// MAME's `IN.0` (0) or `IN.1` (1) port and bit, if the board has the key.
    fn port_bit(self, kind: Kind) -> Option<(usize, u8)> {
        if kind == Kind::Excel {
            return Some((
                0,
                match self {
                    Key::NewGame => 0x01,
                    Key::Verify | Key::King => 0x02,
                    Key::Option | Key::Queen => 0x04,
                    Key::Level | Key::Rook => 0x08,
                    Key::TakeBack | Key::Bishop => 0x10,
                    Key::Hint | Key::Knight => 0x20,
                    Key::Move | Key::Pawn => 0x40,
                    Key::Clear => 0x80,
                    _ => return None,
                },
            ));
        }
        Some(match self {
            Key::Move => (0, 0x01),
            Key::Option => (0, 0x02),
            Key::Level | Key::Pawn => (0, 0x04),
            Key::TakeBack | Key::Knight => (0, 0x08),
            Key::Step | Key::Bishop => (0, 0x10),
            Key::Time | Key::Rook => (0, 0x20),
            Key::Pv | Key::Queen => (0, 0x40),
            Key::Pb | Key::King => (0, 0x80),
            Key::Clear => (1, 0x01),
            Key::Dm => (1, 0x02),
            Key::NewGame => (1, 0x04),
            Key::Verify | Key::Hint => return None,
        })
    }
}

/// The addresses of a board's memories and I/O.
#[derive(Clone, Copy, Debug)]
struct Map {
    rom_end: u32,
    hash_base: u32,
    hash_len: u32,
    /// The program's 16 KB of RAM (Excel, Elite Avant Garde).
    ram_base: u32,
    ram_len: u32,
    /// 32 KB more (the 68020, 68030 and 68040 boards; the Premiere's program state).
    fast_base: u32,
    fast_len: u32,
    nvram_base: u32,
    nvram_len: u32,
    /// The battery-backed RAM's addresses: the Premiere's 32 KB bank, mirrored.
    nvram_mask: u32,
    /// The address lines: 24, 25 on the 68040's board.
    address_mask: u32,
    /// The digits and LEDs (writes), the board and keys (reads).
    io_base: u32,
    /// The 74259 latch.
    mux_base: u32,
    usart_base: u32,
    /// The V5's latches to its second CPU at `$500000`.
    v5: bool,
}

const NONE: u32 = u32::MAX;

impl Map {
    fn of(model: Model) -> Map {
        let (hash_base, hash_len) = model.hash();
        let mut map = Map {
            rom_end: 0x2_0000,
            hash_base,
            hash_len,
            ram_base: 0x10_4000,
            ram_len: 0x4000,
            fast_base: NONE,
            fast_len: 0,
            nvram_base: 0x60_4000,
            nvram_len: 0x4000,
            nvram_mask: 0x3fff,
            address_mask: 0xff_ffff,
            io_base: 0x30_0000,
            mux_base: 0x40_0000,
            usart_base: 0x70_0000,
            v5: model == Model::EagV5,
        };
        match model.kind() {
            Kind::Excel => {
                map.rom_end = 0x1_0000;
                map.ram_base = 0x4_4000;
                map.nvram_base = NONE;
                map.nvram_len = 0;
                map.io_base = 0x10_0000;
                map.mux_base = 0x14_0000;
                map.usart_base = NONE;
                if model.m68020() {
                    map.fast_base = 0x40_0000;
                    map.fast_len = 0x8000;
                }
            }
            Kind::Eag if model.m68020() || model.v9_mhz().is_some() => {
                map.fast_base = 0x80_0000;
                map.fast_len = 0x8000;
            }
            Kind::Eag => {}
            Kind::Eag040 => {
                map.ram_base = NONE;
                map.ram_len = 0;
                map.fast_base = 0x101_8000;
                map.fast_len = 0x8000;
                map.nvram_base = 0xe0_4000;
                map.address_mask = 0x1ff_ffff;
                map.io_base = 0xb0_0000;
                map.mux_base = 0xc0_0000;
                map.usart_base = 0xf0_0000;
            }
            Kind::Premiere => {
                map.ram_base = NONE;
                map.ram_len = 0;
                // Vancouver's state, in its 256 KB of RAM (the rest is `hash`).
                map.fast_base = 0x12_0000;
                map.fast_len = 0x8000;
                // 32 KB of the battery-backed RAM's 64 KB (the program's bank), twice.
                map.nvram_base = 0x60_0000;
                map.nvram_len = 0x1_0000;
                map.nvram_mask = 0x7fff;
            }
        }
        map
    }
}

/// The same two nine-bit latches in local memory and in the worker reply.
/// Each carries a byte followed by a full bit. A read clears only that bit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Link(u32);

impl Link {
    const TO_SUB: u32 = 0;
    const TO_MAIN: u32 = 9;
    const FULL: u32 = 1 << 8;
    const LATCH: u32 = 2 * Self::FULL - 1;
    const MASK: u32 = Self::LATCH | (Self::LATCH << Self::TO_MAIN);

    fn full(self, shift: u32) -> bool {
        self.0 & (Self::FULL << shift) != 0
    }

    /// The reader saw the old value. A simultaneous write wins and
    /// leaves the new byte waiting for the next slice.
    fn merged(self, main: &Port, sub: &Port) -> Self {
        if main.actions | sub.actions == 0 {
            return self;
        }
        let mut bits = self.0;
        for (shift, sender, receiver) in [(Self::TO_SUB, main, sub), (Self::TO_MAIN, sub, main)] {
            if sender.actions & Port::WRITE != 0 {
                let latch = (sender.actions >> 16) & Self::LATCH;
                bits = (bits & !(Self::LATCH << shift)) | (latch << shift);
            } else if receiver.actions & Port::READ != 0 {
                bits &= !(Self::FULL << shift);
            }
        }
        Self(bits)
    }
}

/// Keep pending accesses in the same bits as the worker request. Only
/// the last byte written in the slice is visible to the other CPU.
#[derive(Clone, Copy, Debug, Default)]
struct Port {
    view: Link,
    actions: u32,
}

impl Port {
    const WRITE: u32 = Link::FULL << 16;
    const READ: u32 = 1 << 25;
    const RESET: u32 = 1 << 26;
    const ACTIONS: u32 = (Link::LATCH << 16) | Self::READ | Self::RESET;

    fn write(&mut self, value: u8) {
        self.actions =
            (self.actions & (Self::READ | Self::RESET)) | Self::WRITE | (u32::from(value) << 16);
    }

    fn read(&mut self, shift: u32) -> u8 {
        self.actions |= Self::READ;
        self.view.0 &= !(Link::FULL << shift);
        (self.view.0 >> shift) as u8
    }
}

/// The V5's second CPU: a 68000 with its own ROM and RAM and a 1 kHz interrupt, held until
/// acknowledged. It runs a slice of [`LINK_SLICE`] cycles on its own, and meets the
/// first through [`Link`] between slices (on the board, each CPU on its own core).
#[derive(Clone)]
struct Sub {
    wait: Option<dual::Wait>,
    cpu: Processor,
    rom: Arc<[u8; 0x1_0000]>,
    ram: Box<[u8; 0x4000]>,
    /// Its interrupt at level 2, held until acknowledged.
    pins: Pins,
    port: Port,
    /// Held in reset until this cycle.
    reset_until: u64,
    /// The cycles it ran (both CPUs run at 16 MHz).
    cycles: u64,
    next_tick: u64,
}

/// The cycles the V5's two CPUs run on their own before they exchange their latches: 4 µs.
/// MAME syncs them every 4 cycles. While they search they exchange a byte every few hundred
/// cycles (the second asks the first for its hash table's entries): over 24 plies at 5 s a
/// move, 1.4% fewer at 64 than at 4 (14% fewer at 256), and the same moves at 4, 16, 64 and 256
/// (`tests/eag68k.rs` checks 16 against 64).
pub const LINK_SLICE: u32 = 64;

// Leave room for a 16-byte aligned window even when the allocator
// only guarantees byte alignment. A clone can have different padding.
pub(crate) struct FastRam(Box<[u8; 0x8000 + 15]>);

impl FastRam {
    pub(crate) fn new() -> Self {
        Self(bus68k::zeroed())
    }

    pub(crate) fn bytes(&mut self) -> &mut [u8] {
        let start = self.0.as_ptr().align_offset(16);
        &mut self.0[start..start + 0x8000]
    }
}

impl Clone for FastRam {
    fn clone(&self) -> Self {
        let mut copy = Self::new();
        let start = self.0.as_ptr().align_offset(16);
        copy.bytes().copy_from_slice(&self.0[start..start + 0x8000]);
        copy
    }
}

#[test]
fn cloned_fast_ram_preserves_the_aligned_guest_window() {
    let mut ram = FastRam::new();
    assert!(ram.bytes().as_ptr().addr().is_multiple_of(16));
    ram.bytes()[0] = 23;
    ram.bytes()[0x7fff] = 91;
    let mut snapshot = ram.clone();
    assert!(snapshot.bytes().as_ptr().addr().is_multiple_of(16));
    assert_eq!(snapshot.bytes(), ram.bytes());
    ram.bytes().fill(0);
    assert_eq!(snapshot.bytes()[0], 23);
    assert_eq!(snapshot.bytes()[0x7fff], 91);
}

/// The memories but the hash table.
#[derive(Clone)]
struct Memory {
    rom: Arc<[u8; 0x2_0000]>,
    /// The memories a model has: 16 KB for the program, 32 KB more, 16 KB of EEPROM (the
    /// Premiere's battery-backed bank: 32 KB).
    ram: Option<Box<[u8; 0x4000]>>,
    fast: Option<FastRam>,
    nvram: Option<Box<[u8; 0x8000]>>,
}

impl Memory {
    /// The CPU's bus: the ROM at 0; the fast RAM (where the 68020, 68030 and 68040 programs keep their
    /// stack and variables, the Premiere's state inside its hash table's addresses) and the
    /// program's RAM (the 68000's), read inline, the first of them there is; the hash table and
    /// the EEPROM; the I/O.
    fn bus<'a>(
        &'a mut self,
        pins: &'a mut Pins,
        io: &'a mut Io,
        hash: &'a mut [u8; HASH],
    ) -> Bus68k<'a> {
        let m = io.map;
        let rom = &self.rom[..m.rom_end as usize];
        let mut bus = Bus68k::new(m.address_mask, pins, io).rom(0, rom, 0);
        if let Some(fast) = &mut self.fast {
            bus = bus.ram(m.fast_base, &mut fast.bytes()[..m.fast_len as usize], 0);
        }
        if let Some(ram) = &mut self.ram {
            bus = bus.ram(m.ram_base, &mut ram[..m.ram_len as usize], 0);
        }
        #[cfg(feature = "m68k-jit")]
        if m.fast_base == NONE || m.fast_base == 0x12_0000 {
            crate::jit68k::Classic::attach(
                &mut bus,
                &self.rom,
                if m.v5 || m.rom_end == 0x1_0000 {
                    0
                } else {
                    0x3000
                },
            );
        }
        bus = bus.ram(m.hash_base, &mut hash[..m.hash_len as usize], 0);
        if let Some(nvram) = &mut self.nvram {
            let bank = (m.nvram_mask + 1) as usize;
            bus = bus.mirror(m.nvram_base, m.nvram_len, &mut nvram[..bank]);
        }
        bus
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    kind: Kind,
    map: Map,
    /// The 74259 latch.
    select: u8,
    /// The digits' segments and the LEDs, as written a bit at a time.
    seg: u8,
    leds: u8,
    /// Keys held down: `IN.0` and `IN.1`.
    keys: [u8; 2],
    /// The magnets: occupied squares.
    occupied: Bitboard,
    /// The pressure sensors: the square pressed now.
    pressed: Option<Square>,
    matrix: Matrix,
    /// The periodic interrupt's pulse.
    irq: bool,
    /// The cycle the slice started at, and the cycles run in it.
    base: u64,
    elapsed: u32,
    /// The V5's: its side of the link to the sub CPU.
    port: Port,
}

impl Io {
    fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }

    /// The interrupt level on the CPU's pins: IPL1 from the timer, IPL0 from the V5's latch.
    fn ipl(&self) -> u8 {
        u8::from(self.irq) << 1 | u8::from(self.port.view.full(Link::TO_MAIN))
    }

    /// The 74145's output: a line of the board (0 to 7), the keys (8), the beeper (9).
    fn line(&self) -> u8 {
        self.select & 0x0f
    }

    /// The display's rows lit now (one bit), its LEDs and segments: MAME's `update_display`.
    fn settle(&mut self) {
        let line = self.line();
        let rows = if line < 9 { 1u16 << line } else { 0 };
        let seg = self.seg;
        let segments = (seg & 1) << 7
            | (seg >> 1 & 1) << 6
            | (seg >> 3 & 1) << 5
            | (seg >> 2 & 1) << 4
            | (seg >> 7 & 1) << 3
            | (seg >> 5 & 1) << 2
            | (seg >> 6 & 1) << 1
            | (seg >> 4 & 1);
        let now = self.now();
        self.matrix.settle(now, rows, self.leds, segments & 0x7f);
    }

    /// The board's sensors on the selected line, a set bit for a piece: a rank of the Elite
    /// Avant Garde (file a in bit 0), a file of the Excel (rank 1 in bit 7).
    fn sensors(&self, line: u8) -> u8 {
        if self.kind == Kind::Excel {
            self.pressed.map_or(0, |square| {
                if u32::from(square.file()) == u32::from(line) {
                    0x80 >> u32::from(square.rank())
                } else {
                    0
                }
            })
        } else {
            (self.occupied.0 >> (8 * u32::from(line))) as u8
        }
    }

    /// The board or the keys at `offset`, in bit 7, low when set.
    fn input(&self, offset: u32) -> u8 {
        let data = match self.line() {
            line @ 0..8 => self.sensors(line),
            8 => self.keys[0],
            _ => 0,
        };
        (!data << offset) & 0x80
    }

    /// The 8251's status: ready to send, and DSR set by the `IN.1` key of the selected line.
    fn usart_status(&self) -> u8 {
        let line = self.line();
        let dsr = line < 8 && self.keys[1] & (1 << line) != 0;
        0x05 | if dsr { 0x80 } else { 0 }
    }

    fn read_io(&mut self, a: u32) -> u8 {
        let m = self.map;
        if self.kind == Kind::Excel {
            if (0x10_0000..0x14_0000).contains(&a) && a & 1 != 0 {
                return self.input(a >> 1 & 7);
            }
            return 0;
        }
        if a & !0x1f == m.io_base {
            return if a & 1 != 0 {
                self.input(a >> 1 & 7)
            } else {
                0
            };
        }
        if a == m.usart_base + 3 {
            return self.usart_status();
        }
        if self.kind != Kind::Premiere && a & !0x7fff == m.mux_base && a & 1 == 0 {
            // No module in the slot.
            return 0xff;
        }
        let port = &mut self.port;
        match a {
            _ if !m.v5 => 0,
            0x50_0000 => port.read(Link::TO_MAIN),
            // Bit 1: its own latch read; bit 0: the sub CPU's written.
            0x50_0002 => port.main_status(),
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, value: u8) {
        let m = self.map;
        let bit = value & 1;
        let offset = a >> 1 & 7;
        let (digits, mux) = if self.kind == Kind::Excel {
            (a < 0x1_0000, (0x14_0000..0x18_0000).contains(&a))
        } else {
            (a & !0x1f == m.io_base, a & !0xf == m.mux_base)
        };
        if digits {
            self.settle();
            let mask = 1 << offset;
            if a & 1 == 0 {
                self.seg = self.seg & !mask | bit << offset;
            } else {
                self.leds = self.leds & !mask | bit << offset;
            }
        } else if mux && a & 1 != 0 {
            self.settle();
            self.select = self.select & !(1 << offset) | bit << offset;
        } else if a == 0x50_0000 && self.map.v5 {
            self.port.write(value);
        } else if a == 0x50_0002 && self.map.v5 {
            self.port.actions |= Port::RESET;
        }
    }
}

impl Io68k for Io {
    #[cfg(feature = "m68k-jit")]
    fn display_ports(&self) -> Option<(u32, u32)> {
        (self.kind == Kind::Eag040 || (self.kind == Kind::Eag && self.map.fast_base == NONE))
            .then_some((self.map.io_base, self.map.mux_base))
    }

    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::jit68k::JitProfile> {
        Some(if self.kind == Kind::Eag040 {
            &profile::EAG_040
        } else {
            &crate::jit68k::FAST_RAM
        })
    }

    #[cfg(feature = "m68k-jit")]
    fn link_status(&self) -> bus68k::LinkStatus {
        if self.map.v5 {
            bus68k::LinkStatus::new(0x50_0002, self.port.main_status())
        } else {
            bus68k::LinkStatus::ABSENT
        }
    }

    fn read(&mut self, pins: &mut Pins, a: u32, size: Size) -> u32 {
        self.elapsed = pins.elapsed;
        let mut value = 0;
        for k in 0..size.bytes() {
            value = value << 8 | u32::from(self.read_io(a.wrapping_add(k)));
        }
        // A read of the V5's latch from the second CPU drops IPL0.
        pins.ipl = self.ipl();
        value
    }

    fn write(&mut self, pins: &mut Pins, a: u32, size: Size, value: u32) {
        self.elapsed = pins.elapsed;
        let n = size.bytes();
        for k in 0..n {
            self.write_io(a.wrapping_add(k), (value >> (8 * (n - 1 - k))) as u8);
        }
        pins.ipl = self.ipl();
    }
}

/// A machine of the driver, its time counted in its CPU's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    mem: Memory,
    pins: Pins,
    io: Io,
    hash: Shared<HASH>,
    /// The V5's second CPU, the link between them as of the last slice, and the slice.
    sub: Option<Box<Sub>>,
    link: Link,
    link_slice: u32,
    cycles: u64,
    ticks: u64,
    next_tick: u64,
    irq_until: u64,
    pressed_until: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// How long a pressed square of the Excel reads pressed: 200 ms (MAME's sensor board delay).
const PRESSED_MS: u64 = 200;
/// An LED off for longer than this has gone off: longer than the program's scan of its lines.
const GAP_MS: u64 = 50;

impl Machine {
    /// The machine switched on, its pieces in the starting position (`image`: the CPU's
    /// memory from 0, [`Model::image`]).
    pub fn new(model: Model, image: &[u8]) -> Machine {
        let kind = model.kind();
        let map = Map::of(model);
        let mut mem = Memory {
            rom: bus68k::rom(image, 0),
            ram: (map.ram_len > 0).then(bus68k::zeroed),
            fast: (map.fast_len > 0).then(FastRam::new),
            nvram: (map.nvram_len > 0).then(|| bus68k::filled(0xff)),
        };
        let mut pins = Pins::default();
        let mut io = Io {
            kind,
            map,
            select: 0,
            seg: 0,
            leds: 0,
            keys: [0; 2],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: None,
            matrix: Matrix::new(model.clock() * GAP_MS / 1000),
            irq: false,
            base: 0,
            elapsed: 0,
            port: Port::default(),
        };
        let hash = Shared::new();
        let mut cpu = model.cpu();
        cpu.reset(&mut mem.bus(&mut pins, &mut io, &mut hash.lock()));
        let sub = (model == Model::EagV5).then(|| Box::new(Sub::new(image)));
        Machine {
            model,
            cpu,
            mem,
            pins,
            io,
            hash,
            sub,
            link: Link::default(),
            link_slice: LINK_SLICE,
            cycles: 0,
            ticks: 0,
            next_tick: model.clock() / 600,
            irq_until: 0,
            pressed_until: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.sub.is_some() && self.link_slice <= 4096 && seconds >= 0.005 {
            return self.run_pair(seconds, stop);
        }
        self.run_slices(seconds, stop, None)
    }

    fn run_slices(
        &mut self,
        seconds: f64,
        stop: &dyn Fn() -> bool,
        worker: Option<&dual::Exchange>,
    ) -> Result<(), Halt> {
        let clock = self.model.clock();
        let end = self.cycles + (seconds * clock as f64) as u64;
        let pulse = clock * self.model.pulse_ns() / 1_000_000_000;
        let shared = self.hash.clone();
        let mut hash = shared.lock();
        // A V5 slice lasts just 64 clocks. Keep both memory maps borrowed
        // through all the rendezvous in this run.
        let mut bus = self.mem.bus(&mut self.pins, &mut self.io, &mut hash);
        let mut cpu = bus68k::Slices::new(&mut self.cpu, &bus);
        let mut other = self.sub.as_deref_mut().map(Sub::runner);
        let mut cursor = dual::Cursor::default();
        let limit = if other.is_some() || worker.is_some() {
            u64::from(self.link_slice)
        } else {
            u64::MAX
        };
        let mut io = bus.device::<Io>();
        while self.cycles < end {
            let now = self.cycles;
            if now >= self.next_tick {
                io.irq = true;
                self.irq_until = self.next_tick + pulse;
                self.ticks += 1;
                self.next_tick = (self.ticks + 1) * clock / 600;
            }
            if io.irq && now >= self.irq_until {
                io.irq = false;
            }
            if io.pressed.is_some() && now >= self.pressed_until {
                io.pressed = None;
            }
            let mut deadline = end.min(self.next_tick);
            if io.irq {
                deadline = deadline.min(self.irq_until);
            }
            if io.pressed.is_some() {
                deadline = deadline.min(self.pressed_until);
            }
            // Timer and keyboard deadlines stay fixed across latch changes.
            // Recompute only IPL and the remaining clocks at each handoff.
            loop {
                let now = self.cycles;
                let slice = (deadline - now).min(limit).max(1) as u32;
                io.base = now;
                bus.pins.ipl = io.ipl();
                let used = if let Some(w) = worker {
                    cursor.start(w, slice);
                    #[cfg(feature = "m68k-jit")]
                    let chain = if self.link_slice == LINK_SLICE && bus.pins.ipl == 0 {
                        cursor.run_primary(w, &mut cpu, &mut bus, self.link, deadline - now)
                    } else {
                        None
                    };
                    #[cfg(not(feature = "m68k-jit"))]
                    let chain: Option<(u32, u32)> = None;
                    if let Some((through, last)) = chain {
                        self.cycles += u64::from(through);
                        last
                    } else {
                        cpu.run(&mut bus, slice)
                    }
                } else {
                    cpu.run(&mut bus, slice)
                };
                io = bus.device::<Io>();
                let port = &mut io.port;
                self.cycles += u64::from(used);
                let halted = cpu.halted();
                let stopped = !halted && stop();
                if let Some(w) = worker {
                    // An instruction may overshoot its slice. Only promise a
                    // full next slice after measuring the actual end and
                    // checking all input, IRQ and cancellation boundaries.
                    let drain = self.cycles >= end || halted || stopped;
                    let next = !drain
                        && self.link_slice == LINK_SLICE
                        && deadline.saturating_sub(self.cycles) >= u64::from(LINK_SLICE);
                    self.link = cursor.finish(w, used, port, drain, next);
                    *port = Port {
                        view: self.link,
                        ..Port::default()
                    };
                } else if let Some(sub) = &mut other {
                    // The second CPU's slice, on its own; then the two meet.
                    sub.run_to(self.cycles);
                    if port.actions & Port::RESET != 0 {
                        // A 555 holds its reset 52 ms.
                        *sub.reset_until = self.cycles + clock * 52 / 1000;
                    }
                    let other_port = sub.port();
                    self.link = self.link.merged(port, other_port);
                    *port = Port {
                        view: self.link,
                        ..Port::default()
                    };
                    *other_port = *port;
                }
                if halted {
                    return Err(Halt::Crashed);
                }
                if stopped {
                    return Err(Halt::Stopped);
                }
                if self.cycles >= deadline {
                    break;
                }
            }
        }
        Ok(())
    }

    /// The cycles the V5's two CPUs run on their own between two meetings ([`LINK_SLICE`]
    /// unless changed here).
    pub fn set_link_slice(&mut self, cycles: u32) {
        self.link_slice = cycles.max(1);
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((port, bit)) = key.port_bit(self.io.kind) else {
            return self.run(seconds, stop);
        };
        self.io.keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (the Elite Avant
    /// Garde's magnets).
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// Presses a piece down on `square` (the Excel's sensors), then waits for the rest of
    /// `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.io.kind == Kind::Excel {
            self.io.pressed = Some(square);
            self.pressed_until = self.cycles + self.model.clock() * PRESSED_MS / 1000;
            return self.run(seconds, stop);
        }
        // A magnet's sensor forced the other way for a moment.
        let occupied = self.io.occupied.contains(square);
        self.io.occupied.set(square, !occupied);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.io.occupied.set(square, occupied);
        self.run(seconds / 3.0, stop)
    }

    /// The LEDs and digits since the last look.
    pub fn leds(&mut self) -> Leds {
        self.io.base = self.cycles;
        self.io.elapsed = 0;
        self.io.settle();
        Leds {
            kind: self.io.kind,
            look: self.io.matrix.look(self.cycles),
            digits: self.io.matrix.digits,
        }
    }
}

impl Sub {
    fn new(image: &[u8]) -> Sub {
        let rom = bus68k::rom(image.get(0x2_0000..).unwrap_or(&[]), 0);
        let mut sub = Sub {
            wait: dual::Wait::decode(&rom[..]),
            cpu: Processor::new(m68k::Model::M68000),
            rom,
            ram: bus68k::zeroed(),
            pins: Pins::default(),
            port: Port::default(),
            reset_until: 0,
            cycles: 0,
            next_tick: 0x4000,
        };
        sub.reset();
        sub
    }

    /// Its bus: the ROM at 0, the RAM at `$44000`, the latches.
    fn bus<'a>(
        rom: &'a Arc<[u8; 0x1_0000]>,
        ram: &'a mut [u8; 0x4000],
        pins: &'a mut Pins,
        port: &'a mut Port,
    ) -> Bus68k<'a> {
        let bus =
            Bus68k::new(0xff_ffff, pins, port)
                .rom(0, &rom[..], 0)
                .ram(0x4_4000, &mut ram[..], 0);
        #[cfg(feature = "m68k-jit")]
        let bus = {
            let mut bus = bus;
            crate::jit68k::Classic::attach(&mut bus, rom, 0);
            bus
        };
        bus
    }

    fn reset(&mut self) {
        let bus = &mut Sub::bus(&self.rom, &mut self.ram, &mut self.pins, &mut self.port);
        self.cpu.reset(bus);
    }

    fn runner(&mut self) -> SubRun<'_> {
        let bus = Sub::bus(&self.rom, &mut self.ram, &mut self.pins, &mut self.port);
        SubRun {
            wait: self.wait,
            cpu: bus68k::Slices::new(&mut self.cpu, &bus),
            bus,
            cycles: &mut self.cycles,
            next_tick: &mut self.next_tick,
            reset_until: &mut self.reset_until,
        }
    }
}

struct SubRun<'a> {
    wait: Option<dual::Wait>,
    bus: Bus68k<'a>,
    cpu: bus68k::Slices<'a>,
    cycles: &'a mut u64,
    next_tick: &'a mut u64,
    reset_until: &'a mut u64,
}

impl SubRun<'_> {
    fn port(&mut self) -> &mut Port {
        self.bus.device()
    }

    /// Runs the CPU up to `cycles`, on its own: what it does to the link stays in its port.
    fn run_to(&mut self, cycles: u64) {
        while *self.cycles < cycles {
            if *self.cycles < *self.reset_until {
                *self.cycles = (*self.reset_until).min(cycles);
                if *self.cycles == *self.reset_until {
                    self.cpu.reset(&mut self.bus);
                }
                continue;
            }
            if *self.cycles >= *self.next_tick {
                // Its timer ran through its reset too.
                self.bus.pins.ipl = 2;
                while *self.next_tick <= *self.cycles {
                    *self.next_tick += 0x4000;
                }
            }
            let slice = (cycles.min(*self.next_tick) - *self.cycles).max(1) as u32;
            *self.cycles += u64::from(self.cpu.run(&mut self.bus, slice));
        }
    }
}

/// The V5's second CPU's I/O: its side of the latches.
impl Port {
    fn main_status(&self) -> u8 {
        let waits = self.view.full(Link::TO_SUB) || self.actions & Self::WRITE != 0;
        u8::from(!waits) << 1 | u8::from(self.view.full(Link::TO_MAIN))
    }
    fn status(&self) -> u8 {
        let waits = self.view.full(Link::TO_MAIN) || self.actions & Self::WRITE != 0;
        u8::from(!waits) << 1 | u8::from(self.view.full(Link::TO_SUB))
    }
}
impl Io68k for Port {
    #[cfg(feature = "m68k-jit")]
    fn link_status(&self) -> bus68k::LinkStatus {
        bus68k::LinkStatus::new(0x14_0000, self.status())
    }
    fn read(&mut self, _pins: &mut Pins, a: u32, size: Size) -> u32 {
        let mut value = 0;
        for k in 0..size.bytes() {
            let byte = match a + k {
                // Bit 1: its own latch read; bit 0: the main CPU's written.
                0x14_0000 => self.status(),
                0x14_0001 => Port::read(self, Link::TO_SUB),
                _ => 0,
            };
            value = value << 8 | u32::from(byte);
        }
        value
    }

    fn write(&mut self, _pins: &mut Pins, a: u32, size: Size, value: u32) {
        let n = size.bytes();
        for k in 0..n {
            if (a + k) < 0x1_0000 && (a + k) & 1 != 0 {
                Port::write(self, (value >> (8 * (n - 1 - k))) as u8);
            }
        }
    }

    fn iack(&mut self, pins: &mut Pins, _level: u8) -> IackResponse {
        pins.ipl = 0;
        IackResponse::Autovector
    }
}

/// The LEDs and digits over a look.
#[derive(Clone, Debug)]
pub struct Leds {
    kind: Kind,
    look: bus68k::Look,
    /// The segments each line showed last.
    digits: [u8; 16],
}

impl Leds {
    /// The share of the look the LED of `line` and `bit` (of the LED byte) was on.
    pub fn duty(&self, line: usize, bit: usize) -> f32 {
        self.look.duty[(line * 8 + bit) & 127]
    }

    /// The LED of `line` and `bit` was on all through the look.
    pub fn steady(&self, line: usize, bit: usize) -> bool {
        self.look.steady[(line * 8 + bit) & 127]
    }

    /// The square of `line` and `bit`: the Excel's lines are its files, rank 1 the LED byte's
    /// bit 0; the Elite Avant Garde's are its ranks, file a bit 7.
    fn square(&self, line: usize, bit: usize) -> Square {
        let (file, rank) = if self.kind == Kind::Excel {
            (line, bit)
        } else {
            (7 - bit, line)
        };
        Square::from_coords(File::new(file as u32), Rank::new(rank as u32))
    }

    /// The squares lit all through the look.
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for line in 0..8 {
            for bit in 0..8 {
                if self.steady(line, bit) {
                    lit.add(self.square(line, bit));
                }
            }
        }
        lit
    }

    /// The piece the Elite Avant Garde's row of LEDs beside the board shows (the piece moved,
    /// a promotion's).
    pub fn piece(&self) -> Option<Role> {
        [
            (3, Role::Queen),
            (4, Role::Rook),
            (5, Role::Bishop),
            (6, Role::Knight),
            (7, Role::Pawn),
            (2, Role::King),
        ]
        .into_iter()
        .find(|&(bit, _)| self.steady(8, bit))
        .map(|(_, role)| role)
    }

    /// The segments of digit `line` (bit 0 the top segment).
    pub fn digit(&self, line: usize) -> u8 {
        self.digits[line & 15]
    }

    /// The displays' digits, left to right: the Excel's one, the Elite Avant Garde's two.
    pub fn panels(&self) -> Vec<[u8; 4]> {
        let d = |lines: [usize; 4]| lines.map(|line| self.digit(line));
        if self.kind == Kind::Excel {
            vec![d([6, 4, 2, 0])]
        } else {
            vec![d([1, 0, 2, 3]), d([6, 5, 7, 8])]
        }
    }

    /// The digits announce a mate found or a draw, and wait for Clear (Ronco's interfaces):
    /// `?M?x` (a mate in x), `dr?3` (a threefold repetition), `dr50` (the fifty-move rule).
    /// The Premiere's ` MAt` is not one: its move mates, and shows on the board.
    fn announcement(&self) -> bool {
        let d = |line: usize| self.digit(line);
        let panel = |a: usize, b: usize, c: usize, e: usize| {
            (d(b) == 0x37 && d(e) != 0 && !(d(c) == 0x77 && d(e) == 0x78))
                || (d(a) == 0x5e && d(b) == 0x50 && d(e) == 0x4f)
                || (d(a) == 0x5e && d(b) == 0x50 && d(c) == 0x6d && d(e) == 0x3f)
        };
        if self.kind == Kind::Excel {
            // Left to right: lines 6, 4, 2, 0.
            panel(6, 4, 2, 0)
        } else {
            // Two panels: lines 1, 0, 2, 3 and 6, 5, 7, 8.
            panel(1, 0, 2, 3) || panel(6, 5, 7, 8)
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::pressure::{self, PressureBoard};
use crate::sensors::{self, SensorBoard};

/// How long a finger stays on a key or a square while a level is set.
const TYPING: f64 = 0.5;
/// How long a look at the LEDs lasts.
const LOOK: f64 = 0.25;

impl Model {
    /// The level the machine starts at: a square pressed after Level (Ronco's interfaces).
    fn first_level(self) -> &'static str {
        if self == Model::Premiere { "a2" } else { "a1" }
    }

    /// The Mach IV tests its RAM at power-on until Clear is held (Ronco's interface).
    fn held_clear(self) -> bool {
        matches!(self, Model::MachIV | Model::MachIVB)
    }
}

/// A level: the square pressed after Level (`a1` to `h8`).
fn level_square(level: &str) -> Option<Square> {
    level.trim().parse().ok()
}

impl Machine {
    /// Sets the level: Level, the level's square, Clear (Ronco's interfaces).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        let excel = self.io.kind == Kind::Excel;
        let finger = if excel { 1.0 } else { TYPING };
        self.press(Key::Level, finger, stop)?;
        if excel {
            self.run(TYPING, stop)?;
        }
        self.press_square(square, finger, stop)?;
        if excel {
            self.run(TYPING, stop)?;
        }
        self.press(Key::Clear, finger, stop)
    }

    /// The piece a key tells, as the shared moves name it (the Mephistos' keys).
    fn piece_key(key: MephistoKey) -> Option<Key> {
        match key {
            MephistoKey::F6 => Some(Key::Queen),
            MephistoKey::E5 => Some(Key::Rook),
            MephistoKey::D4 => Some(Key::Bishop),
            MephistoKey::C3 => Some(Key::Knight),
            _ => None,
        }
    }

    /// Clears an announcement the digits show (Ronco's interfaces).
    fn clear_announcement(&mut self, leds: &Leds, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if leds.announcement() {
            self.press(Key::Clear, 1.0, stop)?;
        }
        Ok(())
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// CL, and the piece keys of a promotion; ENT is not needed.
    fn press(
        &mut self,
        key: MephistoKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let key = match key {
            MephistoKey::Cl => Some(Key::Clear),
            other => Machine::piece_key(other),
        };
        match key {
            Some(key) => Machine::press(self, key, seconds, stop),
            None => Machine::run(self, seconds, stop),
        }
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

    fn display_text(&self) -> String {
        String::new()
    }

    fn display(&self) -> [u8; 4] {
        [0; 4]
    }

    fn promotion_key(&self, role: Role) -> MephistoKey {
        match role {
            Role::Rook => MephistoKey::E5,
            Role::Bishop => MephistoKey::D4,
            Role::Knight => MephistoKey::C3,
            _ => MephistoKey::F6,
        }
    }

    fn promotion_pages(&self) -> Option<(&'static [MephistoKey], MephistoKey, MephistoKey)> {
        None
    }

    /// Two squares lit: a piece of the side to move and where it goes; the piece LEDs beside
    /// the board show a promotion's piece. An announcement is cleared first.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds();
        if leds.announcement() {
            self.clear_announcement(&leds, &|| false).ok()?;
            return None;
        }
        let lit = leds.squares();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        let promotion = leds.piece().filter(|&role| role != Role::Pawn);
        move_from_to(position, from, to, promotion)
    }

    /// The piece LEDs, once the pawn is on its square.
    fn promotion_after(
        &mut self,
        _to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        for _ in 0..5 {
            self.leds();
            Machine::run(self, LOOK, stop)?;
            let piece = self.leds().piece().filter(|&role| role != Role::Pawn);
            if piece.is_some() {
                return Ok(piece);
            }
        }
        Ok(None)
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        Machine::press(self, key, 1.0, stop)
    }

    /// The one square lit all through the look (an LED that flashes on the first rank is an
    /// announcement, not a move).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().squares().single_square(), None)
    }

    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let leds = self.leds();
        self.clear_announcement(&leds, stop)
    }

    /// Verify, then the piece keys until the square's LED lights for one (Ronco's interface),
    /// then Clear.
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Machine::press(self, Key::Verify, TYPING, stop)?;
        let mut found = None;
        for (key, role) in [
            (Key::Queen, Role::Queen),
            (Key::Knight, Role::Knight),
            (Key::Bishop, Role::Bishop),
            (Key::Rook, Role::Rook),
        ] {
            self.leds();
            Machine::press(self, key, TYPING, stop)?;
            Machine::run(self, LOOK, stop)?;
            let leds = self.leds();
            let lit = (0..8).any(|line| {
                (0..8).any(|bit| leds.duty(line, bit) > 0.02 && leds.square(line, bit) == to)
            });
            if lit {
                found = Some(role);
                break;
            }
        }
        Machine::press(self, Key::Clear, TYPING, stop)?;
        Ok(found)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }
}

impl Hands for Machine {
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    fn isolate_search(&mut self) {
        self.hash.isolate();
    }

    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.io.kind == Kind::Excel {
            pressure::play(self, position, m, stop)
        } else {
            sensors::play(self, position, m, stop)
        }
    }

    /// Move (RV on the Elite Avant Garde).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Key::Move, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.io.kind == Kind::Excel {
            pressure::answer(self, position, longest, stop)
        } else {
            sensors::answer(self, position, longest, stop)
        }
    }
}

/// The machine switched on, its game new, and at `level` (Ronco's interfaces): the Excel as it
/// starts (the Mach IV once Clear is held), the Elite Avant Garde after New Game.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    if m.model.held_clear() {
        m.run(0.5, stop)?;
        m.press(Key::Clear, 2.0, stop)?;
        m.run(0.5, stop)?;
    } else if m.io.kind == Kind::Excel {
        m.run(1.0, stop)?;
    } else {
        m.run(1.0, stop)?;
        m.press(Key::NewGame, 1.0, stop)?;
        m.run(3.0, stop)?;
    }
    if level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A machine of the driver playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Fidelity68k {
    model: Model,
    fresh: Machine,
    /// The square pressed after Level (`a1`…).
    level: String,
    follower: Follower<Machine>,
}

impl Fidelity68k {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into its memory by
    /// [`Model::image`]), at `level`: the square pressed after Level (`a1` to `h8`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Fidelity68k {
        let level = match level_square(level) {
            Some(_) => level.trim().to_ascii_lowercase(),
            None => model.first_level().to_string(),
        };
        Fidelity68k {
            model,
            fresh: Machine::new(model, &model.image(set)),
            level,
            follower: Follower::default(),
        }
    }

    /// The cycles the V5's two CPUs run on their own between two meetings ([`LINK_SLICE`]).
    pub fn set_link_slice(&mut self, cycles: u32) {
        self.fresh.set_link_slice(cycles);
        self.follower.clear();
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }

    /// [`Self::find`], the machine given up if it shows no move within `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Fidelity68k {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Level, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim().to_ascii_lowercase();
        if name.eq_ignore_ascii_case("level")
            && level_square(&value).is_some()
            && value != self.level
        {
            self.level = value;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let longest = crate::follow::longest(limits, position);
        let best = self.find_within(position, history, longest, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
