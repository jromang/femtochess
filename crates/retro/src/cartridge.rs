//! Optional cartridges for vintage opponents. A cartridge belongs to its host's
//! address space. The program itself decides when to consult it.

use femtochess_engines::Engine;

use crate::machines::{self, mephisto::mm2};
use crate::rom::{self, CARTRIDGES, VerifiedSet};

/// Compatible archive names in picker order.
pub fn options(host: &str) -> &'static [&'static str] {
    rom::machine(host).map_or(&[], |machine| machine.cartridges)
}

/// The cartridge's name, short enough for the label beside it on the 480 px display.
pub fn name(set: &str) -> Option<&'static str> {
    let cartridge = CARTRIDGES.iter().find(|cartridge| cartridge.set == set);
    cartridge.map(|cartridge| cartridge.name)
}

/// Preserve automatic HG 440/550 loading for existing preferences.
pub fn selected(host: &str, choice: &str) -> Option<&'static str> {
    if choice == "auto" {
        return mm2::Model::of_set(host)?.module();
    }
    options(host).iter().copied().find(|&set| set == choice)
}

/// The original machine of `host` with `cartridge` in its socket, both from
/// [`crate::rom::load_set`]; `None` if they do not go together.
pub fn engine(host: &VerifiedSet, cartridge: &VerifiedSet) -> Option<Box<dyn Engine>> {
    if !options(host.set()).contains(&cartridge.set()) {
        return None;
    }
    machines::engine_with(host, cartridge)
}
