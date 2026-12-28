//! The texts of the screens, in the player's language: each a message of the language's Fluent
//! file (`crates/i18n/locales/`, English the reference), found by a function named as the message
//! (`new_game` is `new-game`). Names (of programs, engines, players, openings) and the chess
//! notation are not translated: they stay here, as constants.
//!
//! A text that `format!` composed is a whole message with its variables, so that a language can
//! order its words; the separators of the screens' lines (" · ") are layout, left to the callers.

pub use femtochess_i18n::{Arg, Language, message};

/// Texts without variables: a function of the language for each, named as its message.
macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident = $id:literal;)*) => {
        $(
            $(#[$doc])*
            pub fn $name(lang: Language) -> String {
                message!(lang, $id)
            }
        )*
    };
}

mod game;
mod machines;
mod new_game;
mod online;
mod settings;
mod spoken;
mod time;
mod training;
mod updates;

pub use game::*;
pub use machines::*;
pub use new_game::*;
pub use online::*;
pub use settings::*;
pub use spoken::*;
pub use time::*;
pub use training::*;
pub use updates::*;

// Words used on many screens.
texts! {
    you = "you";
    white = "white";
    black = "black";
    random = "random";
    start = "start";
    cancel = "cancel";
    close = "close";
    undo = "undo";
    set_up = "set-up";
    try_again = "try-again";
    /// On the buttons that open the New game screen, and under the board when a game begins.
    new_game = "new-game";
    accept = "accept";
    decline = "decline";
    forget = "forget";
    never = "never";
}

/// The setting just chosen, as a notice: "Clock: 15+10".
pub fn setting_chosen(lang: Language, name: &str, value: &str) -> String {
    message!(lang, "setting-chosen", name = name, value = value)
}

/// "Level 3": a vintage program's level on its own, Lichess AI's.
pub fn level(lang: Language, level: u8) -> String {
    message!(lang, "level", level = level)
}

/// A vintage program's level, on its own: "Level 3".
pub fn level_number(lang: Language, n: u8) -> String {
    level(lang, n)
}

// The names that are not translated.
/// The top bar's name, when the time is not shown there.
pub const NAME: &str = "FemtoChess";
/// The strong opponent's name.
pub const GAIA: &str = "Gaia";
pub const LICHESS: &str = "Lichess";
/// The board's page for the browsers of the network.
pub const FEMTOCHESS_WEB: &str = "FemtoChess Web";
/// Its code, for a phone's camera or typed.
pub const QR_PIN: &str = "QR / PIN";
/// The network by a cable.
pub const ETHERNET: &str = "Ethernet";
/// The endgame tables, and their distance to zeroing (the next capture or pawn move).
pub const SYZYGY: &str = "Syzygy";
pub const DTZ: &str = "DTZ";
/// The time while it is not known.
pub const UNKNOWN_TIME: &str = "--:--";

/// "Maia 1500".
pub const MAIA: &str = "Maia";
pub fn maia(elo: u32) -> String {
    format!("{MAIA} {elo}")
}

/// A program's strength, from the catalogue: "≈2040".
pub fn about_elo(elo: u16) -> String {
    format!("≈{elo}")
}

// The Home screen (#176).
texts! {
    /// Back to it: from the set-up screen, a game no longer in progress, Gaia's analysis.
    home = "home";
    /// Its card that opens New game.
    play_card = "play-card";
    /// Its card's way to the set-up screen.
    or_set_up = "or-set-up";
    analyse = "analyse";
    online = "online";
    puzzles = "puzzles";
    openings = "openings";
    /// Under Openings, before one is chosen.
    openings_detail = "openings-detail";
    /// Its tile that opens the settings: shorter than their title, if need be.
    settings_tile = "settings-tile";
    /// Under Settings.
    settings_detail = "settings-detail";
    /// Analyse, without Gaia's network on the card (nor a computer of the network in its place).
    no_gaia = "no-gaia";
}

// What the board asks on its squares, as notices.
texts! {
    /// A level asked of Gaia on the board.
    full_strength = "full-strength";
    switching_off = "switching-off";
    restarting = "restarting";
}

/// A book chosen on the board.
pub fn book_chosen(lang: Language, name: &str, maia: bool) -> String {
    if maia {
        message!(lang, "book-chosen-not-for-maia", name = name)
    } else {
        message!(lang, "book-chosen", name = name)
    }
}

/// Maia's level chosen on the board: "Maia plays at 1500 Elo".
pub fn maia_level_chosen(lang: Language, elo: u32) -> String {
    message!(lang, "maia-level-chosen", elo = elo)
}

/// An engine chosen on the board.
pub fn engine_chosen(lang: Language, name: &str) -> String {
    message!(lang, "engine-chosen", name = name)
}

/// A mode chosen.
pub fn mode_chosen(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    message!(lang, "mode-chosen", mode = &mode)
}

/// The message key of a part of the device.
fn part_key(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "eboard",
        Part::Card => "card",
        Part::Ble => "ble",
        Part::Wifi => "wifi",
        Part::AudioOut => "audio-out",
        Part::Microphone => "microphone",
    }
}

/// Why what needs a part is greyed: the device has none.
pub fn part_absent(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-absent-{}", part_key(part)))
}

/// Why what needs a part is greyed: the device has it, but it did not start.
pub fn part_failed(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-failed-{}", part_key(part)))
}

/// Why a tile of Home is greyed, short enough for it: the device has no such part.
pub fn part_absent_short(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-absent-short-{}", part_key(part)))
}

/// The same, the part did not start.
pub fn part_failed_short(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-failed-short-{}", part_key(part)))
}

/// What the set-up screen says of the link to the e-board.
pub fn link_status(lang: Language, status: &crate::LinkStatus) -> String {
    use crate::LinkStatus;
    match status {
        LinkStatus::Quiet => String::new(),
        LinkStatus::WaitingOnDevice { bluetooth: false } => {
            message!(lang, "link-waiting-on-device")
        }
        LinkStatus::WaitingOnDevice { bluetooth: true } => {
            message!(lang, "link-waiting-on-device-or-bluetooth")
        }
        LinkStatus::WaitingOn(port) => message!(lang, "link-waiting-on", port = port),
        LinkStatus::Connected(name) => message!(lang, "link-connected", name = name),
        LinkStatus::Lost(why) => {
            use femtochess_core::eboard::Lost;
            match why {
                Lost::Unplugged => message!(lang, "link-unplugged"),
                Lost::Unanswered(_) => message!(lang, "link-unanswered"),
                Lost::NotSupported(_) => message!(lang, "link-not-supported"),
                Lost::NoLink => part_absent(lang, femtochess_platform::Part::Eboard),
                Lost::Failed(why) => message!(lang, "link-lost", why = why),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::preferences::VINTAGE;
    use femtochess_core::zones::ZONES;
    use femtochess_platform::Part;

    /// The messages found by a key, which the compiler does not check: each list's own.
    #[test]
    fn every_text_found_by_a_key_has_its_message() {
        let mut ids: Vec<String> = Vec::new();
        ids.extend(VINTAGE.iter().map(|set| format!("vintage-about-{set}")));
        ids.extend(ZONES.iter().map(city_id));
        for theme in femtochess_puzzles::THEMES {
            ids.extend([theme_id(theme), format!("{}-about", theme_id(theme))]);
        }
        for part in Part::ALL {
            let key = part_key(part);
            for kind in ["absent", "failed", "absent-short", "failed-short"] {
                ids.push(format!("part-{kind}-{key}"));
            }
        }
        for language in Language::ALL {
            ids.push(format!("language-name-{}", language.code()));
        }
        for day in WEEKDAYS {
            ids.extend([format!("weekday-{day}"), format!("weekday-short-{day}")]);
        }
        for month in MONTHS {
            ids.extend([format!("month-{month}"), format!("month-short-{month}")]);
        }
        for failure in [
            femtochess_update::Failure::Offline,
            femtochess_update::Failure::Signature,
            femtochess_update::Failure::Manifest,
            femtochess_update::Failure::Later,
            femtochess_update::Failure::Cut,
            femtochess_update::Failure::Card,
            femtochess_update::Failure::Install,
            femtochess_update::Failure::Server(503),
            femtochess_update::Failure::Space { needed: 1, free: 0 },
            femtochess_update::Failure::File("a".into()),
        ] {
            ids.push(failure.id().into());
        }
        ids.retain(|id| !Language::En.has(id));
        assert!(ids.is_empty(), "no message: {ids:?}");
    }
}
