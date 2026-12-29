//! Home, the game's screens and those that prepare one.

use femtochess_core::preferences::{self, Opponent};
use femtochess_core::shakmaty::Color;
use femtochess_ui_model::PanelAction;
use femtochess_ui_model::{Command, RowSide, View, VintageItem, VintageRow, VintageTab};
use slint::ComponentHandle as _;

use super::{COLORS, Touches, action, row};
use crate::{
    ClockTouches, DeviceWindow, EngineMoveTouches, GameMenuTouches, GameTouches, GameWhoTouches,
    HomeTouches, InterruptedTouches, NewGameTouches, OpponentTouches, PositionSetupTouches,
    RestTouches, SetUpTouches, TalkTouches, VintageTouches,
};

pub(super) fn connect(d: &DeviceWindow, touches: &Touches) {
    let panel = d.global::<crate::PanelTouches>();
    panel.on_down(touches.pick(|i| Some(Command::Panel(PanelAction::Down(i)))));
    panel.on_up(touches.on(Command::Panel(PanelAction::Up)));
    panel.on_more(touches.on(Command::Panel(PanelAction::More)));
    panel.on_reset(touches.on(Command::Panel(PanelAction::Reset)));
    panel.on_close(touches.on(Command::Panel(PanelAction::Close)));
    home(d, touches);
    game(d, touches);
    new_game(d, touches);
    vintage(d, touches);
    position_setup(d, touches);
}

fn home(d: &DeviceWindow, touches: &Touches) {
    let home = d.global::<HomeTouches>();
    home.on_play(touches.on(Command::OpenNewGame));
    home.on_set_up_pieces(touches.on(Command::SetUpPieces));
    home.on_pick_tile(touches.pick_as_shown(|view, i| match view {
        View::Home(v) => v.tiles.get(i).filter(|t| t.enabled)?.command,
        _ => None,
    }));

    let set_up = d.global::<SetUpTouches>();
    set_up.on_back(touches.on(Command::Home));
    set_up.on_open_setup(touches.on(Command::OpenSetup));

    let rest = d.global::<RestTouches>();
    rest.on_wake(touches.on(Command::Wake));
    rest.on_set_by_hand(touches.on(Command::OpenSetTime));
}

fn game(d: &DeviceWindow, touches: &Touches) {
    let game = d.global::<GameTouches>();
    game.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Game(v) => action(&v.actions, i),
        _ => None,
    }));
    game.on_ask_who(touches.on(Command::AskWho));

    let talk = d.global::<TalkTouches>();
    talk.on_speak(touches.on(Command::Speak));
    talk.on_pick(touches.pick(|i| Some(Command::PickSaid(i))));

    let menu = d.global::<GameMenuTouches>();
    menu.on_close(touches.on(Command::CloseMore));
    menu.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::Game(v) => v.menu.get(i).map(|row| row.command),
        _ => None,
    }));

    let who = d.global::<GameWhoTouches>();
    who.on_close(touches.on(Command::CloseWho));
    who.on_played(touches.value(Command::WhoPlayed));

    let engine_move = d.global::<EngineMoveTouches>();
    engine_move.on_another(touches.as_shown(|view| match view {
        View::EngineMove(v) => v.another.as_ref().map(|a| a.command),
        _ => None,
    }));
    engine_move.on_undo(touches.as_shown(|view| match view {
        View::EngineMove(v) => v.undo.as_ref().map(|a| a.command),
        _ => Some(Command::Undo),
    }));

    let interrupted = d.global::<InterruptedTouches>();
    interrupted.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Interrupted(v) => action(&v.actions, i),
        _ => None,
    }));
}

fn new_game(d: &DeviceWindow, touches: &Touches) {
    let new_game = d.global::<NewGameTouches>();
    new_game.on_back(touches.on(Command::CloseNewGame));
    new_game.on_toggle_broadcast(touches.on(Command::ToggleBroadcast));
    new_game.on_open_settings(touches.on(Command::OpenSettings));
    new_game.on_open_lichess(touches.on(Command::OpenLichess));
    new_game.on_pick_opponent(touches.pick(|i| {
        let opponents = [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        if i == opponents.len() {
            return Some(Command::TwoPlayers);
        }
        opponents.get(i).map(|&o| Command::Opponent(o))
    }));
    new_game.on_pick_color(touches.pick(|i| COLORS.get(i).map(|&c| Command::Color(c))));
    new_game.on_open_clock(touches.on(Command::OpenClock));
    new_game.on_start(touches.on(Command::Start));

    let opponent = d.global::<OpponentTouches>();
    opponent.on_weaker(touches.on(Command::Weaker));
    opponent.on_stronger(touches.on(Command::Stronger));
    opponent.on_set_elo_fraction(touches.value(|fraction: f32| {
        let span = (preferences::ELO_MAX - preferences::ELO_MIN) as f32;
        let elo = preferences::ELO_MIN as f32 + fraction.clamp(0.0, 1.0) * span;
        Command::SetElo(elo as u32)
    }));
    opponent.on_open_picker(touches.on(Command::OpenVintagePicker));
    opponent.on_next_module(touches.on(Command::NextVintageModule));

    let clock = d.global::<ClockTouches>();
    clock.on_back(touches.on(Command::CloseClock));
    clock.on_pick_mode(touches.pick(|i| Some(Command::ClockMode(i))));
    clock.on_pick_clock(touches.pick(|i| Some(Command::PickClock(i))));
    clock.on_open_custom(touches.on(Command::OpenCustom));
}

fn vintage(d: &DeviceWindow, touches: &Touches) {
    let vintage = d.global::<VintageTouches>();
    vintage.on_back(touches.on(Command::CloseVintagePicker));
    vintage.on_pick_tab(touches.pick(|i| {
        let tabs = [VintageTab::Recent, VintageTab::Strength, VintageTab::Maker];
        tabs.get(i).map(|&t| Command::VintageTab(t))
    }));
    vintage.on_weaker(touches.on(Command::VintageWeaker));
    vintage.on_stronger(touches.on(Command::VintageStronger));
    vintage.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::Vintage(v) => row(&v.items, i),
        _ => None,
    }));
    vintage.on_touch_star(touches.pick_as_shown(|view, i| match view {
        View::Vintage(v) => match v.items.get(i)? {
            VintageItem::Row(VintageRow {
                side: RowSide::Star { command, .. },
                ..
            }) => Some(*command),
            _ => None,
        },
        _ => None,
    }));
}

fn position_setup(d: &DeviceWindow, touches: &Touches) {
    let setup = d.global::<PositionSetupTouches>();
    setup.on_back(touches.on(Command::CloseSetup));
    setup.on_pick_turn(touches.pick(|i| {
        let turn = if i == 0 { Color::White } else { Color::Black };
        Some(Command::SetupTurn(turn))
    }));
    setup.on_toggle_castling(touches.pick(|i| Some(Command::ToggleCastling(i))));
    setup.on_flip(touches.on(Command::FlipBoard));
    setup.on_start(touches.on(Command::StartFromSetup));
}
