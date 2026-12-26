//! Lichess's screens.

use femtochess_ui_model::Command;
use slint::ComponentHandle as _;

use super::{COLORS, Touches};
use crate::{
    AiTouches, ChallengeTouches, DeviceWindow, LichessTouches, LobbyTouches, SeekingTouches,
};

pub(super) fn connect(d: &DeviceWindow, touches: &Touches) {
    let lichess = d.global::<LichessTouches>();
    lichess.on_back(touches.on(Command::CloseLichess));
    lichess.on_act(touches.on(Command::LichessAction));

    let lobby = d.global::<LobbyTouches>();
    lobby.on_back(touches.on(Command::CloseLichess));
    lobby.on_open_account(touches.on(Command::OpenLichessAccount));
    lobby.on_seek(touches.pick(|i| Some(Command::Seek(i))));
    lobby.on_open_ai(touches.on(Command::OpenAi));
    lobby.on_toggle_rated(touches.on(Command::ToggleRated));

    let ai = d.global::<AiTouches>();
    ai.on_back(touches.on(Command::CloseLichess));
    ai.on_pick_level(touches.pick(|level| Some(Command::AiLevel(u8::try_from(level).ok()?))));
    ai.on_pick_color(touches.pick(|i| COLORS.get(i).map(|&c| Command::AiColor(c))));
    ai.on_next_time(touches.on(Command::NextAiTime));
    ai.on_start(touches.on(Command::StartAi));

    let seeking = d.global::<SeekingTouches>();
    seeking.on_cancel(touches.on(Command::CancelSeek));

    let challenge = d.global::<ChallengeTouches>();
    challenge.on_back(touches.on(Command::CloseLichess));
    challenge.on_accept(touches.on(Command::AcceptChallenge));
    challenge.on_decline(touches.on(Command::DeclineChallenge));
}
