//! What the device's small web servers share: Lichess's sign-in, the Wi-Fi page. Anyone on the
//! network may write to them, anything at all.
//!
//! - [`Head`], a request's head, and [`fields`]: bytes in, no I/O.
//! - [`Incoming`]: a request as it is read, within [`LONGEST`].
//! - [`page`], [`redirect`]: the answers. A connection serves one request, and no browser keeps
//!   what it got.
//! - [`listen`], [`accept`]: the connections, which make nobody wait for long.

// Outside data: an index is one that was checked, and a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

mod answer;
mod head;
mod incoming;
mod listener;

pub use answer::{Status, escape, head, page, redirect};
pub use head::{Head, LONGEST, fields};
pub use incoming::{Incoming, Received, receive};
pub use listener::{accept, listen};
