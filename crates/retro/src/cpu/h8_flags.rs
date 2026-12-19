//! Common H8/300 and H8S condition codes, branch predicates and bit operations.
pub(super) const I: u8 = 128;
pub(super) const H: u8 = 32;
pub(super) const N: u8 = 8;
pub(super) const Z: u8 = 4;
pub(super) const V: u8 = 2;
pub(super) const C: u8 = 1;

pub(super) fn condition(ccr: u8, op: u8) -> bool {
    // For each combination NZVC, one bit per branch opcode. On RV32
    // the variable bit test is a single Zbs BEXT.
    const TAKEN: [u16; 16] = {
        let mut table = [0; 16];
        let mut f = 0u8;
        while f < 16 {
            let lt = (f & N != 0) ^ (f & V != 0);
            let even = 1
                | (((f & (C | Z) == 0) as u16) << 2)
                | (((f & C == 0) as u16) << 4)
                | (((f & Z == 0) as u16) << 6)
                | (((f & V == 0) as u16) << 8)
                | (((f & N == 0) as u16) << 10)
                | ((!lt as u16) << 12)
                | (((!lt && f & Z == 0) as u16) << 14);
            // Each odd opcode tests the opposite condition.
            table[f as usize] = even | ((even << 1) ^ 0xaaaa);
            f += 1;
        }
        table
    };
    TAKEN[(ccr & 15) as usize] & (1 << (op & 15)) != 0
}

pub(super) fn bit(flags: &mut u8, op: u8, h: u8, index: u8, x: u8) -> u8 {
    let mask = 1 << (index & 7);
    let ccr = *flags;
    let mut flag = |mask: u8, on: bool| if on { *flags |= mask } else { *flags &= !mask };
    let bit = (x & mask != 0) ^ (h & 8 != 0);
    let carry = ccr & C != 0;
    match op {
        0x60 | 0x70 => return x | mask,
        0x61 | 0x71 => return x ^ mask,
        0x62 | 0x72 => return x & !mask,
        0x63 | 0x73 => flag(Z, x & mask == 0),
        0x67 => {
            return if carry ^ (h & 8 != 0) {
                x | mask
            } else {
                x & !mask
            };
        }
        0x74 => flag(C, carry | bit),
        0x75 => flag(C, carry ^ bit),
        0x76 => flag(C, carry & bit),
        0x77 => flag(C, bit),
        _ => {}
    }
    x
}
