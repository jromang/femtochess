//! What the model shows on every screen, compared with what it showed when it was last approved.
//!
//! A change meant to be seen: look at the difference, then `INSTA_UPDATE=always cargo test -p
//! femtochess-ui-model --test snapshots`, and look at the files in `tests/snapshots/`.

use std::collections::BTreeSet;

use femtochess_i18n::Language;
use femtochess_ui_model::{View, samples};

#[test]
fn every_screen_shows_what_it_did() {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind(|| {
        for (name, view) in samples::views(Language::En) {
            insta::assert_debug_snapshot!(name, view);
        }
    });
}

/// A new screen needs a sample: this match stops compiling until it is named here.
fn kind(view: &View) -> &'static str {
    match view {
        View::Home(_) => "Home",
        View::SetUp(_) => "SetUp",
        View::Lichess(_) => "Lichess",
        View::Lobby(_) => "Lobby",
        View::Ai(_) => "Ai",
        View::Seeking(_) => "Seeking",
        View::Challenge(_) => "Challenge",
        View::Settings(_) => "Settings",
        View::ProfileName(_) => "ProfileName",
        View::Sound(_) => "Sound",
        View::Books(_) => "Books",
        View::Wifi(_) => "Wifi",
        View::Clock(_) => "Clock",
        View::Custom(_) => "Custom",
        View::Vintage(_) => "Vintage",
        View::PhoneApp(_) => "PhoneApp",
        View::Analysis(_) => "Analysis",
        View::Tutor(_) => "Tutor",
        View::NewGame(_) => "NewGame",
        View::Setup(_) => "Setup",
        View::Interrupted(_) => "Interrupted",
        View::Rest(_) => "Rest",
        View::TimeZones(_) => "TimeZones",
        View::SetTime(_) => "SetTime",
        View::Rating(_) => "Rating",
        View::Sayings(_) => "Sayings",
        View::Voice(_) => "Voice",
        View::Updates(_) => "Updates",
        View::Game(_) => "Game",
        View::Panel(_) => "Panel",
        View::EngineMove(_) => "EngineMove",
        View::FixBoard(_) => "FixBoard",
        View::Games(_) => "Games",
        View::Replay(_) => "Replay",
        View::Training(_) => "Training",
    }
}

#[test]
fn every_kind_of_screen_has_a_sample() {
    let shown: BTreeSet<&str> = samples::views(Language::En)
        .map(|(_, view)| kind(&view))
        .collect();
    assert_eq!(shown.len(), 35, "missing among {shown:?}");
}

#[test]
fn the_samples_have_names_of_their_own() {
    let names = samples::names();
    let unique: BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len());
}
