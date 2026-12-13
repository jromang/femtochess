//! Wi-Fi without a keyboard. Typing a password on a 2.6-inch screen is no way to set up a
//! network, so the phone types it:
//!
//! 1. The board opens its own network, and its screen shows a QR code that a phone's camera
//!    joins ([`qr`]).
//! 2. A page opens on the phone by itself: every name the phone looks up leads to the board
//!    ([`dns`]), so the phone takes it for a hotel's sign-in page. It lists the networks the
//!    board sees and takes the password on the phone's keyboard ([`portal`]).
//! 3. The board joins that network and remembers it ([`known`]: the encrypted NVS on a board).
//!
//! [`service`] runs it all on its own thread for the screen. Only the radio is board-specific
//! ([`femtochess_platform::Wifi`]). [`improv`] lets the web installer set Wi-Fi up over USB, right
//! after flashing.

pub mod dns;
pub mod improv;
pub mod known;
pub mod portal;
pub mod qr;
pub mod service;

/// Random bytes, for the board's network's name and password.
fn random(buf: &mut [u8]) -> std::io::Result<()> {
    getrandom::fill(buf).map_err(|e| std::io::Error::other(e.to_string()))
}
