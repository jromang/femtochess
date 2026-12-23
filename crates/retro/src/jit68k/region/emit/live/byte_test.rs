//! Test a freshly loaded byte directly. 68040 MOVE.B and TST.B leave
//! a signed result in NZ, but BEQ and BNE need only the zero predicate.
//! Materialize the signed result only for guards that leave the run.
use super::super::{CV, Flags, NZ, V};
use super::{Guard, NOP, Recovery, inputs};

const SIGN: u32 = 0x6040_1013 | NZ << 7 | V << 15;
const CLEAR: u32 = 0x13 | CV << 7;

fn dest(w: u32) -> u32 {
    if matches!(w & 127, 0x23 | 0x63) {
        0
    } else {
        w >> 7 & 31
    }
}

// The caller has already checked that every branch is a recorded exit.
// ROM probes can rejoin, but preserve V and both flag registers.
pub(super) fn run(code: &mut [u32], guards: &mut [Guard<Recovery>], start: usize) {
    let mut byte = false;
    for i in start..code.len() {
        let w = code[i];
        if dest(w) == V {
            byte = w & 0x707f == 0x4003;
        }
        if !byte || w != SIGN {
            continue;
        }
        let first = guards.partition_point(|g| g.site < i);
        let mut end = first;
        let mut cleared = false;
        let mut available = true;
        for &next in &code[i + 1..] {
            if next & 127 == 0x63 {
                let g = &guards[end];
                let test = next & !0x1000 == 0x63 | NZ << 15;
                if !available || !test && inputs(next) & (1 << NZ) != 0 {
                    break;
                }
                match g.recovery.flags {
                    Some(Flags::Logical(NZ, 2)) => (),
                    None if cleared => (),
                    _ => break,
                }
                end += 1;
            } else if inputs(next) & (1 << NZ) != 0 {
                break;
            } else if dest(next) == NZ {
                if first != end {
                    code[i] = NOP;
                    for g in &mut guards[first..end] {
                        if code[g.site] & !0x1000 == 0x63 | NZ << 15 {
                            code[g.site] ^= (NZ ^ V) << 15;
                        }
                        g.recovery.flags = Some(Flags::Logical(V, 0));
                    }
                }
                break;
            } else if dest(next) == V {
                available = false;
            } else if dest(next) == CV {
                cleared = next == CLEAR;
            }
        }
    }
}
