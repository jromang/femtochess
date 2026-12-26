//! The chips and parts the machines are built from, each modelled once: a machine wires them to
//! its CPU, and gives them the time (its own cycles) where they need it.

pub(crate) mod board;
pub(crate) mod hd44780;
pub(crate) mod i8255;
pub(crate) mod led_sampler;
pub(crate) mod leds;
pub(crate) mod pcf2112;
pub(crate) mod periodic;
pub(crate) mod pia6821;
pub(crate) mod riot6530;
pub(crate) mod seg7;
pub(crate) mod steady_leds;
pub(crate) mod via6522;
pub(crate) mod z80pio;
