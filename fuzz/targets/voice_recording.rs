//! A line read aloud, as the recorder keeps it on the card.
#![no_main]

use femtochess_voice::sound::unflac;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    unflac(data);
});
