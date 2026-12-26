//! The checks that each JIT brings: synthetic programs entered at every word, with the budgets and
//! the addresses on both sides of each guard. Every native entry is replayed by the processor's
//! interpreter, and the two states are compared.
//!
//! The counts are those of the forms that ran as native code. One that goes down says that an
//! emitter declines what it used to translate, which no comparison would show. QEMU gave the same
//! ones (tools/vintage/rv32/corep4x).
//!
//! The later 68k processors have theirs in `jit68k/region/check.rs`.

use crate::checks;
use crate::rv32::host;

#[test]
fn h8_code_matches_the_interpreter() {
    host::install();
    assert_eq!(checks::h8(), 55_979);
}

#[test]
fn h8s_code_matches_the_interpreter() {
    host::install();
    assert_eq!(checks::h8s(), 46_949);
}

#[test]
fn avr_code_matches_the_interpreter() {
    host::install();
    assert_eq!(checks::avr8(), 58_369);
}

#[test]
fn sparclite_code_matches_the_interpreter() {
    host::install();
    assert_eq!(checks::sparclite(), 6_324);
}

#[test]
fn arm_code_matches_the_interpreter() {
    host::install();
    assert_eq!(checks::arm(), 1_920);
}

#[test]
fn arm_code_stays_inside_the_ram() {
    host::install();
    crate::arm::check_bounds();
}

#[test]
fn m68000_code_matches_the_interpreter() {
    host::install();
    assert_eq!(crate::jit68k::check_classic(), 33_815);
}
