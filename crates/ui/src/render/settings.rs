//! The settings' screens.

use femtochess_ui_model::{
    BooksView, ProfileNameView, RatingView, RowKind, SayingsView, SettingsView, SoundView,
    TimeZoneView, UpdatesView, WifiView,
};

use super::play::{switch, tile_rows};
use super::{actions, choice_row, choices, chosen, count, items, kept, list, qr};
use crate::{
    BooksData, DeviceWindow, ProfileNameData, RatedGameData, RatingData, RowData, RowLook,
    SayingData, SayingsData, SettingsData, SoundData, TimeZonesData, UpdateRowData, UpdatesData,
    WifiData,
};

/// The codes' side, in pixels at most.
const QR: usize = 208;

impl From<&ProfileNameView> for ProfileNameData {
    fn from(v: &ProfileNameView) -> ProfileNameData {
        ProfileNameData {
            title: v.title.as_str().into(),
            value: v.value.as_str().into(),
            problem: v.problem.as_deref().unwrap_or_default().into(),
            keys: list(&v.keys, |key| key.as_str().into()),
            actions: actions(&v.actions, None),
        }
    }
}

impl From<&SettingsView> for SettingsData {
    fn from(v: &SettingsView) -> SettingsData {
        SettingsData {
            title: v.title.as_str().into(),
            rows: list(&v.rows, |r| RowData {
                label: r.label.as_str().into(),
                value: r.value.as_str().into(),
                hint: r.hint.as_str().into(),
                enabled: r.enabled,
                look: match r.kind {
                    RowKind::Plain => RowLook::Plain,
                    RowKind::Reading => RowLook::Reading,
                    RowKind::Choice(false) => RowLook::ChoiceOff,
                    RowKind::Choice(true) => RowLook::ChoiceOn,
                    RowKind::Link => RowLook::Link,
                },
            }),
        }
    }
}

impl From<&SayingsView> for SayingsData {
    fn from(v: &SayingsView) -> SayingsData {
        SayingsData {
            title: v.title.as_str().into(),
            sayings: list(&v.sayings, |(heading, text)| SayingData {
                heading: heading.as_str().into(),
                text: text.as_str().into(),
            }),
        }
    }
}

impl From<&SoundView> for SoundData {
    fn from(v: &SoundView) -> SoundData {
        SoundData {
            title: v.title.as_str().into(),
            sounds: choice_row(&v.sounds_label, &v.sounds),
            speak: choice_row(&v.speak_label, &v.speak),
            has_voice: v.try_voice.is_some(),
            try_voice: v.try_voice.as_deref().unwrap_or_default().into(),
        }
    }
}

impl From<&BooksView> for BooksData {
    fn from(v: &BooksView) -> BooksData {
        BooksData {
            title: v.title.as_str().into(),
            pages: choices(&v.pages),
            rows: tile_rows(&v.tiles, v.columns),
            columns: count(v.columns),
        }
    }
}

impl From<&WifiView> for WifiData {
    fn from(v: &WifiView) -> WifiData {
        WifiData {
            palettes: choices(&v.palettes),
            title: v.title.as_str().into(),
            qr: qr::data(v.qr.as_ref(), QR),
            headline: v.headline.as_str().into(),
            text: v.text.as_str().into(),
            problem: v.problem,
            detail: v.detail.as_str().into(),
            actions: actions(&v.actions, None),
        }
    }
}

/// The updates, whose download goes on: what did not change is not drawn again.
pub(super) fn show_updates(d: &DeviceWindow, v: &UpdatesView) {
    let shown = d.get_updates();
    let rows = list(&v.rows, |r| UpdateRowData {
        label: r.label.as_str().into(),
        value: r.value.as_str().into(),
        tick: switch(r.ticked),
    });
    d.set_updates(UpdatesData {
        title: v.title.as_str().into(),
        headline: v.headline.as_str().into(),
        text: v.text.as_str().into(),
        problem: v.problem,
        downloading: v.progress.is_some(),
        progress: v.progress.unwrap_or_default(),
        rows: kept(&shown.rows, rows),
        actions: kept(&shown.actions, actions(&v.actions, None)),
    });
}

impl From<&TimeZoneView> for TimeZonesData {
    fn from(v: &TimeZoneView) -> TimeZonesData {
        TimeZonesData {
            title: v.title.as_str().into(),
            tabs: choices(&v.tabs),
            items: items(&v.items),
            first: count(v.chosen.unwrap_or_default()),
            key: chosen(&v.tabs).into(),
        }
    }
}

impl From<&RatingView> for RatingData {
    fn from(v: &RatingView) -> RatingData {
        let [source, maia] = &v.choices;
        RatingData {
            title: v.title.as_str().into(),
            start_over: v.start_over.as_str().into(),
            headline: v.headline.as_str().into(),
            detail: v.detail.as_str().into(),
            source: source.into(),
            maia: maia.into(),
            by_hand: v.by_hand,
            games: list(&v.games, |(opponent, result, points)| RatedGameData {
                opponent: opponent.as_str().into(),
                result: result.as_str().into(),
                points: points.as_str().into(),
            }),
        }
    }
}
