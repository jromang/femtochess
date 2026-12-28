//! What a touch of each screen sends, as the front-end does it (`crates/ui/src/screen.rs`).

use femtochess_core::preferences::{ColorChoice, Opponent, SoundLevel, Speak};
use femtochess_core::shakmaty::Color;
use femtochess_ui_model::{
    Action, Command, Region, RowSide, TalkView, TimeField, View, VintageItem, VintageTab,
    VoiceTouch,
};

const COLORS: [ColorChoice; 3] = [ColorChoice::White, ColorChoice::Random, ColorChoice::Black];

fn of_actions(actions: &[Action]) -> Vec<Command> {
    actions.iter().map(|action| action.command).collect()
}

fn of_items(items: &[VintageItem]) -> Vec<Command> {
    let mut commands = Vec::new();
    for item in items {
        if let VintageItem::Row(row) = item {
            commands.push(row.command);
            if let RowSide::Star { command, .. } = row.side {
                commands.push(command);
            }
        }
    }
    commands
}

/// The first few of a row of buttons.
fn row(count: usize, command: fn(usize) -> Command) -> Vec<Command> {
    (0..count).map(command).collect()
}

fn on_the_game(view: &View) -> Option<Vec<Command>> {
    use Command as C;
    Some(match view {
        View::Home(v) => {
            let tiles = v.tiles.iter().filter(|tile| tile.enabled);
            let mut commands: Vec<Command> = tiles.filter_map(|tile| tile.command).collect();
            commands.push(C::OpenNewGame);
            if v.can_set_up {
                commands.push(C::SetUpPieces);
            }
            commands
        }
        View::SetUp(_) => vec![C::Home, C::OpenSetup],
        View::Game(v) => {
            let mut commands = of_actions(&v.actions);
            if !v.menu.is_empty() {
                commands = v.menu.iter().map(|row| row.command).collect();
                commands.push(C::CloseMore);
            }
            if v.rating.as_ref().is_some_and(|told| told.open) {
                commands.push(C::AskWho);
            }
            if matches!(
                v.talk,
                TalkView::Button | TalkView::Offer(_) | TalkView::Missed { .. }
            ) {
                commands.push(C::Speak);
            }
            if matches!(v.talk, TalkView::Which { .. }) {
                commands.extend(row(2, C::PickSaid));
            }
            if v.who.is_some() {
                commands = vec![C::WhoPlayed(false), C::WhoPlayed(true), C::CloseWho];
            }
            commands
        }
        View::EngineMove(v) => v.undo.iter().map(|action| action.command).collect(),
        View::Panel(_) => vec![C::Panel(femtochess_ui_model::PanelAction::Close)],
        View::FixBoard(_) | View::PhoneApp(_) => Vec::new(),
        View::Interrupted(v) => of_actions(&v.actions),
        View::Tutor(v) => of_actions(&v.actions),
        View::Analysis(v) => of_actions(&v.actions),
        View::Rest(v) => {
            let mut commands = vec![C::Wake];
            commands.extend(v.set_by_hand.iter().map(|_| C::OpenSetTime));
            commands
        }
        View::Setup(_) => {
            let mut commands = row(4, C::ToggleCastling);
            commands.extend([
                C::CloseSetup,
                C::FlipBoard,
                C::StartFromSetup,
                C::SetupTurn(Color::White),
                C::SetupTurn(Color::Black),
            ]);
            commands
        }
        View::Replay(v) => {
            let mut commands = of_actions(&v.actions);
            commands.push(v.back);
            if v.steps.is_some() {
                commands.extend([C::StepBack, C::StepForward]);
            }
            commands
        }
        View::Games(v) => {
            let mut commands = of_items(&v.items);
            if !v.tabs.is_empty() {
                commands.extend(&v.tab_commands);
            }
            commands.push(v.back);
            commands
        }
        View::Training(v) => {
            let mut commands: Vec<Command> =
                v.choices.iter().flat_map(|c| c.commands.clone()).collect();
            commands.extend([v.back, v.choose]);
            if v.note.is_empty() {
                commands.push(v.begin);
            }
            commands
        }
        _ => return None,
    })
}

fn before_a_game(view: &View) -> Option<Vec<Command>> {
    use Command as C;
    Some(match view {
        View::NewGame(v) => {
            let opponents = [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
            let offered = opponents
                .iter()
                .zip(&v.opponents)
                .filter(|(_, c)| c.enabled);
            let mut commands: Vec<Command> = offered.map(|(o, _)| C::Opponent(*o)).collect();
            commands.push(C::TwoPlayers);
            if v.broadcast.is_some() {
                commands.push(C::ToggleBroadcast);
            }
            commands.extend(COLORS.map(C::Color));
            commands.extend([C::CloseNewGame, C::Weaker, C::Stronger]);
            if v.program.is_empty() && v.machine.is_none() {
                commands.push(C::SetElo(1900));
            }
            if v.machine.is_some() {
                commands.push(C::OpenVintagePicker);
            } else {
                commands.push(C::OpenClock);
            }
            if !v.program_module.is_empty() {
                commands.push(C::NextVintageModule);
            }
            if v.can_start {
                commands.push(C::Start);
            }
            if !v.online.is_empty() {
                commands.push(C::OpenLichess);
            }
            commands
        }
        View::Clock(v) => {
            let mut commands = row(v.modes.len(), C::ClockMode);
            commands.extend(row(v.tiles.len(), C::PickClock));
            commands.extend([C::CloseClock, C::OpenCustom]);
            commands
        }
        View::Custom(v) => {
            let mut commands = v.commands.clone();
            commands.extend([C::CustomDown, C::CustomUp, C::UseCustom, C::CloseCustom]);
            commands
        }
        View::Vintage(v) => {
            let mut commands = of_items(&v.items);
            commands.extend([
                C::VintageTab(VintageTab::Recent),
                C::VintageTab(VintageTab::Strength),
                C::VintageTab(VintageTab::Maker),
                C::VintageWeaker,
                C::VintageStronger,
                C::CloseVintagePicker,
            ]);
            commands
        }
        View::Lichess(v) => {
            let mut commands = vec![C::CloseLichess];
            commands.extend(v.action.iter().map(|_| C::LichessAction));
            commands
        }
        View::Lobby(v) => {
            let mut commands = row(v.times.len(), C::Seek);
            commands.extend([
                C::OpenAi,
                C::ToggleRated,
                C::OpenLichessAccount,
                C::CloseLichess,
            ]);
            commands
        }
        View::Ai(_) => {
            let mut commands: Vec<Command> = (1..=8).map(C::AiLevel).collect();
            commands.extend(COLORS.map(C::AiColor));
            commands.extend([C::NextAiTime, C::StartAi, C::CloseLichess]);
            commands
        }
        View::Seeking(v) => {
            let mut commands = vec![C::CloseLichess];
            commands.extend(v.cancel.iter().map(|_| C::CancelSeek));
            commands
        }
        View::Challenge(_) => vec![C::AcceptChallenge, C::DeclineChallenge, C::CloseLichess],
        _ => return None,
    })
}

fn in_the_settings(view: &View) -> Vec<Command> {
    use Command as C;
    let mut commands = match view {
        View::Settings(v) => {
            let rows = v.rows.iter().filter(|row| row.enabled);
            rows.map(|row| row.command).collect()
        }
        View::ProfileName(v) => {
            let mut commands = of_actions(&v.actions);
            commands.extend(row(v.keys.len(), |i| {
                C::Profile(femtochess_ui_model::ProfileTouch::Key(i))
            }));
            commands
        }
        View::Sound(_) => {
            let levels = [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All];
            let mut commands = levels.map(C::SetSound).to_vec();
            commands.extend([Speak::Opponent, Speak::Both].map(C::SetSpeak));
            commands.push(C::TryVoice);
            commands
        }
        View::Books(v) => {
            let mut commands = row(v.pages.len(), C::BooksPage);
            commands.extend(row(v.tiles.len(), C::PickBook));
            commands
        }
        View::Wifi(v) => {
            let mut actions = of_actions(&v.actions);
            actions.extend(row(v.palettes.len(), Command::PickWebTheme));
            actions
        }
        View::TimeZones(v) => {
            let mut commands = of_items(&v.items);
            commands.extend(Region::ALL.map(C::TimeZoneRegion));
            commands
        }
        View::SetTime(_) => {
            let mut commands = TimeField::ALL.map(C::TimeField).to_vec();
            commands.extend([C::TimeDown, C::TimeUp, C::SaveTime]);
            commands
        }
        View::Rating(v) => {
            let mut commands: Vec<Command> =
                v.choices.iter().flat_map(|c| c.commands.clone()).collect();
            commands.extend([C::RatingDown, C::RatingUp]);
            if !v.start_over.is_empty() {
                commands.push(C::StartRatingOver);
            }
            commands
        }
        View::Voice(_) => return vec![C::Voice(VoiceTouch::Back), C::Voice(VoiceTouch::Main)],
        View::Updates(v) => {
            let mut commands: Vec<Command> = v.rows.iter().filter_map(|r| r.command).collect();
            commands.extend(of_actions(&v.actions));
            commands
        }
        _ => Vec::new(),
    };
    commands.push(C::CloseSettings);
    commands
}

/// The commands that the screen offers.
pub(crate) fn offered(view: &View) -> Vec<Command> {
    on_the_game(view)
        .or_else(|| before_a_game(view))
        .unwrap_or_else(|| in_the_settings(view))
}
