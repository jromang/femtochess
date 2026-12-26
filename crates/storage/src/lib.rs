//! The SD card as the application writes it: a folder ([`FolderFiles`]), where what the player
//! keeps is replaced whole or not at all ([`Storage`]).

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

mod card;
mod folder;
mod kept;

pub use card::{FolderFiles, FreeSpace, nowhere, open};
pub use folder::{Folder, NewFile, Opened};
pub use kept::{Storage, aside};
