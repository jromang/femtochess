//! What a board's drivers decide without its hardware: plain functions of numbers and bytes, which
//! `boards/corep4x` calls and which are tested on the PC. The calls to ESP-IDF, and the `unsafe`
//! they need, stay in the board's crate.

pub mod assets;
pub mod battery;
pub mod crash;
pub mod frame;
pub mod heap;
pub mod hosted;
pub mod install;
pub mod nvs;
pub mod pool;
pub mod redirect;
pub mod secrets;
pub mod start;
pub mod text;
pub mod threads;
pub mod wifi;
