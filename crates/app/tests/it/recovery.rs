//! The start after a crash.

use std::time::Duration;

use femtochess_core::preferences::{self, Preferences};
use femtochess_platform::{CRASH_REPORT, Cause, Content, Part, Recovery};
use femtochess_ui_model::Language;

use crate::support::{Card, Device, Setup};

fn after_a_crash(card: &Card, content: Content) -> Device {
    let mut setup = Setup::on(card);
    setup.config.recovery = Some(Recovery {
        cause: Cause::Error("no table for the queen".into()),
        reported: true,
        content,
    });
    setup.start()
}

/// Home says the message, then where the card tells more.
#[test]
fn a_crash_is_said_at_the_next_start() {
    let card = Card::new("crash-said");
    let device = after_a_crash(&card, Content::Read);
    let said = |s| {
        device
            .ui()
            .notice(Duration::from_secs(s))
            .map(str::to_owned)
    };
    assert!(said(1).is_some_and(|text| text.contains("no table for the queen")));
    assert!(said(11).is_some_and(|text| text.contains(CRASH_REPORT)));
    assert_eq!(said(60), None);
    assert!(device.capabilities().has(Part::Card));
}

/// A damaged file is told first, and the crash after it: neither hides the other.
#[test]
fn a_damaged_file_and_a_crash_are_both_said() {
    let card = Card::new("crash-damaged");
    card.write(preferences::PATH, [0xFF; 40]);
    let device = after_a_crash(&card, Content::Read);
    let said = |s| {
        device
            .ui()
            .notice(Duration::from_secs(s))
            .map(str::to_owned)
    };
    assert!(said(1).is_some_and(|text| text.contains("settings.toml.bad")));
    assert!(said(11).is_some_and(|text| text.contains("no table for the queen")));
    assert!(said(21).is_some_and(|text| text.contains(CRASH_REPORT)));
}

/// Whatever the card holds, a start that leaves its content out neither reads nor writes it; the
/// next one reads it again.
#[test]
fn the_cards_content_is_left_out() {
    let card = Card::new("crash-left-out");
    card.add_engines();
    let french = Preferences {
        language: Language::Fr.code().into(),
        ..Preferences::default()
    };
    card.write(preferences::PATH, french.to_toml());
    card.write("engines/retro/mm4.zip", "not an archive");
    let before = card.files();

    let mut device = after_a_crash(&card, Content::LeftOut);
    assert!(!device.capabilities().has(Part::Card));
    assert_eq!(device.ui().language(), Language::En);
    let left_out = Language::En.text("crash-card-left-out");
    assert_eq!(device.ui().notice(Duration::ZERO), Some(left_out.as_str()));
    device.pass(femtochess_app::CONFIRM_AFTER);
    device.tick();
    drop(device);
    assert_eq!(card.files(), before);

    let device = Setup::on(&card).start();
    assert!(device.capabilities().has(Part::Card));
    assert_eq!(device.ui().language(), Language::Fr);
}
