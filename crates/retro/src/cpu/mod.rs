//! CPU cores the `mos6502` and `rc-m68k` crates do not cover, for the vintage machines built on
//! them. Each follows MAME's core (BSD-3-Clause) and is tested on its own.

pub mod avr8;
pub mod cosmac;
pub mod f8;
pub mod hd6301;
pub mod hmcs40;
pub mod i8080;
pub mod i86;
pub mod mcs48;
pub mod t11;
pub mod z80;
