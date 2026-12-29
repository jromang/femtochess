//! A game: what it starts from, its screens, the phone app's.

use crate::{PanelData, PanelKey};
use femtochess_ui_model::{
    ClockTile, ClockView, CustomView, EngineMoveView, FixView, GameView, InterruptedView, MenuIcon,
    NewGameView, PhoneView, PlayerLine, SetTimeView, SetupView, TalkView, VintageView, WhoView,
};
use femtochess_ui_model::{PanelDisplay, PanelView};
use slint::ModelRc;

use super::board::fixes;
use super::{actions, choice, choices, chosen, count, items, kept, list};
use crate::{
    ClockData, DeviceWindow, EngineMoveData, FixBoardData, GameData, GameWhoData, InterruptedData,
    MachineData, MaiaLevelData, MenuPicture, MenuRowData, NewGameData, OpponentKind, PhoneAppData,
    PlayerData, PositionSetupData, ProgramData, SetValueData, SwitchState, TalkData, TalkKind,
    TileData, TileRowData, VintageMakerData, VintageTabsData, VintageVersionsData,
};

/// The game, whose clocks tick: what did not change is not drawn again.
pub(super) fn show_game(d: &DeviceWindow, v: &GameView) {
    let told = v.rating.as_ref();
    d.set_game(GameData {
        caption: v.caption.as_str().into(),
        headline: v.headline.as_str().into(),
        detail: v.detail.as_str().into(),
        over: v.game_over,
        rated: told.is_some(),
        rating: told.map_or("", |t| t.text.as_str()).into(),
        counted: told.is_some_and(|t| t.counted),
        asks_who: told.is_some_and(|t| t.open),
    });
    d.set_opponent((&v.opponent).into());
    d.set_you((&v.you).into());
    d.set_opponent_clock(v.opponent.clock.as_str().into());
    d.set_your_clock(v.you.clock.as_str().into());
    let buttons = actions(&v.actions, v.hurry.then_some(0));
    d.set_game_actions(kept(&d.get_game_actions(), buttons));
    d.set_talk((&v.talk).into());
    if let TalkView::Listening { level, .. } = v.talk {
        d.set_talk_level(f32::from(level) / 100.0);
    }
    let menu = list(&v.menu, |row| MenuRowData {
        picture: match row.icon {
            MenuIcon::Switch => MenuPicture::Switch,
            MenuIcon::SetUp => MenuPicture::Board,
            MenuIcon::Guest => MenuPicture::Guest,
        },
        label: row.label.as_str().into(),
        detail: row.detail.as_str().into(),
        state: switch(row.on),
    });
    d.set_game_menu(kept(&d.get_game_menu(), menu));
    d.set_asking_who(v.who.is_some());
    d.set_game_who(v.who.as_ref().map_or_default(GameWhoData::from));
}

impl From<&PanelView> for PanelData {
    fn from(v: &PanelView) -> Self {
        let mut data = PanelData {
            title: v.title.as_str().into(),
            speed: v.speed.as_str().into(),
            status: v.status.as_str().into(),
            more: v.more.as_str().into(),
            reset: v.reset.as_str().into(),
            close: v.close.as_str().into(),
            keys: list(
                &v.keys.iter().enumerate().collect::<Vec<_>>(),
                |(i, key)| PanelKey {
                    label: key.as_str().into(),
                    held: v.held == Some(*i),
                },
            ),
            ..Default::default()
        };
        match &v.display {
            Some(PanelDisplay::Digits(digits)) => {
                data.digits = list(digits, |d| {
                    list(&[1, 2, 4, 8, 16, 32, 64], |mask| d & mask != 0)
                });
            }
            Some(PanelDisplay::Lines(lines)) => data.lines = lines.join("\n").into(),
            None => {}
        }
        data
    }
}

impl From<&TalkView> for TalkData {
    fn from(v: &TalkView) -> TalkData {
        let of = |kind, title: &str, hint: &str, label: &str| TalkData {
            kind,
            title: title.into(),
            hint: hint.into(),
            label: label.into(),
            ..TalkData::default()
        };
        match v {
            TalkView::Absent => of(TalkKind::Absent, "", "", ""),
            TalkView::Button => of(TalkKind::Button, "", "", ""),
            TalkView::Offer(label) => of(TalkKind::Offer, "", "", label),
            TalkView::Listening { title, hint, .. } => of(TalkKind::Listening, title, hint, ""),
            TalkView::Sure { title, hint } => of(TalkKind::Sure, title, hint, ""),
            TalkView::Missed { title, hint, again } => of(TalkKind::Missed, title, hint, again),
            TalkView::Which { title, moves } => {
                let [(first, first_written), (second, second_written)] = moves;
                TalkData {
                    first: first.as_str().into(),
                    first_written: first_written.as_str().into(),
                    second: second.as_str().into(),
                    second_written: second_written.as_str().into(),
                    ..of(TalkKind::Which, title, "", "")
                }
            }
        }
    }
}

impl From<&PlayerLine> for PlayerData {
    fn from(player: &PlayerLine) -> PlayerData {
        PlayerData {
            name: player.name.as_str().into(),
            detail: player.detail.as_str().into(),
            running: player.running,
        }
    }
}

impl From<&WhoView> for GameWhoData {
    fn from(v: &WhoView) -> GameWhoData {
        GameWhoData {
            title: v.title.as_str().into(),
            detail: v.detail.as_str().into(),
            me: v.me.as_str().into(),
            guest: v.guest.as_str().into(),
        }
    }
}

/// Something turned on and off, when there is such a thing.
pub(super) fn switch(on: Option<bool>) -> SwitchState {
    match on {
        None => SwitchState::Absent,
        Some(false) => SwitchState::Off,
        Some(true) => SwitchState::On,
    }
}

impl From<&EngineMoveView> for EngineMoveData {
    fn from(v: &EngineMoveView) -> EngineMoveData {
        EngineMoveData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            board: (&v.board).into(),
            san: v.san.as_str().into(),
            from_to: v.from_to.as_str().into(),
            spoken: v.spoken.as_str().into(),
            news: v.news.as_str().into(),
            has_undo: v.undo.is_some(),
            undo: v.undo.as_ref().map_or("", |a| a.label.as_str()).into(),
            another: v.another.as_ref().map_or("", |a| a.label.as_str()).into(),
        }
    }
}

impl From<&FixView> for FixBoardData {
    fn from(v: &FixView) -> FixBoardData {
        FixBoardData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            board: (&v.board).into(),
            lines: fixes(&v.corrections),
            hint: v.hint.as_str().into(),
        }
    }
}

impl From<&InterruptedView> for InterruptedData {
    fn from(v: &InterruptedView) -> InterruptedData {
        InterruptedData {
            title: v.title.as_str().into(),
            board: (&v.board).into(),
            detail: v.detail.as_str().into(),
            hint: v.hint.as_str().into(),
            actions: actions(&v.actions, None),
        }
    }
}

impl From<&PhoneView> for PhoneAppData {
    fn from(v: &PhoneView) -> PhoneAppData {
        PhoneAppData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            board: (&v.board).into(),
            asks: v.asks.as_str().into(),
            from: v.from.as_str().into(),
            to: v.to.as_str().into(),
            hint: v.hint.as_str().into(),
        }
    }
}

impl From<&SetupView> for PositionSetupData {
    fn from(v: &SetupView) -> PositionSetupData {
        let (white, black) = v.castling.split_at(v.castling.len() / 2);
        PositionSetupData {
            title: v.title.as_str().into(),
            board: (&v.board).into(),
            turn_label: v.turn_label.as_str().into(),
            turns: choices(&v.turns),
            castling_label: v.castling_label.as_str().into(),
            castle_white: choices(white),
            castle_black: choices(black),
            flip: v.flip.as_str().into(),
            start: v.start.as_str().into(),
            message: v.message.as_str().into(),
            error: v.error,
        }
    }
}

impl From<&NewGameView> for NewGameData {
    fn from(v: &NewGameView) -> NewGameData {
        let kind = if v.machine.is_some() {
            OpponentKind::Machine
        } else if v.program.is_empty() {
            OpponentKind::HumanLike
        } else {
            OpponentKind::Program
        };
        NewGameData {
            title: v.title.as_str().into(),
            online: v.online.as_str().into(),
            broadcast: v.broadcast.as_deref().unwrap_or_default().into(),
            opponents: choices(&v.opponents),
            kind,
            level: MaiaLevelData {
                elo: v.elo.as_str().into(),
                unit: v.elo_unit.as_str().into(),
                player: v.player.as_str().into(),
                fraction: v.elo_fraction,
            },
            program: ProgramData {
                name: v.program.as_str().into(),
                detail: v.program_detail.as_str().into(),
            },
            machine: MachineData {
                item: v.machine.as_deref().map_or_default(Into::into),
                level: v.program_level.as_str().into(),
                pace: v.program_pace.as_str().into(),
                module: v.program_module.as_str().into(),
                note: v.program_note.as_str().into(),
                missing: v.program_missing,
            },
            colors: choices(&v.colors),
            clock_label: v.clock_label.as_str().into(),
            time: v.time_control.as_str().into(),
            start: v.start.as_str().into(),
            can_start: v.can_start,
        }
    }
}

impl From<&ClockView> for ClockData {
    fn from(v: &ClockView) -> ClockData {
        ClockData {
            title: v.title.as_str().into(),
            modes: choices(&v.modes),
            rows: tile_rows(&v.tiles, v.columns),
            columns: count(v.columns),
            custom: choice(&v.custom),
        }
    }
}

/// Tiles in rows of `columns`.
pub(super) fn tile_rows(tiles: &[ClockTile], columns: usize) -> ModelRc<TileRowData> {
    let rows: Vec<&[ClockTile]> = tiles.chunks(columns.max(1)).collect();
    list(&rows, |row| TileRowData {
        tiles: list(row, |t| TileData {
            label: t.label.as_str().into(),
            sub: t.sub.as_str().into(),
            selected: t.selected,
        }),
    })
}

/// The player's own clock.
impl From<&CustomView> for SetValueData {
    fn from(v: &CustomView) -> SetValueData {
        SetValueData {
            title: v.title.as_str().into(),
            headline: v.headline.as_str().into(),
            words: v.words.as_str().into(),
            fields: choices(&v.choices),
            value: v.value.as_str().into(),
            unit: v.unit.as_str().into(),
            save: v.save.as_str().into(),
        }
    }
}

/// The time, whose fields have no unit.
impl From<&SetTimeView> for SetValueData {
    fn from(v: &SetTimeView) -> SetValueData {
        SetValueData {
            title: v.title.as_str().into(),
            headline: v.time.as_str().into(),
            words: v.date.as_str().into(),
            fields: choices(&v.fields),
            value: v.value.as_str().into(),
            unit: "".into(),
            save: v.save.as_str().into(),
        }
    }
}

impl From<&VintageView> for VintageTabsData {
    fn from(v: &VintageView) -> VintageTabsData {
        VintageTabsData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            tabs: choices(&v.tabs),
            near: v.near.as_str().into(),
            elo: v.elo.as_str().into(),
            elo_unit: v.elo_unit.as_str().into(),
            items: items(&v.items),
            list: format!("{} {}", chosen(&v.tabs), v.elo).into(),
        }
    }
}

impl From<&VintageView> for VintageMakerData {
    fn from(v: &VintageView) -> VintageMakerData {
        VintageMakerData {
            title: v.title.as_str().into(),
            status: v.status.as_str().into(),
            items: items(&v.items),
        }
    }
}

impl From<&VintageView> for VintageVersionsData {
    fn from(v: &VintageView) -> VintageVersionsData {
        VintageVersionsData {
            title: v.title.as_str().into(),
            items: items(&v.items),
        }
    }
}
