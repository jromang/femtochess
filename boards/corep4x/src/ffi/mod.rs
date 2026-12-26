//! What the firmware calls that is not Rust: ESP-IDF, our C components (`components/`), the PIE's
//! kernels in assembly.

pub(crate) mod chips;
pub(crate) mod heap;
pub(crate) mod i2c;
pub(crate) mod lcd;
pub(crate) mod pie;
pub(crate) mod watchdog;
