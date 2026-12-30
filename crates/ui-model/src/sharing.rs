//! Sending a local game is opt-in. The account and local player must still match when
//! consent is used. Dismissing an upload does not retry or publish the game again.

use femtochess_core::{pgn::TimeTags, record::Record, session::Session};
use femtochess_lichess::share::{Link, RequestId, Submission};
use serde::{Deserialize, Serialize};

mod live;
pub use live::BroadcastStatus;

use crate::{
    Account, Applied, Command, Failure, Language, LichessView, OnlineRequest, PlayerStatus, Qr,
    SettingsRow, SettingsView, Ui, navigation::Touch, rating::GUEST, text,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShareMode {
    #[default]
    Never,
    Ask,
    Always,
}

impl ShareMode {
    fn label(self, lang: Language) -> String {
        lang.text(match self {
            Self::Never => "never",
            Self::Ask => "share-ask",
            Self::Always => "share-always",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareSetting {
    pub player: String,
    pub account: String,
    pub mode: ShareMode,
}

#[derive(Clone, Copy, Debug)]
pub enum ReadError {
    Unavailable,
    Invalid,
}

#[derive(Debug)]
pub enum ShareNews {
    AuthoriseBroadcast,
    PrepareBroadcast {
        title: String,
        round: String,
        delay_seconds: u16,
    },
    Publish(String),
    StopBroadcast,
    Preference(ShareSetting),
    NotSaved,
    Finished(String),
}

#[derive(Clone, Debug, Default)]
enum Dialog {
    Authorise,
    Broadcast(live::Plan),
    BroadcastLink {
        address: String,
        qr: Option<Qr>,
    },
    #[default]
    Closed,
    Enable(ShareSetting),
    Confirm {
        submission: Submission,
        summary: String,
    },
    Sending(RequestId),
    Sent {
        link: Link,
        qr: Option<Qr>,
    },
    Failed(Failure),
    ReadFailed(ReadError),
    NotSaved,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Sharing {
    live: live::Stage,
    preference: Option<ShareSetting>,
    dialog: Dialog,
    next: RequestId,
}

impl Sharing {
    pub(crate) fn clear_player(&mut self) {
        self.stop_broadcast();
        self.preference = None;
        self.dialog = Dialog::Closed;
    }

    fn send(&mut self, applied: &mut Applied, submission: Submission) -> Dialog {
        let id = self.next;
        self.next = RequestId(id.0.wrapping_add(1));
        applied.online.push(OnlineRequest::Share { id, submission });
        Dialog::Sending(id)
    }

    pub(crate) fn visible(&self) -> bool {
        !matches!(self.dialog, Dialog::Closed)
    }
}

impl Ui {
    pub(crate) fn share_identity(&self) -> Option<(&str, &str)> {
        let Account::SignedIn { user } = &self.lichess.account else {
            return None;
        };
        let list = self.players.as_ref()?;
        if list.status != PlayerStatus::Ready || user.is_empty() {
            return None;
        }
        Some((list.name(list.active)?, user))
    }

    pub fn share_mode(&self) -> ShareMode {
        if let Some((player, account)) = self.share_identity()
            && let Some(choice) = &self.sharing.preference
            && choice.account == account
            && choice.player == player
        {
            return choice.mode;
        }
        ShareMode::Never
    }

    pub(crate) fn share_row(&self) -> Option<SettingsRow> {
        self.share_identity()?;
        let lang = self.language();
        Some(SettingsRow::new(
            lang.text("share-title"),
            self.share_mode().label(lang),
            Command::OpenSharing,
        ))
    }

    pub(crate) fn sharing_settings(&self) -> SettingsView {
        let lang = self.language();
        let identity = self.share_identity();
        let mut rows: Vec<_> = [ShareMode::Never, ShareMode::Ask, ShareMode::Always]
            .into_iter()
            .map(|mode| {
                let value = if self.share_mode() == mode {
                    text::player_active(lang)
                } else {
                    String::new()
                };
                let mut row =
                    SettingsRow::new(mode.label(lang), value, Command::ChooseSharing(mode));
                row.enabled = identity.is_some() && self.share_mode() != mode;
                if mode == ShareMode::Always {
                    row.hint = lang.text("share-includes");
                }
                row
            })
            .collect();
        rows.push(SettingsRow::new(
            lang.text("broadcast-sign-in"),
            text::LICHESS.into(),
            Command::AuthoriseBroadcast,
        ));
        SettingsView {
            title: lang.text("share-title"),
            rows,
        }
    }

    pub(crate) fn choose_sharing(&mut self, mode: ShareMode, applied: &mut Applied) {
        let Some((player, account)) = self.share_identity() else {
            return;
        };
        let choice = ShareSetting {
            player: player.into(),
            account: account.into(),
            mode,
        };
        match mode {
            ShareMode::Always => self.sharing.dialog = Dialog::Enable(choice),
            ShareMode::Never | ShareMode::Ask => applied.sharing = Some(choice),
        }
    }

    pub(crate) fn can_share_record(&self, record: &Record) -> bool {
        self.share_identity().is_some()
            && record.complete
            && record.result != "*"
            && record.game.ply_count() > 0
            && record.tags.site == crate::LOCAL_SITE
            && record.tags.engine.is_some()
            && record.tags.white != GUEST
            && record.tags.black != GUEST
    }

    pub(crate) fn offer_saved(&mut self, answer: Result<String, ReadError>) {
        self.sharing.dialog = match answer {
            Ok(pgn) => self.prompt(pgn),
            Err(error) => Dialog::ReadFailed(error),
        };
    }

    fn prompt(&self, pgn: String) -> Dialog {
        let Some((_, account)) = self.share_identity() else {
            return Dialog::Closed;
        };
        let Some(game) = Record::read(pgn.as_bytes()).filter(|r| self.can_share_record(r)) else {
            return Dialog::ReadFailed(ReadError::Invalid);
        };
        let clock = match game.tags.time_control {
            Some(TimeTags::Shared(control)) => control,
            Some(TimeTags::Separate { white, black }) => {
                format!("{} · {white} / {black}", text::odds_label(self.language()))
            }
            None => "–".to_owned(),
        };
        let summary = format!(
            "{} – {} · {}\n{} · {}",
            game.tags.white,
            game.tags.black,
            game.result,
            self.language().format(
                "share-moves",
                &[("n", (game.game.ply_count().div_ceil(2) as u32).into())]
            ),
            clock
        );
        Dialog::Confirm {
            submission: Submission {
                account: account.into(),
                pgn,
            },
            summary,
        }
    }

    pub(crate) fn share_news(&mut self, news: ShareNews, session: &Session) -> Applied {
        let mut applied = Applied::default();
        match news {
            ShareNews::StopBroadcast => self.sharing.stop_broadcast(),
            ShareNews::AuthoriseBroadcast => self.sharing.dialog = Dialog::Authorise,
            ShareNews::PrepareBroadcast {
                title,
                round,
                delay_seconds,
            } => {
                self.offer_broadcast(session, title, round, delay_seconds);
            }
            ShareNews::Publish(pgn) => self.publish(session, pgn, &mut applied),
            ShareNews::Preference(choice) => self.sharing.preference = Some(choice),
            ShareNews::NotSaved => self.sharing.dialog = Dialog::NotSaved,
            ShareNews::Finished(pgn) => {
                if self.sharing.visible()
                    || self.guest_plays(session)
                    || session.remote()
                    || session.watching()
                    || session.replaying()
                    || self.game_in_progress(session)
                {
                    return applied;
                }
                self.sharing.dialog = match self.share_mode() {
                    ShareMode::Never => Dialog::Closed,
                    ShareMode::Ask => self.prompt(pgn),
                    ShareMode::Always => match self.prompt(pgn) {
                        Dialog::Confirm { submission, .. } => {
                            self.sharing.send(&mut applied, submission)
                        }
                        other => other,
                    },
                };
            }
        }
        applied
    }

    pub(crate) fn share_result(&mut self, id: RequestId, result: Result<Link, Failure>) {
        if matches!(self.sharing.dialog, Dialog::Sending(waiting) if id == waiting) {
            self.sharing.dialog = match result {
                Ok(link) => Dialog::Sent {
                    qr: Qr::new(link.url()),
                    link,
                },
                Err(failure) => Dialog::Failed(failure),
            };
        }
    }

    pub(crate) fn share_touch(&mut self, confirm: bool, touch: &mut Touch<'_>) {
        let dialog = std::mem::take(&mut self.sharing.dialog);
        if !confirm
            || (self.game_in_progress(touch.session)
                && !matches!(dialog, Dialog::BroadcastLink { .. }))
        {
            return;
        }
        let identity = self.share_identity();
        match dialog {
            Dialog::Authorise => {
                self.stack.lichess = Some(crate::online::LichessPage::Account);
                touch
                    .applied
                    .online
                    .push(OnlineRequest::SignInBroadcast(self.language()));
            }
            Dialog::Broadcast(plan) => {
                self.start_broadcast(plan, touch.session, &mut touch.applied);
            }
            Dialog::BroadcastLink { .. } => self.sharing.stop_broadcast(),
            Dialog::Enable(choice) if identity == Some((&choice.player, &choice.account)) => {
                touch.applied.sharing = Some(choice);
            }
            Dialog::Confirm { submission, .. }
                if identity.is_some_and(|(_, account)| account == submission.account) =>
            {
                self.sharing.dialog = self.sharing.send(&mut touch.applied, submission);
            }
            Dialog::Confirm { .. } | Dialog::Enable(_) => {
                self.sharing.dialog = Dialog::Failed(Failure::Denied);
            }
            other => self.sharing.dialog = other,
        }
    }

    pub(crate) fn sharing_view(&self, session: &Session) -> Option<LichessView> {
        if !self.sharing.visible()
            || (self.game_in_progress(session)
                && !matches!(self.sharing.dialog, Dialog::BroadcastLink { .. }))
            || self.phone_mode()
        {
            return None;
        }
        let lang = self.language();
        let mut view = LichessView {
            title: lang.text("share-title"),
            status: String::new(),
            qr: None,
            headline: String::new(),
            text: String::new(),
            address: String::new(),
            action: None,
        };
        match &self.sharing.dialog {
            Dialog::Authorise => {
                view.headline = lang.text("broadcast-sign-in");
                view.text = lang.text("broadcast-scope");
                view.action = Some(text::sign_in(lang));
            }
            Dialog::Broadcast(plan) => {
                view.headline = lang.text("broadcast-live");
                view.text = plan.summary(lang);
                view.action = Some(lang.text("broadcast-start"));
            }
            Dialog::BroadcastLink { address, qr } => {
                view.headline = lang.text("broadcast-live");
                view.address.clone_from(address);
                view.qr.clone_from(qr);
                view.action = Some(lang.text("broadcast-stop"));
            }
            Dialog::Closed => return None,
            Dialog::Enable(choice) => {
                view.headline = lang.text("share-enable");
                view.text = format!(
                    "{} → @{}\n{}",
                    choice.player,
                    choice.account,
                    lang.text("share-warning")
                );
                view.action = Some(lang.text("share-always"));
            }
            Dialog::Confirm {
                submission,
                summary,
            } => {
                view.headline = lang.text("share-confirm");
                view.text = format!(
                    "{summary}\n@{}\n{}",
                    submission.account,
                    lang.text("share-warning")
                );
                view.action = Some(lang.text("share-send"));
            }
            Dialog::Sending(_) => view.headline = lang.text("share-sending"),
            Dialog::Sent { link, qr } => {
                view.headline = lang.text("share-sent");
                view.address = link.url().into();
                view.qr.clone_from(qr);
            }
            Dialog::Failed(failure) => view.text = text::failure(lang, failure),
            Dialog::ReadFailed(ReadError::Invalid) => view.text = lang.text("share-invalid"),
            Dialog::ReadFailed(ReadError::Unavailable) => {
                view.text = lang.text("share-unavailable");
            }
            Dialog::NotSaved => view.text = lang.text("share-not-saved"),
        }
        Some(view)
    }
}
