//! The SD card as the application writes it: a folder ([`FolderFiles`]), where what the player
//! keeps is replaced whole or not at all ([`Storage`]).

mod card;
mod kept;

pub use card::{FolderFiles, FreeSpace, nowhere, open};
pub use kept::{Storage, aside};
