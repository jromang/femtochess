//! The loops that run the cores: each steps one from a deadline of its board to the next (a signal's
//! edge, a look at the LEDs, the end of the run), and leaves what happens there to the machine.

pub mod cmos65;
pub mod fairchild;
pub mod hitachi;
pub mod hmcs;
pub mod m6502;
pub mod r65c02;
pub mod run68k;
pub mod run80;
