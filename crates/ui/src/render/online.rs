//! Lichess's screens.

use femtochess_ui_model::{AiView, ChallengeView, LichessView, LobbyView, SeekingView, Tile};

use super::{choices, list, qr};
use crate::{AiData, ChallengeData, LichessData, LobbyData, SeekingData, TileData};

/// The sign-in code's side, in pixels at most.
const QR: usize = 208;
/// The quick pairings of the lobby's first row, the AI's levels of the first row.
const PAIRINGS: usize = 3;
const LEVELS: usize = 4;

impl From<&LichessView> for LichessData {
    fn from(v: &LichessView) -> LichessData {
        LichessData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            qr: qr::data(v.qr.as_ref(), QR),
            headline: v.headline.as_str().into(),
            text: v.text.as_str().into(),
            address: v.address.as_str().into(),
            has_action: v.action.is_some(),
            action: v.action.as_deref().unwrap_or_default().into(),
        }
    }
}

impl From<&Tile> for TileData {
    fn from(tile: &Tile) -> TileData {
        TileData {
            label: tile.label.as_str().into(),
            sub: tile.sub.as_str().into(),
            selected: false,
        }
    }
}

impl From<&LobbyView> for LobbyData {
    fn from(v: &LobbyView) -> LobbyData {
        let (top, bottom) = v.times.split_at(v.times.len().min(PAIRINGS));
        LobbyData {
            title: v.title.as_str().into(),
            user: v.user.as_str().into(),
            times_top: list(top, |tile| tile.into()),
            times_bottom: list(bottom, |tile| tile.into()),
            ai: (&v.ai).into(),
            modes: choices(&v.modes),
            note: v.note.as_str().into(),
            problem: v.problem,
        }
    }
}

impl From<&AiView> for AiData {
    fn from(v: &AiView) -> AiData {
        let (top, bottom) = v.levels.split_at(v.levels.len().min(LEVELS));
        AiData {
            title: v.title.as_str().into(),
            levels_top: choices(top),
            levels_bottom: choices(bottom),
            colors: choices(&v.colors),
            clock_label: v.clock_label.as_str().into(),
            time: v.time.as_str().into(),
            start: v.start.as_str().into(),
        }
    }
}

impl From<&SeekingView> for SeekingData {
    fn from(v: &SeekingView) -> SeekingData {
        SeekingData {
            title: v.title.as_str().into(),
            headline: v.headline.as_str().into(),
            detail: v.detail.as_str().into(),
            has_cancel: v.cancel.is_some(),
            cancel: v.cancel.as_deref().unwrap_or_default().into(),
        }
    }
}

impl From<&ChallengeView> for ChallengeData {
    fn from(v: &ChallengeView) -> ChallengeData {
        ChallengeData {
            title: v.title.as_str().into(),
            name: v.name.as_str().into(),
            rating: v.rating.as_str().into(),
            detail: v.detail.as_str().into(),
            color: v.color.as_str().into(),
            accept: v.accept.as_str().into(),
            decline: v.decline.as_str().into(),
        }
    }
}
