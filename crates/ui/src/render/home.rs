//! Out of a game: Home, its set-up screen, the clock at rest.

use femtochess_ui_model::{HomeView, Light as Lit, RestView, SetUpView, StatusBar};

use super::list;
use crate::{HomeData, HomeTileData, Light, RestData, SetUpData, StatusData};

impl From<&HomeView> for HomeData {
    fn from(v: &HomeView) -> HomeData {
        HomeData {
            bar: (&v.bar).into(),
            play: v.play.as_str().into(),
            opponent: v.opponent.as_str().into(),
            set_up: v.set_up.as_str().into(),
            can_set_up: v.can_set_up,
            notice: v.notice.as_str().into(),
            tiles: list(&v.tiles, |t| HomeTileData {
                label: t.label.as_str().into(),
                detail: t.detail.as_str().into(),
                enabled: t.enabled,
            }),
        }
    }
}

impl From<&SetUpView> for SetUpData {
    fn from(v: &SetUpView) -> SetUpData {
        SetUpData {
            title: v.title.as_str().into(),
            hint: v.hint.as_str().into(),
            button: v.button.as_str().into(),
        }
    }
}

impl From<&RestView> for RestData {
    fn from(v: &RestView) -> RestData {
        RestData {
            bar: (&v.bar).into(),
            time: v.time.as_str().into(),
            suffix: v.suffix.as_str().into(),
            date: v.date.as_str().into(),
            known: v.known,
            status: v.status.as_str().into(),
            hint: v.hint.as_str().into(),
            set_by_hand: v.set_by_hand.as_deref().unwrap_or_default().into(),
        }
    }
}

impl From<&StatusBar> for StatusData {
    fn from(bar: &StatusBar) -> StatusData {
        let light = |light| match light {
            Lit::Hidden => Light::Hidden,
            Lit::Off => Light::Off,
            Lit::On => Light::On,
        };
        StatusData {
            title: bar.title.as_str().into(),
            time: bar.time.as_str().into(),
            date: bar.date.as_str().into(),
            board: light(bar.board),
            wifi: light(bar.wifi),
            bluetooth: light(bar.bluetooth),
        }
    }
}
