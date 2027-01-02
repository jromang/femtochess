//! The models of the family, what each has, and its keys.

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

/// The clock fitted to the emulated processor, in MHz. The V11's
/// 68060 runs on the 68040 core.
#[derive(Clone, Copy)]
pub(super) enum Chip {
    M68000(u64),
    M68020(u64),
    M68030(u64),
    M68040(u64),
}

impl Chip {
    // The family core counts 7.35 clocks per instruction against 3.4
    // on the 020 and 030. MAME scales the 040 and 060 by a further 2.3.
    pub(super) fn clock(self) -> u64 {
        match self {
            Self::M68000(mhz) => mhz * 1_000_000,
            Self::M68020(mhz) | Self::M68030(mhz) => bus68k::m68020_clock(mhz * 1_000_000),
            Self::M68040(mhz) => bus68k::m68020_clock(mhz * 1_000_000 * 23 / 10),
        }
    }

    pub(super) fn processor(self) -> Processor {
        match self {
            Self::M68000(_) => Processor::new(m68k::Model::M68000),
            Self::M68020(_) => bus68k::family(m68k::Model::M68020),
            Self::M68030(_) => bus68k::family(m68k::Model::M68030),
            Self::M68040(_) => bus68k::family(m68k::Model::M68040),
        }
    }
}

pub(super) struct Hardware {
    pub(super) kind: Kind,
    pub(super) chip: Chip,
    pub(super) hash_kib: Option<u32>,
}

impl Hardware {
    fn new(kind: Kind, chip: Chip, hash_kib: Option<u32>) -> Self {
        Self {
            kind,
            chip,
            hash_kib,
        }
    }

    pub(super) fn pulse_ns(&self) -> u64 {
        match self.kind {
            Kind::Excel if matches!(self.chip, Chip::M68020(_)) => 10_000,
            Kind::Excel => 1_525,
            Kind::Eag040 => 1_000,
            _ => 8_250,
        }
    }
}

impl Model {
    pub(super) fn hardware(self) -> Hardware {
        use Chip::{M68000, M68020, M68030, M68040};
        use Kind::{Eag, Eag040, Excel};

        match self {
            Self::Excel68k | Self::Excel68kB | Self::Excel68kC => {
                Hardware::new(Excel, M68000(12), None)
            }
            Self::MachII | Self::MachIIB => Hardware::new(Excel, M68000(12), Some(128)),
            Self::MachIII | Self::MachIIIB | Self::MachIIIC => {
                Hardware::new(Excel, M68000(16), Some(64))
            }
            Self::MachIV | Self::MachIVB => Hardware::new(Excel, M68020(20), Some(512)),
            Self::EagV2 | Self::EagV5 => Hardware::new(Eag, M68000(16), Some(128)),
            Self::EagV3 => Hardware::new(Eag, M68000(16), Some(512)),
            Self::Eag2265 | Self::Eag2265B | Self::Eag2265C => {
                Hardware::new(Eag, M68000(16), Some(1024))
            }
            Self::EagV6 => Hardware::new(Eag, M68020(20), Some(512)),
            Self::EagV6Fast => Hardware::new(Eag, M68020(25), Some(512)),
            Self::Eag2325 | Self::Eag2325B | Self::Eag2325C | Self::Eag2325D => {
                Hardware::new(Eag, M68020(20), Some(1024))
            }
            Self::Eag2325BFast | Self::Eag2325DFast => Hardware::new(Eag, M68020(28), Some(1024)),
            Self::EagV9 | Self::EagV9A | Self::EagV9B | Self::EagV9C => {
                Hardware::new(Eag, M68030(32), Some(1024))
            }
            Self::EagV9Fast | Self::EagV9AFast | Self::EagV9BFast | Self::EagV9CFast => {
                Hardware::new(Eag, M68030(40), Some(1024))
            }
            Self::EagV10 => Hardware::new(Eag040, M68040(25), Some(1024)),
            Self::EagV11 => Hardware::new(Eag040, M68040(72), Some(1024)),
            Self::Premiere => Hardware::new(Kind::Premiere, M68000(16), Some(256)),
        }
    }

    /// Clock in the processor core's cycle units.
    pub fn clock(self) -> u64 {
        self.hardware().chip.clock()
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
