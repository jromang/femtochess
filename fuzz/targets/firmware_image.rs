//! The firmware's image, as the board looks at it before it installs it.
#![no_main]

use femtochess_update::image;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(length) = image::check(data) {
        assert!(length <= data.len());
    }
});
