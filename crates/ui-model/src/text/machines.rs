//! The names of the vintage machines' programs, never translated.

/// The vintage opponent's programs, by their name in the preferences: what the New game screen
/// and the picker show, never translated.
pub fn vintage_name(set: &str) -> &'static str {
    let program = femtochess_core::vintage::program(set);
    program.map_or("Turochamp 1948", |program| program.name)
}
