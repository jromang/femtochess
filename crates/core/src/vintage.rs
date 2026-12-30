//! The vintage programs, as their picker shows them. The table is generated from the manifest of
//! the machines (`catalogue/machines.toml`), which says where the facts come from; what a program
//! is, in a sentence, is in `ui-model`'s texts.

use crate::preferences::VintageLevel;

#[rustfmt::skip]
mod programs;

pub use programs::PROGRAMS;

/// A vintage program, as the picker groups and sorts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VintageProgram {
    /// Its name in the preferences (MAME's set, or `turochamp`, `microchess`).
    pub set: &'static str,
    /// The program it is a version of: the set of the family's parent.
    pub family: &'static str,
    /// Its name on the screens, with its year for most ("Rebel 5.0 1986"), never translated.
    pub name: &'static str,
    /// Who made the machine, for the picker's groups (empty: none, or a program without one),
    /// written alike in every language ("Saitek & SciSys").
    pub maker: &'static str,
    /// Who wrote the program, short (empty if unknown).
    pub author: &'static str,
    /// The engine's processor family, absent for a native algorithm.
    pub processor: Option<&'static str>,
    pub built_in: bool,
    pub year: u16,
    /// Its strength, if rated.
    pub elo: Option<u16>,
    /// Its levels, as its menu offers them.
    pub levels: &'static [VintageLevel],
    /// The level it starts at, from 1.
    pub first_level: u8,
    pub keys: Keys,
}

/// What a machine makes of its "play the side to move" key outside the starting position, as
/// `crates/retro/examples/keys.rs` found by playing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Keys {
    /// Pressed while it thinks, it plays at once.
    pub move_now: bool,
    /// Pressed on the player's turn, it takes the player's side.
    pub sides: bool,
}

/// The program named `set` in the preferences.
pub fn program(set: &str) -> Option<&'static VintageProgram> {
    let program = |place: u16| &PROGRAMS[usize::from(place)];
    let found = programs::BY_SET.binary_search_by_key(&set, |&place| program(place).set);
    found.ok().map(|at| program(programs::BY_SET[at]))
}

/// The extended DOS heap and its takeback snapshots compete with the
/// local analysis engines for the CoreP4X's 32 MiB of PSRAM.
pub fn local_analysis_fits(set: &str, engine_memory: usize) -> bool {
    engine_memory > 32 * 1024 * 1024 || program(set).and_then(|p| p.processor) != Some("i386")
}

/// The keys of the program `set`: none for one not tried, or that has no such key.
pub fn keys(set: &str) -> Keys {
    program(set).map_or_else(Keys::default, |program| program.keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each is found by its set, and nothing else is.
    #[test]
    fn every_program_is_found_by_its_set() {
        for wanted in &PROGRAMS {
            assert_eq!(program(wanted.set), Some(wanted));
        }
        for absent in ["", "aaa", "zzz", "Rebel5"] {
            assert_eq!(program(absent), None);
        }
    }

    /// Whoever asks the keys of a program that is not there is told of none.
    #[test]
    fn the_keys_found() {
        let both = Keys {
            move_now: true,
            sides: true,
        };
        assert_eq!(keys("rebel5"), both);
        assert_eq!(keys("lyon16"), both, "with its other key");
        assert_eq!(keys("chmate"), Keys::default());
        assert_eq!(keys("turochamp"), Keys::default());
        assert_eq!(keys("nothing"), Keys::default());
    }
}
