//! The parts of the family, and the registers of each.

/// The chips, by their MAME devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    /// 4 KB of mask ROM, 128 bytes of RAM, ports 1 to 4.
    Hd6301V1,
    /// The HD6301V1 without ROM.
    Hd6303R,
    /// 4 KB of mask ROM, 192 bytes of RAM, ports 1 to 7, a second output compare, timer 2.
    Hd6301X0,
    /// The HD6301X0 without ROM: ports 1, 3, 4 and 7 make the external bus.
    Hd6303X,
    /// 16 KB of mask ROM, 256 bytes of RAM, the X parts' peripherals and more port control.
    Hd6301Y0,
    /// The HD6301Y0 without ROM: ports 1, 3, 4 and 7 make the external bus.
    Hd6303Y,
}

impl Variant {
    /// Where the mask ROM starts (it ends at $FFFF), if the part has one: the machine maps it.
    pub fn rom_base(self) -> Option<u16> {
        match self {
            Variant::Hd6301V1 | Variant::Hd6301X0 => Some(0xf000),
            Variant::Hd6301Y0 => Some(0xc000),
            Variant::Hd6303R | Variant::Hd6303X | Variant::Hd6303Y => None,
        }
    }

    /// The internal RAM: its first address and its size.
    pub fn ram(self) -> (u16, usize) {
        match self.family() {
            Family::V => (0x80, 128),
            Family::X => (0x40, 192),
            Family::Y => (0x40, 256),
        }
    }

    pub(super) fn family(self) -> Family {
        match self {
            Variant::Hd6301V1 | Variant::Hd6303R => Family::V,
            Variant::Hd6301X0 | Variant::Hd6303X => Family::X,
            Variant::Hd6301Y0 | Variant::Hd6303Y => Family::Y,
        }
    }

    /// What each of the addresses $00 to $3F is.
    pub(super) fn registers(self) -> [Reg; 0x40] {
        use Reg::{
            CounterHigh, CounterLow, Ddr1, Ddr1Bit, Ddr2, Ddr2TwoBits, Ddr3, Ddr3Bit, Ddr4, Ddr5,
            Ddr6, External, IcrHigh, IcrLow, Ocr1High, Ocr1Low, Ocr2High, Ocr2Low, P3csr, P6csr,
            Port1, Port2, Port3, Port4, Port5, Port6, Port7, Rcr, Rdr, Rmcr, T2cnt, Tconr, Tcsr,
            Tcsr2, Tcsr3, Tdr, Trcsr,
        };
        let mut map = [External; 0x40];
        let mut set = |entries: &[(usize, Reg)]| {
            for &(address, reg) in entries {
                map[address] = reg;
            }
        };
        match self.family() {
            Family::V => set(&[
                (0x00, Ddr1),
                (0x01, Ddr2),
                (0x02, Port1),
                (0x03, Port2),
                (0x04, Ddr3),
                (0x05, Ddr4),
                (0x06, Port3),
                (0x07, Port4),
                (0x08, Tcsr),
                (0x09, CounterHigh),
                (0x0a, CounterLow),
                (0x0b, Ocr1High),
                (0x0c, Ocr1Low),
                (0x0d, IcrHigh),
                (0x0e, IcrLow),
                (0x0f, P3csr),
                (0x10, Rmcr),
                (0x11, Trcsr),
                (0x12, Rdr),
                (0x13, Tdr),
                (0x14, Rcr),
            ]),
            Family::X | Family::Y => set(&[
                (0x01, Ddr2TwoBits),
                (0x03, Port2),
                (0x08, Tcsr),
                (0x09, CounterHigh),
                (0x0a, CounterLow),
                (0x0b, Ocr1High),
                (0x0c, Ocr1Low),
                (0x0d, IcrHigh),
                (0x0e, IcrLow),
                (0x0f, Tcsr2),
                (0x10, Rmcr),
                (0x11, Trcsr),
                (0x12, Rdr),
                (0x13, Tdr),
                (0x14, Rcr),
                (0x15, Port5),
                (0x16, Ddr6),
                (0x17, Port6),
                (0x19, Ocr2High),
                (0x1a, Ocr2Low),
                (0x1b, Tcsr3),
                (0x1c, Tconr),
                (0x1d, T2cnt),
            ]),
        }
        match self {
            Variant::Hd6301X0 => set(&[
                (0x02, Port1),
                (0x04, Ddr3Bit),
                (0x06, Port3),
                (0x07, Port4),
                (0x18, Port7),
            ]),
            Variant::Hd6301Y0 | Variant::Hd6303Y => {
                set(&[(0x01, Ddr2), (0x20, Ddr5), (0x21, P6csr)]);
                if self == Variant::Hd6301Y0 {
                    set(&[
                        (0x00, Ddr1Bit),
                        (0x02, Port1),
                        (0x04, Ddr3Bit),
                        (0x05, Ddr4),
                        (0x06, Port3),
                        (0x07, Port4),
                        (0x18, Port7),
                    ]);
                }
            }
            _ => {}
        }
        map
    }
}

/// The register layouts: MAME's HD6301V (6801), HD6301X and HD6301Y devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    V,
    X,
    Y,
}

/// An on-chip register, or an address the chip leaves to the bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reg {
    External,
    Ddr1,
    /// The Y parts' port 1 direction: one bit for the whole port.
    Ddr1Bit,
    Ddr2,
    /// The X parts' port 2 direction: bit 0 for P20, bit 1 for P21–P27.
    Ddr2TwoBits,
    Ddr3,
    /// The X and Y parts' port 3 direction: one bit for the whole port.
    Ddr3Bit,
    Ddr4,
    Ddr5,
    Ddr6,
    Port1,
    Port2,
    Port3,
    Port4,
    Port5,
    Port6,
    Port7,
    Tcsr,
    CounterHigh,
    CounterLow,
    Ocr1High,
    Ocr1Low,
    IcrHigh,
    IcrLow,
    P3csr,
    Rmcr,
    Trcsr,
    Rdr,
    Tdr,
    Rcr,
    Tcsr2,
    Ocr2High,
    Ocr2Low,
    Tcsr3,
    Tconr,
    T2cnt,
    P6csr,
}
