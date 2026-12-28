//! ARM instruction pages visited at depth three on the twenty initial
//! moves and a six-reply game (tools/vintage/chessmachine.md). Each range
//! uses the monitor's RAM addresses. The holes between routines can hold
//! writable data, so translating the entire image would invalidate the
//! mapping on the first write. The normal store guards stay enabled.

use super::Model;
use std::ops::Range;

impl Model {
    pub(super) fn code(self) -> &'static [Range<usize>] {
        match self {
            Self::EarlyKing => &[
                0x1000..0x4e00,
                0x4f00..0x6d00,
                0x6e00..0x7800,
                0x8800..0xbb00,
                0xbc00..0xc300,
            ],
            Self::King10 => &[
                0x1000..0x4c00,
                0x4d00..0x6a00,
                0x6c00..0x7500,
                0x8400..0xbf00,
            ],
            Self::King20 => &[
                0x1000..0x1500,
                0x1600..0x8000,
                0x8100..0x8a00,
                0x9900..0xa400,
                0xae00..0xbc00,
                0xbd00..0xe000,
            ],
            Self::King => &[
                0x1000..0x2300,
                0x2400..0x4900,
                0x4a00..0x9800,
                0xaa00..0xb700,
                0xc100..0xcf00,
                0xd000..0xf300,
            ],
            Self::King223 => &[
                0x1000..0x2300,
                0x2400..0x9900,
                0xab00..0xb800,
                0xc200..0xd000,
                0xd100..0xf400,
            ],
            Self::King250 => &[
                0x1000..0x2000,
                0x2100..0x4b00,
                0x5b00..0x6a00,
                0x6e00..0xad00,
                0xb600..0xc100,
                0xc200..0xe200,
            ],
            Self::King254 => &[
                0x1000..0x2000,
                0x2100..0x4c00,
                0x5d00..0x6200,
                0x6300..0x7900,
                0x7a00..0xab00,
                0xb300..0xbe00,
                0xbf00..0xe000,
            ],
            Self::Risc => &[
                0x1000..0x3a00,
                0x4000..0x7d00,
                0x7f00..0x8700,
                0x9600..0xa200,
                0xac00..0xd000,
                0xd100..0xdd00,
            ],
            Self::Montreux => &[
                0x1000..0x1500,
                0x1700..0x3a00,
                0x4000..0x7e00,
                0x8000..0x8800,
                0x9700..0xa200,
                0xac00..0xde00,
            ],
            Self::Gideon17 => &[
                0x1000..0x2000,
                0x2100..0x8d00,
                0x8e00..0x9000,
                0xbe00..0xdf00,
                0xe000..0xe500,
            ],
            Self::Gideon21 => &[
                0x1000..0x2400,
                0x2500..0x9900,
                0x9a00..0x9c00,
                0xcc00..0xf400,
            ],
            Self::Gideon3 => &[
                0x1000..0x1e00,
                0x2200..0x2b00,
                0x2d00..0xa900,
                0xab00..0xae00,
                0xe900..0x1_1400,
                0x1_1500..0x1_1700,
            ],
            Self::Rebel => REBEL,
            Self::Rebel2 => REBEL_2,
        }
    }
}

const REBEL: &[Range<usize>] = &[
    0x1000..0x1d00,
    0x2100..0x2900,
    0x2c00..0x4200,
    0x4300..0xa800,
    0xab00..0xac00,
    0xe700..0x1_0b00,
    0x1_0c00..0x1_1200,
    0x1_1300..0x1_1500,
];

const REBEL_2: &[Range<usize>] = &[
    0x1000..0x1e00,
    0x2200..0x2a00,
    0x2d00..0x4300,
    0x4400..0x4800,
    0x4900..0xab00,
    0xad00..0xaf00,
    0xeb00..0x1_0800,
    0x1_0900..0x1_1600,
    0x1_1800..0x1_1900,
];
