//! Every machine of the crate, by its MAME set: the engine that plays its program.

use femtochess_engines::Engine;

/// A machine of the crate plays the program of MAME's set `set`.
pub fn plays(set: &str) -> bool {
    use crate::*;
    arb::Model::of_set(set).is_some()
        || novag::Model::of_set(set).is_some()
        || fidelity::Model::of_set(set).is_some()
        || mephisto68k::Model::of_set(set).is_some()
        || mephisto::Model::of_set(set).is_some()
        || polgar::Model::of_set(set).is_some()
        || mondial::Model::of_set(set).is_some()
        || montec::Model::of_set(set).is_some()
        || modular::Model::of_set(set).is_some()
        || roma2::Model::of_set(set).is_some()
        || mondial68k::Model::of_set(set).is_some()
        || eag68k::Model::of_set(set).is_some()
        || desdis::Model::of_set(set).is_some()
        || diablo::Model::of_set(set).is_some()
        || sphinx40::Model::of_set(set).is_some()
        || sexpert::Model::of_set(set).is_some()
        || cexpert::Model::of_set(set).is_some()
        || dominator::Model::of_set(set).is_some()
        || yeno::Model::of_set(set).is_some()
}

/// The engine playing the program of MAME's set `set`, from the set's ROMs in order
/// ([`crate::rom::load_set`]), at its first level (its `Level` option sets another); `None` if
/// no machine of the crate is this set. MM IV's and MM V's opening library modules are added
/// apart ([`crate::mephisto::Model::module`], [`crate::mephisto::Mephisto::with_module`]).
pub fn engine(set: &str, rom: &[u8]) -> Option<Box<dyn Engine>> {
    use crate::*;
    if let Some(model) = arb::Model::of_set(set) {
        return Some(Box::new(arb::Sargon::new(model, rom, 0)));
    }
    if let Some(model) = novag::Model::of_set(set) {
        return Some(Box::new(novag::Novag::new(model, rom, 1)));
    }
    if let Some(model) = fidelity::Model::of_set(set) {
        return Some(Box::new(fidelity::Fidelity::new(model, rom, 6)));
    }
    if let Some(model) = mephisto68k::Model::of_set(set) {
        return Some(Box::new(mephisto68k::Mephisto68k::new(model, rom, "1")));
    }
    if let Some(model) = mephisto::Model::of_set(set) {
        return Some(Box::new(mephisto::Mephisto::new(
            model,
            rom,
            mephisto::Level::default(),
        )));
    }
    if let Some(model) = polgar::Model::of_set(set) {
        return Some(Box::new(polgar::Polgar::new(model, rom, "")));
    }
    if let Some(model) = mondial::Model::of_set(set) {
        return Some(Box::new(mondial::Mondial::new(model, rom, "")));
    }
    if let Some(model) = montec::Model::of_set(set) {
        return Some(Box::new(montec::MonteCarlo::new(model, rom, "")));
    }
    if let Some(model) = modular::Model::of_set(set) {
        return Some(Box::new(modular::Modular::new(model, rom, "")));
    }
    if let Some(model) = roma2::Model::of_set(set) {
        return Some(Box::new(roma2::Roma2::new(model, rom, "")));
    }
    if let Some(model) = mondial68k::Model::of_set(set) {
        return Some(Box::new(mondial68k::Mondial68k::new(model, rom, "")));
    }
    if let Some(model) = eag68k::Model::of_set(set) {
        return Some(Box::new(eag68k::Fidelity68k::new(model, rom, "")));
    }
    if let Some(model) = desdis::Model::of_set(set) {
        return Some(Box::new(desdis::Designer::new(model, rom, "")));
    }
    if let Some(model) = diablo::Model::of_set(set) {
        return Some(Box::new(diablo::Diablo::new(model, rom, "")));
    }
    if let Some(model) = sphinx40::Model::of_set(set) {
        return Some(Box::new(sphinx40::Sphinx40::new(model, rom, "")));
    }
    if let Some(model) = sexpert::Model::of_set(set) {
        return Some(Box::new(sexpert::SuperExpert::new(model, rom, "")));
    }
    if let Some(model) = cexpert::Model::of_set(set) {
        return Some(Box::new(cexpert::Constellation::new(model, rom, "")));
    }
    if let Some(model) = dominator::Model::of_set(set) {
        return Some(Box::new(dominator::Sphinx::new(model, rom, "")));
    }
    if let Some(model) = yeno::Model::of_set(set) {
        return Some(Box::new(yeno::Yeno::new(model, rom, "")));
    }
    None
}
