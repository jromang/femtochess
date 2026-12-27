//! The chips and parts the machines are built from, each modelled once: a machine wires them to
//! its CPU, and gives them the time (its own cycles) where they need it.

pub mod board;
pub mod gantry;
pub mod hd44780;
pub mod i8255;
pub mod led_sampler;
pub mod leds;
pub mod pcf2112;
pub mod periodic;
pub mod pia6821;
pub mod riot6530;
pub mod seg7;
pub mod steady_leds;
pub mod via6522;
pub mod z80pio;
