//! The settings' screens, and the voice recorder's.

use femtochess_core::preferences::{SoundLevel, Speak};
use femtochess_ui_model::{Command, Region, TimeField, View, VoiceTouch};
use slint::ComponentHandle as _;

use super::{Touches, action, index, row};
use crate::{
    BooksTouches, DeviceWindow, RatingTouches, SetValueTouches, SettingsTouches, SoundTouches,
    TimeZonesTouches, UpdatesTouches, VoiceTouches, WifiTouches,
};

pub(super) fn connect(d: &DeviceWindow, touches: &Touches) {
    lists(d, touches);
    time(d, touches);
    rating(d, touches);
    voice(d, touches);
}

fn lists(d: &DeviceWindow, touches: &Touches) {
    let settings = d.global::<SettingsTouches>();
    settings.on_back(touches.on(Command::CloseSettings));
    settings.on_key(
        touches.pick(|i| Some(Command::Profile(femtochess_ui_model::ProfileTouch::Key(i)))),
    );
    settings.on_name_action(touches.pick_as_shown(|view, i| match view {
        View::ProfileName(v) => action(&v.actions, i),
        _ => None,
    }));
    settings.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::Settings(v) => v.rows.get(i).map(|r| r.command),
        _ => None,
    }));

    let sound = d.global::<SoundTouches>();
    sound.on_back(touches.on(Command::CloseSettings));
    sound.on_try_voice(touches.on(Command::TryVoice));
    sound.on_pick_sounds(touches.pick(|i| {
        let levels = [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All];
        levels.get(i).map(|&l| Command::SetSound(l))
    }));
    sound.on_pick_speak(touches.pick(|i| {
        let speak = if i == 0 { Speak::Opponent } else { Speak::Both };
        Some(Command::SetSpeak(speak))
    }));

    let books = d.global::<BooksTouches>();
    books.on_back(touches.on(Command::CloseSettings));
    books.on_pick_page(touches.pick(|i| Some(Command::BooksPage(i))));
    books.on_pick_book(touches.pick(|i| Some(Command::PickBook(i))));

    let wifi = d.global::<WifiTouches>();
    wifi.on_pick_theme(touches.pick(|i| Some(Command::PickWebTheme(i))));
    wifi.on_back(touches.on(Command::CloseSettings));
    wifi.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Wifi(v) => action(&v.actions, i),
        _ => None,
    }));

    let updates = d.global::<UpdatesTouches>();
    updates.on_back(touches.on(Command::CloseSettings));
    updates.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::Updates(v) => v.rows.get(i)?.command,
        _ => None,
    }));
    updates.on_pick_action(touches.pick_as_shown(|view, i| match view {
        View::Updates(v) => action(&v.actions, i),
        _ => None,
    }));
}

fn time(d: &DeviceWindow, touches: &Touches) {
    let zones = d.global::<TimeZonesTouches>();
    zones.on_back(touches.on(Command::CloseSettings));
    zones.on_pick_region(touches.pick(|i| {
        let region = Region::ALL.get(i);
        region.map(|&r| Command::TimeZoneRegion(r))
    }));
    zones.on_pick_row(touches.pick_as_shown(|view, i| match view {
        View::TimeZones(v) => row(&v.items, i),
        _ => None,
    }));

    // A value set field by field: the player's own clock, or the time.
    let value = d.global::<SetValueTouches>();
    value.on_back(touches.as_shown(|view| {
        Some(match view {
            View::Custom(_) => Command::CloseCustom,
            _ => Command::CloseSettings,
        })
    }));
    value.on_pick_field(touches.pick_as_shown(|view, i| match view {
        View::Custom(v) => v.commands.get(i).copied(),
        _ => TimeField::ALL.get(i).map(|&f| Command::TimeField(f)),
    }));
    value.on_down(touches.as_shown(|view| {
        Some(match view {
            View::Custom(_) => Command::CustomDown,
            _ => Command::TimeDown,
        })
    }));
    value.on_up(touches.as_shown(|view| {
        Some(match view {
            View::Custom(_) => Command::CustomUp,
            _ => Command::TimeUp,
        })
    }));
    value.on_save(touches.as_shown(|view| {
        Some(match view {
            View::Custom(_) => Command::UseCustom,
            _ => Command::SaveTime,
        })
    }));
}

fn rating(d: &DeviceWindow, touches: &Touches) {
    let rating = d.global::<RatingTouches>();
    rating.on_back(touches.on(Command::CloseSettings));
    rating.on_start_over(touches.on(Command::StartRatingOver));
    rating.on_pick_source(touches.pick_as_shown(|view, i| match view {
        View::Rating(v) => v.choices[0].commands.get(i).copied(),
        _ => None,
    }));
    rating.on_pick_maia(touches.pick_as_shown(|view, i| match view {
        View::Rating(v) => v.choices[1].commands.get(i).copied(),
        _ => None,
    }));
    rating.on_down(touches.on(Command::RatingDown));
    rating.on_up(touches.on(Command::RatingUp));
}

fn voice(d: &DeviceWindow, touches: &Touches) {
    let voice = d.global::<VoiceTouches>();
    voice.on_back(touches.on(Command::Voice(VoiceTouch::Back)));
    voice.on_go_on(touches.on(Command::Voice(VoiceTouch::Main)));
    voice.on_toggle(touches.on(Command::Voice(VoiceTouch::Switch)));
    voice.on_listen(touches.pick(|i| Some(Command::Voice(VoiceTouch::Listen(i)))));
    voice.on_pick_action(touches.pick(|i| Some(Command::Voice(VoiceTouch::Bar(i)))));
    let run = touches.run.clone();
    voice.on_choose(move |row, i| {
        if let (Some(row), Some(i)) = (index(row), index(i)) {
            run(Command::Voice(VoiceTouch::Choose(row, i)));
        }
    });
}
