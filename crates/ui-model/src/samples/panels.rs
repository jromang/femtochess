//! The app supplies machine frames from a worker outside the table's command loop.
use crate::{Language, PanelDisplay, PanelView, View};

pub(super) fn views(lang: Language) -> [(&'static str, View); 2] {
    let sample = |name: &str, display, keys: [&str; 6]| {
        View::Panel(PanelView {
            title: name.into(),
            speed: lang.text("vintage-fast"),
            display: Some(display),
            keys: keys.iter().map(|key| lang.text(key)).collect(),
            held: Some(1),
            status: lang.text("panel-local"),
            more: lang.text("panel-more"),
            reset: lang.text("panel-reset"),
            close: lang.text("panel-guided"),
        })
    };
    [
        (
            "panel-digits",
            sample(
                "Novag Primo",
                PanelDisplay::Digits([0x79, 0x66, 0x79, 0x4f]),
                [
                    "key-info",
                    "key-level",
                    "key-sound",
                    "hint",
                    "clear",
                    "key-go",
                ],
            ),
        ),
        (
            "panel-text",
            sample(
                "Novag Diablo",
                PanelDisplay::Lines(["LEVEL 01".into(), " 5 SEC  ".into()]),
                [
                    "key-sound-info",
                    "key-level",
                    "key-display",
                    "key-left",
                    "key-right",
                    "key-yes",
                ],
            ),
        ),
    ]
}
