//! A voice commands' network, as the card holds it, and what it hears.
#![no_main]

use femtochess_voice_commands::{Network, bands};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(network) = Network::read(data) {
        network.listen(&bands::hear(&[0.1; 1600]));
    }
});
