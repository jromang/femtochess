//! What the firmware calls that is not Rust: ESP-IDF, our C components (`components/`), the PIE's
//! kernels in assembly.
//!
//! Every `unsafe` of the firmware is here, but for the entry into the code that the JITs publish
//! ([`crate::jit`]): the compiler refuses it elsewhere (`unsafe_code`, `Cargo.toml`). A module has
//! its raw declarations and, over them, functions that any code may call: they check what C would
//! take on trust, or ask for a value that proves it ([`flash::Writer`], [`assets::Unpacked`]).
//! They decide nothing: what to call, when, and what to say of a failure is the drivers' (`usb.rs`,
//! `ble.rs`, `wifi.rs`…), and what needs no hardware is `femtochess_board_logic`'s.

pub(crate) mod assets;
pub(crate) mod audio;
#[cfg(feature = "board-bench")]
pub(crate) mod bench;
pub(crate) mod ble;
pub(crate) mod chips;
pub(crate) mod console;
pub(crate) mod crash;
pub(crate) mod ethernet;
pub(crate) mod flash;
pub(crate) mod heap;
pub(crate) mod hosted;
pub(crate) mod http;
pub(crate) mod i2c;
pub(crate) mod lcd;
pub(crate) mod mdns;
pub(crate) mod pie;
pub(crate) mod rtc;
pub(crate) mod scheduler;
pub(crate) mod sdcard;
pub(crate) mod sha;
pub(crate) mod system;
pub(crate) mod touch;
#[cfg(feature = "emu")]
pub(crate) mod uart;
pub(crate) mod usb;
pub(crate) mod watchdog;
pub(crate) mod wifi;
