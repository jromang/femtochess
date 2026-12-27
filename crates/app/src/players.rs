//! Player slots are permanent. The first uses the single-player card in place, so a power cut
//! cannot leave a half-moved library and old backups still have the same paths.

use crate::{App, kept::Reading, records::Records, screens::Screens};
use femtochess_core::{estimate, puzzle, repertoire};
use femtochess_platform::{Files, ThreadClass};
use femtochess_storage::{FolderFiles, Storage};
use femtochess_ui_model::{HostEvent, LocalPlayer, LocalPlayers, PlayerId, PlayerStatus, Restored};
use femtochess_web::{
    Outcome,
    api::{self, Reply, WebError},
};
use log::warn;
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) const LIMIT: usize = 16;
const LIST: &str = "config/players.json";
const ACTIVE: &str = "player";

pub(super) enum Change {
    Select(String),
    Add(String),
    Rename(String),
}

struct Loaded {
    players: LocalPlayers,
    files: Option<FolderFiles>,
    rating: estimate::Estimate,
    puzzles: puzzle::Progress,
    openings: repertoire::Progress,
    damaged: Vec<String>,
}

#[derive(Debug)]
pub(super) struct Pending(Receiver<Result<Box<Loaded>, WebError>>);

fn directory(player: LocalPlayer) -> Option<String> {
    (player != LocalPlayer::FIRST).then(|| format!("players/{}", player.key()))
}

fn tree(card: &FolderFiles, player: LocalPlayer) -> Result<FolderFiles, WebError> {
    let files = match directory(player) {
        Some(dir) => card.beneath(&dir)?,
        None => card.clone(),
    };
    for folder in ["config", crate::games::DIR, repertoire::DIR] {
        files.folder(folder)?;
    }
    Ok(files)
}

fn name(label: &str, others: &[String]) -> Result<String, WebError> {
    let label = label.trim();
    if label.is_empty()
        || label.chars().count() > 32
        || label.chars().any(char::is_control)
        || label.contains(['"', '\\', '[', ']'])
        || ["guest", "player", "invité", "gast", "ospite", "invitado"]
            .contains(&label.to_lowercase().as_str())
    {
        return Err(WebError::InvalidPlayerName);
    }
    if others
        .iter()
        .any(|other| other.to_lowercase() == label.to_lowercase())
    {
        return Err(WebError::NameTaken);
    }
    Ok(label.to_owned())
}

fn roster(card: &mut FolderFiles) -> Result<Vec<String>, WebError> {
    card.folder("config")?;
    if !card.settle(LIST)? {
        return Ok(vec!["Player".into()]);
    }
    if !card.is_plain_or_free(LIST) {
        return Err(WebError::InvalidRecord);
    }
    let bytes = femtochess_bounded::read_whole(card.open(LIST)?, LIST, 4096).map_err(|e| {
        warn!("{LIST}: {e}");
        WebError::InvalidRecord
    })?;
    let names: Vec<String> = serde_json::from_slice(&bytes).map_err(|e| {
        warn!("{LIST}: {e}");
        WebError::InvalidRecord
    })?;
    if names.is_empty() || names.len() > LIMIT {
        return Err(WebError::InvalidRecord);
    }
    for (i, label) in names.iter().enumerate() {
        if i == 0 && label == "Player" {
            continue;
        }
        if name(label, &names[..i])? != *label {
            return Err(WebError::InvalidRecord);
        }
    }
    Ok(names)
}

fn member(list: &LocalPlayers, key: &str) -> Option<LocalPlayer> {
    (0..list.names.len())
        .map(|i| LocalPlayer::Member(PlayerId(i)))
        .find(|p| p.key() == key)
}

pub(super) fn start(records: &mut Records, screens: &mut Screens, reading: &mut Reading) {
    if !records.writes() {
        return;
    }
    let (names, status) = match roster(records.files_mut()) {
        Ok(names) => (names, PlayerStatus::Ready),
        Err(e) => {
            warn!("{LIST} left untouched: {e}");
            (vec!["Player".into()], PlayerStatus::Damaged)
        }
    };
    let mut list = LocalPlayers {
        scores: Vec::new(),
        names,
        status,
        active: LocalPlayer::FIRST,
        revision: 0,
    };
    if let Some(key) = records.recall(ACTIVE)
        && let Some(player) = member(&list, &key)
        && player != LocalPlayer::FIRST
    {
        match tree(records.files(), player) {
            Ok(files) => {
                reading.use_files(files.clone());
                records.select(Some(files));
                list.active = player;
            }
            Err(e) => {
                warn!("player {key} unavailable: {e}");
                list.status = PlayerStatus::Damaged;
            }
        }
    }
    for i in 0..list.names.len() {
        let player = LocalPlayer::Member(PlayerId(i));
        let mut score = femtochess_ui_model::PlayerScore::default();
        if player != list.active {
            match tree(records.files(), player) {
                Ok(files) => {
                    let mut other = Reading::new(files, true);
                    if let Some(estimate) =
                        other.read(estimate::PATH, estimate::Estimate::from_toml)
                    {
                        score.elo = estimate.elo();
                        score.games = estimate.games;
                    }
                }
                Err(error) => warn!("{}: {error}", player.key()),
            }
        }
        list.scores.push(score);
    }
    let choice = share_setting(records, list.active);
    screens.tell(HostEvent::Players(list));
    if let Some(news) = choice {
        screens.tell(HostEvent::Sharing(news));
    }
}

pub(super) fn share_key(player: LocalPlayer) -> String {
    format!("share.{}", player.key())
}

fn share_setting(records: &Records, player: LocalPlayer) -> Option<femtochess_ui_model::ShareNews> {
    let value = records.recall(&share_key(player))?;
    match serde_json::from_str(&value) {
        Ok(choice) => Some(femtochess_ui_model::ShareNews::Preference(choice)),
        Err(error) => {
            warn!("ignoring unreadable sharing preference: {error}");
            None
        }
    }
}

fn updated(list: &mut LocalPlayers, change: Change) -> Result<(), WebError> {
    match change {
        Change::Select(key) => {
            list.active = if key == LocalPlayer::Visitor.key() {
                LocalPlayer::Visitor
            } else {
                member(list, &key).ok_or(WebError::NotOffered)?
            };
        }
        Change::Add(label) => {
            if list.names.len() >= LIMIT {
                return Err(WebError::TooManyPlayers);
            }
            let label = name(&label, &list.names)?;
            list.active = LocalPlayer::Member(PlayerId(list.names.len()));
            list.names.push(label);
        }
        Change::Rename(label) => {
            let LocalPlayer::Member(id) = list.active else {
                return Err(WebError::TemporaryGuest);
            };
            let next = name(&label, &list.names)?;
            *list.names.get_mut(id.0).ok_or(WebError::NotOffered)? = next;
        }
    }
    Ok(())
}

fn load(
    mut card: FolderFiles,
    players: LocalPlayers,
    save: bool,
    guess: u32,
) -> Result<Box<Loaded>, WebError> {
    let mut loaded = Box::new(Loaded {
        players,
        files: None,
        rating: estimate::Estimate::default(),
        puzzles: puzzle::Progress::new(guess),
        openings: repertoire::Progress::default(),
        damaged: Vec::new(),
    });
    let player = loaded.players.active;
    if player != LocalPlayer::Visitor {
        let files = tree(&card, player)?;
        let mut read = Reading::new(files.clone(), false);
        loaded.rating = read
            .read(estimate::PATH, estimate::Estimate::from_toml)
            .unwrap_or_default();
        if let Some(p) = read.read(puzzle::PATH, |t| puzzle::Progress::from_toml(t, guess)) {
            loaded.puzzles = p;
        }
        loaded.openings = read
            .read(repertoire::PATH, repertoire::Progress::from_toml)
            .unwrap_or_default();
        loaded.damaged = read.kept_aside;
        loaded.files = Some(files);
    }
    if save {
        let bytes = serde_json::to_vec(&loaded.players.names).map_err(|e| {
            warn!("players: {e}");
            WebError::InvalidRecord
        })?;
        card.write_atomic(LIST, &bytes)?;
    }
    Ok(loaded)
}

impl App {
    pub(super) fn player_tag(&self) -> Option<String> {
        self.ui
            .local_players()
            .map(|list| format!("{}.{}", list.active.key(), list.revision))
    }

    pub(super) fn player_directory(&self, current: Option<&str>) -> Outcome {
        let Some(list) = self.ui.local_players() else {
            return Err(WebError::NoCard);
        };
        if current != self.player_tag().as_deref()
            && !(current.is_none() && list.active == LocalPlayer::FIRST && list.revision == 0)
        {
            return Err(WebError::StalePlayer);
        }
        if self.ui.visitor() {
            return Err(WebError::TemporaryGuest);
        }
        if self.player_change.is_some() {
            return Err(WebError::BoardBusy);
        }
        Ok(Reply::Directory(directory(list.active)))
    }

    pub(super) fn player_choices(&self) -> Vec<api::PlayerChoice> {
        let Some(list) = self.ui.local_players() else {
            return Vec::new();
        };
        list.names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let id = PlayerId(i);
                let score = self.ui.player_score(id);
                api::PlayerChoice {
                    id: LocalPlayer::Member(id).key(),
                    name: name.clone(),
                    games: score.games,
                    elo: score.elo,
                }
            })
            .collect()
    }

    pub(super) fn player_status(&self) -> api::PlayerStatus {
        use api::PlayerStatus as Status;
        match self.ui.local_players().map(|l| l.status) {
            Some(PlayerStatus::Loading) => Status::Loading,
            Some(PlayerStatus::Damaged) => Status::Damaged,
            Some(PlayerStatus::Failed) => Status::Failed,
            Some(PlayerStatus::Ready) if self.ui.can_select_player(&self.session) => Status::Ready,
            _ => Status::Locked,
        }
    }

    pub(super) fn pick_player(&mut self, player: LocalPlayer) {
        if let Some(tag) = self.player_tag()
            && let Err(error) = self.change_player(&tag, Change::Select(player.key()))
        {
            warn!("player selection: {error}");
        }
    }

    pub(super) fn change_player(&mut self, current: &str, change: Change) -> Outcome {
        self.may_change_progress()?;
        if !self.ui.can_select_player(&self.session) || self.player_change.is_some() {
            return Err(WebError::BoardBusy);
        }
        if self.player_tag().as_deref() != Some(current) {
            return Err(WebError::StalePlayer);
        }
        let mut list = self.ui.local_players().ok_or(WebError::NoCard)?.clone();
        let mut next = list.clone();
        updated(&mut next, change)?;
        let save = next.names != list.names;
        if !save && next.active == list.active {
            return Ok(Reply::Done);
        }
        let card = self.records.files().clone();
        let guess = self.ui.first_guess();
        let (send, receive) = mpsc::sync_channel(1);
        self.threads.spawn(
            ThreadClass::Load,
            Box::new(move || {
                if send.send(load(card, next, save, guess)).is_err() {
                    warn!("application closed during player selection");
                }
            }),
        )?;
        self.player_change = Some(Pending(receive));
        list.status = PlayerStatus::Loading;
        self.tell(HostEvent::Players(list));
        Ok(Reply::Done)
    }

    pub(super) fn poll_player(&mut self) {
        let Some(pending) = &self.player_change else {
            return;
        };
        let result = match pending.0.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(WebError::CardFailed),
        };
        self.player_change = None;
        let Some(mut list) = self.ui.local_players().cloned() else {
            return;
        };
        list.revision = list.revision.wrapping_add(1);
        list.status = PlayerStatus::Failed;
        match result {
            Err(error) => warn!("player change: {error}"),
            Ok(mut loaded) => {
                list.names = loaded.players.names;
                let next = loaded.players.active;
                if self.may_change_progress().is_ok()
                    && !self.session.replaying()
                    && !self.session.watching()
                {
                    let remembered = match next {
                        LocalPlayer::Visitor => Ok(()),
                        LocalPlayer::Member(_) => self.records.remember(ACTIVE, &next.key()),
                    };
                    match remembered {
                        Err(e) => warn!("could not remember the player: {e}"),
                        Ok(()) => {
                            list.status = PlayerStatus::Ready;
                            if list.active != next {
                                list.active = next;
                                self.records.select(loaded.files.take());
                                self.tell(HostEvent::Players(list));
                                if let Some(news) = share_setting(&self.records, next) {
                                    self.tell(HostEvent::Sharing(news));
                                }
                                self.tell(HostEvent::Restored(Restored::Rating(loaded.rating)));
                                self.tell(HostEvent::Restored(Restored::Puzzles(loaded.puzzles)));
                                self.tell(HostEvent::Restored(Restored::Openings(loaded.openings)));
                                self.card.training = None;
                                self.apply_maia();
                                if !loaded.damaged.is_empty() {
                                    self.tell(HostEvent::Damaged(loaded.damaged));
                                }
                                return;
                            }
                        }
                    }
                }
            }
        }
        self.tell(HostEvent::Players(list));
    }
}
