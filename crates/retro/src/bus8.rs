//! The shared buses of the 8-bit machines: one bus type per CPU family, so that each core and
//! its run loop are built once, whatever the machine. A machine's memory map is data (a table
//! of its pages, [`Map`]), its I/O its own code behind a call.
//!
//! - [`Bus63`]: the HD6301 machines' ([`crate::hitachi`]).
//! - [`Bus80`]: the Z80 and 8080 machines' ([`crate::run80`]).

mod bus63;
mod bus80;
mod map;

pub(crate) use bus63::{Bus63, Io63, Pins63};
pub(crate) use bus80::{Bus80, Io80, Pins80};
pub(crate) use map::{Map, Memory};
