//! The models of the family, what each has, and its keys.

use super::NONE;
use crate::cpu::bus68k;
use m68k::Processor;

models! {
    /// Machine profiles. The 2265 and 2325 revisions can share archives at different RAM sizes and clocks.
    pub enum Model {
        Excel68k = "fex68k",
        Excel68kB = "fex68ka",
        Excel68kC = "fex68kb",
        MachII = "fex68km2",
        MachIIB = "fex68km2a",
        MachIII = "fex68km3",
        MachIIIB = "fex68km3a",
        MachIIIC = "fex68km3b",
        MachIV = "fex68km4",
        MachIVB = "fex68km4a",
        EagV2 = "feagv2",
        EagV3 = "feagv3",
        Eag2265 = "feagv4",
        Eag2265B = "feagv4a",
        Eag2265C = "feagv4b",
        /// The V5: two 68000s.
        EagV5 = "feagv5",
        EagV6 = "feagv6",
        EagV6Fast = "feagv6_oc",
        Eag2325 = "feagv7",
        Eag2325B = "feagv7a",
        Eag2325C = "feagv7b",
        Eag2325D = "feagv7c",
        Eag2325BFast = "feagv7a_oc",
        Eag2325DFast = "feagv7c_oc",
        /// The V9 uses the four V7 programs on a 68030 at 32 or 40 MHz.
        EagV9 = "feagv9",
        EagV9Fast = "feagv9_oc",
        EagV9A = "feagv9a",
        EagV9AFast = "feagv9a_oc",
        EagV9B = "feagv9b",
        EagV9BFast = "feagv9b_oc",
        EagV9C = "feagv9c",
        EagV9CFast = "feagv9c_oc",
        /// The V10: a 68040 at 25 MHz.
        EagV10 = "feagv10",
        /// Wilfried Bucke's V11: a 68060 at 72 MHz (emulated as a 68040).
        EagV11 = "feagv11",
        /// The Elite Premiere, its program switch on Vancouver (Richard Lang's program).
        Premiere = "premiere",
    }
}

/// The boards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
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
    pub(super) fn kind(self) -> Kind {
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
    pub(super) fn m68020(self) -> bool {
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
    pub(super) fn v9_mhz(self) -> Option<u64> {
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
    pub(super) fn cpu(self) -> Processor {
        match self {
            Model::EagV10 | Model::EagV11 => bus68k::family(m68k::Model::M68040),
            _ if self.v9_mhz().is_some() => bus68k::family(m68k::Model::M68030),
            _ if self.m68020() => bus68k::family(m68k::Model::M68020),
            _ => Processor::new(m68k::Model::M68000),
        }
    }

    /// How long the interrupt pulse lasts, in nanoseconds.
    pub(super) fn pulse_ns(self) -> u64 {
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
    pub(super) fn hash(self) -> (u32, u32) {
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
                let mut image = crate::image::interleave(even, odd);
                let (even, odd) = set[main..].split_at((set.len() - main) / 2);
                image.extend(crate::image::interleave(even, odd));
                image
            }
            Model::Premiere => {
                let (even, odd) = set.split_at(set.len() / 2);
                let mut image = crate::image::interleave(even, odd);
                image.truncate(0x2_0000);
                image
            }
            _ => {
                let (even, odd) = set.split_at(set.len() / 2);
                crate::image::interleave(even, odd)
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
    pub(super) fn port_bit(self, kind: Kind) -> Option<(usize, u8)> {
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
