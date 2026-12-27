//! The device's player choice, shared with the paired browser.

use femtochess_core::session::Session;

use crate::{Command, Language, SettingsRow, SettingsView, Ui, text};

/// Slots are append-only. A new name never moves the player's files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalPlayer {
    Member(PlayerId),
    Visitor,
}

impl LocalPlayer {
    pub const FIRST: Self = Self::Member(PlayerId(0));

    pub fn key(self) -> String {
        match self {
            Self::Member(id) => format!("p{}", id.0 + 1),
            Self::Visitor => "guest".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerStatus {
    Ready,
    Loading,
    Failed,
    Damaged,
}

#[derive(Clone, Debug)]
pub struct LocalPlayers {
    pub scores: Vec<Score>,
    pub names: Vec<String>,
    pub active: LocalPlayer,
    pub status: PlayerStatus,
    pub revision: u32,
}

impl LocalPlayers {
    pub fn at(&self, index: usize) -> Option<LocalPlayer> {
        match index.cmp(&self.names.len()) {
            std::cmp::Ordering::Less => Some(LocalPlayer::Member(PlayerId(index))),
            std::cmp::Ordering::Equal => Some(LocalPlayer::Visitor),
            std::cmp::Ordering::Greater => None,
        }
    }

    pub fn name(&self, player: LocalPlayer) -> Option<&str> {
        match player {
            LocalPlayer::Member(id) => self.names.get(id.0).map(String::as_str),
            LocalPlayer::Visitor => None,
        }
    }

    pub(crate) fn label(&self, lang: Language, player: LocalPlayer) -> String {
        match self.name(player) {
            Some(crate::rating::PLAYER) => text::you(lang),
            Some(name) => name.into(),
            None => text::guest(lang),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Score {
    pub elo: Option<u32>,
    pub games: u32,
}

impl Ui {
    /// The active estimate is live. Others are as they were when those players last played.
    pub fn player_score(&self, id: PlayerId) -> Score {
        if self
            .players
            .as_ref()
            .is_some_and(|p| p.active == LocalPlayer::Member(id))
        {
            Score {
                elo: self.estimate().elo(),
                games: self.estimate().games,
            }
        } else {
            self.players
                .as_ref()
                .and_then(|list| list.scores.get(id.0))
                .copied()
                .unwrap_or_default()
        }
    }

    pub fn local_players(&self) -> Option<&LocalPlayers> {
        self.players.as_ref()
    }

    pub fn visitor(&self) -> bool {
        self.players
            .as_ref()
            .is_some_and(|p| p.active == LocalPlayer::Visitor)
    }

    pub(crate) fn set_players(&mut self, mut players: LocalPlayers) {
        let old = self
            .players
            .as_ref()
            .map_or(LocalPlayer::FIRST, |p| p.active);
        if old != players.active
            || self.players.as_ref().and_then(|list| list.name(old)) != players.name(players.active)
        {
            self.sharing.clear_player();
        }
        if old != players.active {
            players.scores.resize(players.names.len(), Score::default());
            if self.players.is_some()
                && let LocalPlayer::Member(id) = old
            {
                let score = self.player_score(id);
                if let Some(saved) = players.scores.get_mut(id.0) {
                    *saved = score;
                }
            }
            // The previous game's attribution and rating must not follow the player.
            self.rating = femtochess_core::standing::Standing::default();
            self.rating
                .set_guest(players.active == LocalPlayer::Visitor);
            self.stack.games = None;
        }
        self.players = Some(players);
    }

    pub fn can_select_player(&self, session: &Session) -> bool {
        self.can_restore(session)
            && !self.sharing.visible()
            && self.stack.games.is_none()
            && !session.replaying()
            && !session.remote()
            && !session.watching()
            && self
                .players
                .as_ref()
                .is_some_and(|p| matches!(p.status, PlayerStatus::Ready | PlayerStatus::Failed))
    }

    pub(crate) fn players_view(&self, session: &Session) -> SettingsView {
        let lang = self.language();
        let mut rows = Vec::new();
        if let Some(list) = &self.players {
            for i in 0..=list.names.len() {
                let Some(player) = list.at(i) else { continue };
                let active = player == list.active;
                let enabled = self.can_select_player(session);
                let value = match list.status {
                    PlayerStatus::Loading => text::player_loading(lang),
                    PlayerStatus::Damaged | PlayerStatus::Failed if active => {
                        text::profile_failed(lang)
                    }
                    _ if !enabled => text::player_locked(lang),
                    _ if active => text::player_active(lang),
                    _ if player == LocalPlayer::Visitor => text::temporary_guest(lang),
                    _ => String::new(),
                };
                let mut row =
                    SettingsRow::new(list.label(lang, player), value, Command::PickPlayer(i));
                if let LocalPlayer::Member(id) = player {
                    let score = self.player_score(id);
                    if let Some(elo) = score.elo {
                        row.hint = format!("{elo} · {}", text::rating_games(lang, score.games));
                    }
                }
                row.enabled = enabled && !active;
                rows.push(row);
            }
        }
        SettingsView {
            title: text::local_player(lang),
            rows,
        }
    }
}
