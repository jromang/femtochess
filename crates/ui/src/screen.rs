//! The device's window with the view it shows: a `View` drawn on it when it changes, and its
//! touches turned into the model's commands. The same on every board and in the simulator.

use std::cell::RefCell;
use std::rc::Rc;

use femtochess_core::preferences::{self, ColorChoice, Opponent, SoundLevel, Speak};
use femtochess_core::shakmaty::Color;
use femtochess_ui_model::{
    Command, Region, RowSide, TimeField, TrainingView, View, VintageItem, VintageRow, VintageTab,
    VoiceTouch,
};

use crate::DeviceWindow;
use crate::render;

/// The device's window and the view on it.
pub struct Screen {
    window: DeviceWindow,
    shown: Rc<RefCell<Option<View>>>,
}

impl std::fmt::Debug for Screen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Screen")
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl Screen {
    /// The window, whose touches become commands for `run`. Some buttons do what the view on
    /// the screen says (a settings row, a game's action): they are read from the view shown.
    pub fn new(window: DeviceWindow, run: impl Fn(Command) + 'static) -> Screen {
        let shown = Rc::new(RefCell::new(None));
        connect(&window, &shown, Rc::new(run));
        Screen { window, shown }
    }

    /// The window, for the platform (its size, its drawing) and for scripted touches.
    pub fn window(&self) -> &DeviceWindow {
        &self.window
    }

    /// Draws `view`, when it is not the one on the screen already.
    pub fn show(&self, view: View) {
        if self.shown.borrow().as_ref() == Some(&view) {
            return;
        }
        render::show(&self.window, &view);
        *self.shown.borrow_mut() = Some(view);
    }
}

/// The colours offered, in the order of their buttons.
const COLORS: [ColorChoice; 3] = [ColorChoice::White, ColorChoice::Random, ColorChoice::Black];

/// A button's place in its row, from the window.
fn index(i: i32) -> Option<usize> {
    usize::try_from(i).ok()
}

/// Each callback of the window, turned into its command.
#[expect(clippy::too_many_lines, reason = "to be split by #289")]
fn connect(d: &DeviceWindow, shown: &Rc<RefCell<Option<View>>>, run: Rc<dyn Fn(Command)>) {
    // A button that always does the same.
    let on = |command: Command| {
        let run = run.clone();
        move || run(command)
    };
    // A button of a row: its place says what it does, or nothing.
    let pick = |command: fn(i32) -> Option<Command>| {
        let run = run.clone();
        move |i: i32| {
            if let Some(command) = command(i) {
                run(command);
            }
        }
    };
    // A button that does what the view on the screen says.
    let from_view = |command: fn(&View, usize) -> Option<Command>| {
        let run = run.clone();
        let shown = shown.clone();
        move |i: i32| {
            let command =
                index(i).and_then(|i| shown.borrow().as_ref().and_then(|v| command(v, i)));
            if let Some(command) = command {
                run(command);
            }
        }
    };

    {
        let (run, shown) = (run.clone(), shown.clone());
        d.on_undo(move || {
            let command = match shown.borrow().as_ref() {
                Some(View::EngineMove(v)) => v.undo.as_ref().map(|a| a.command),
                _ => Some(Command::Undo),
            };
            if let Some(command) = command {
                run(command);
            }
        });
    }
    d.on_close_menu(on(Command::CloseMore));
    d.on_menu_row(from_view(|view, i| match view {
        View::Game(v) => v.menu.get(i).map(|row| row.command),
        _ => None,
    }));
    d.on_ask_who(on(Command::AskWho));
    d.on_close_who(on(Command::CloseWho));
    {
        let run = run.clone();
        d.on_who_played(move |guest| run(Command::WhoPlayed(guest)));
    }
    d.on_voice_back(on(Command::Voice(VoiceTouch::Back)));
    d.on_voice_main(on(Command::Voice(VoiceTouch::Main)));
    d.on_voice_switch(on(Command::Voice(VoiceTouch::Switch)));
    d.on_voice_listen(pick(|i| {
        Some(Command::Voice(VoiceTouch::Listen(index(i)?)))
    }));
    d.on_voice_bar(pick(|i| Some(Command::Voice(VoiceTouch::Bar(index(i)?)))));
    {
        let run = run.clone();
        d.on_voice_choose(move |row, i| {
            if let (Some(row), Some(i)) = (index(row), index(i)) {
                run(Command::Voice(VoiceTouch::Choose(row, i)));
            }
        });
    }
    d.on_rating_start_over(on(Command::StartRatingOver));
    d.on_rating_down(on(Command::RatingDown));
    d.on_rating_up(on(Command::RatingUp));
    d.on_rating_source(from_view(|view, i| match view {
        View::Rating(v) => v.choices[0].commands.get(i).copied(),
        _ => None,
    }));
    d.on_rating_maia(from_view(|view, i| match view {
        View::Rating(v) => v.choices[1].commands.get(i).copied(),
        _ => None,
    }));
    d.on_open_new_game(on(Command::OpenNewGame));
    d.on_close_new_game(on(Command::CloseNewGame));
    d.on_weaker(on(Command::Weaker));
    d.on_next_vintage_module(on(Command::NextVintageModule));
    d.on_stronger(on(Command::Stronger));
    d.on_pick_opponent(pick(|i| {
        let opponents = [Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        opponents.get(index(i)?).map(|&o| Command::Opponent(o))
    }));
    d.on_pick_color(pick(|i| COLORS.get(index(i)?).map(|&c| Command::Color(c))));
    {
        let run = run.clone();
        d.on_set_elo_fraction(move |fraction| {
            let span = (preferences::ELO_MAX - preferences::ELO_MIN) as f32;
            let elo = preferences::ELO_MIN as f32 + fraction.clamp(0.0, 1.0) * span;
            run(Command::SetElo(elo as u32));
        });
    }

    d.on_open_vintage_picker(on(Command::OpenVintagePicker));
    d.on_close_vintage_picker(on(Command::CloseVintagePicker));
    d.on_vintage_weaker(on(Command::VintageWeaker));
    d.on_vintage_stronger(on(Command::VintageStronger));
    d.on_vintage_tab(pick(|i| {
        let tabs = [VintageTab::Recent, VintageTab::Strength, VintageTab::Maker];
        tabs.get(index(i)?).map(|&t| Command::VintageTab(t))
    }));
    // A row of the picker's list, and its star.
    d.on_vintage_row(from_view(|view, i| match view {
        View::Vintage(v) => match v.items.get(i)? {
            VintageItem::Row(row) => Some(row.command),
            _ => None,
        },
        _ => None,
    }));
    d.on_vintage_side(from_view(|view, i| match view {
        View::Vintage(v) => match v.items.get(i)? {
            VintageItem::Row(VintageRow {
                side: RowSide::Star { command, .. },
                ..
            }) => Some(*command),
            _ => None,
        },
        _ => None,
    }));

    d.on_open_clock(on(Command::OpenClock));
    d.on_close_clock(on(Command::CloseClock));
    d.on_clock_mode(pick(|i| Some(Command::ClockMode(index(i)?))));
    d.on_pick_clock(pick(|i| Some(Command::PickClock(index(i)?))));
    d.on_start(on(Command::Start));

    d.on_open_setup(on(Command::OpenSetup));
    d.on_close_setup(on(Command::CloseSetup));
    d.on_flip_board(on(Command::FlipBoard));
    d.on_start_setup(on(Command::StartFromSetup));
    d.on_setup_turn(pick(|i| {
        Some(Command::SetupTurn(if i == 0 {
            Color::White
        } else {
            Color::Black
        }))
    }));
    d.on_toggle_castling(pick(|i| Some(Command::ToggleCastling(index(i)?))));

    d.on_open_lichess(on(Command::OpenLichess));
    d.on_close_lichess(on(Command::CloseLichess));
    d.on_lichess_action(on(Command::LichessAction));
    d.on_open_lichess_account(on(Command::OpenLichessAccount));
    d.on_seek(pick(|i| Some(Command::Seek(index(i)?))));
    d.on_cancel_seek(on(Command::CancelSeek));
    d.on_toggle_rated(on(Command::ToggleRated));
    d.on_open_ai(on(Command::OpenAi));
    d.on_ai_level(pick(|level| {
        Some(Command::AiLevel(u8::try_from(level).ok()?))
    }));
    d.on_ai_color(pick(|i| {
        COLORS.get(index(i)?).map(|&c| Command::AiColor(c))
    }));
    d.on_next_ai_time(on(Command::NextAiTime));
    d.on_start_ai(on(Command::StartAi));
    d.on_accept_challenge(on(Command::AcceptChallenge));
    d.on_decline_challenge(on(Command::DeclineChallenge));

    d.on_open_settings(on(Command::OpenSettings));
    d.on_close_settings(on(Command::CloseSettings));
    d.on_settings_row(from_view(|view, i| match view {
        View::Settings(v) => v.rows.get(i).map(|r| r.command),
        _ => None,
    }));
    d.on_set_sound(pick(|i| {
        let levels = [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All];
        levels.get(index(i)?).map(|&l| Command::SetSound(l))
    }));
    d.on_set_speak(pick(|i| {
        Some(Command::SetSpeak(if i == 0 {
            Speak::Opponent
        } else {
            Speak::Both
        }))
    }));
    d.on_try_voice(on(Command::TryVoice));
    d.on_books_page(pick(|i| Some(Command::BooksPage(index(i)?))));
    d.on_pick_book(pick(|i| Some(Command::PickBook(index(i)?))));
    d.on_wifi_action(from_view(|view, i| match view {
        View::Wifi(v) => v.actions.get(i).map(|a| a.command),
        _ => None,
    }));
    d.on_update_row(from_view(|view, i| match view {
        View::Updates(v) => v.rows.get(i)?.command,
        _ => None,
    }));
    d.on_update_action(from_view(|view, i| match view {
        View::Updates(v) => v.actions.get(i).map(|a| a.command),
        _ => None,
    }));

    d.on_game_action(from_view(|view, i| match view {
        View::Game(g) => g.actions.get(i).map(|a| a.command),
        _ => None,
    }));
    d.on_analysis_action(from_view(|view, i| match view {
        View::Analysis(a) => a.actions.get(i).map(|a| a.command),
        _ => None,
    }));
    d.on_tutor_action(from_view(|view, i| match view {
        View::Tutor(v) => v.actions.get(i).map(|a| a.command),
        _ => None,
    }));
    d.on_interrupted_action(from_view(|view, i| match view {
        View::Interrupted(v) => v.actions.get(i).map(|a| a.command),
        _ => None,
    }));

    d.on_wake(on(Command::Wake));
    d.on_set_time_by_hand(on(Command::OpenSetTime));
    d.on_tz_region(pick(|i| {
        Region::ALL
            .get(index(i)?)
            .map(|&r| Command::TimeZoneRegion(r))
    }));
    d.on_tz_row(from_view(|view, i| match view {
        View::TimeZones(v) => match v.items.get(i)? {
            VintageItem::Row(row) => Some(row.command),
            _ => None,
        },
        _ => None,
    }));
    // A value set field by field: the time, or the player's own clock.
    d.on_time_field(from_view(|view, i| match view {
        View::Custom(v) => v.commands.get(i).copied(),
        _ => TimeField::ALL.get(i).map(|&f| Command::TimeField(f)),
    }));
    {
        let either = |time: Command, custom: Command| {
            let (run, shown) = (run.clone(), shown.clone());
            move || {
                let own = matches!(shown.borrow().as_ref(), Some(View::Custom(_)));
                run(if own { custom } else { time });
            }
        };
        d.on_time_down(either(Command::TimeDown, Command::CustomDown));
        d.on_time_up(either(Command::TimeUp, Command::CustomUp));
        d.on_save_time(either(Command::SaveTime, Command::UseCustom));
        d.on_set_back(either(Command::CloseSettings, Command::CloseCustom));
    }
    d.on_open_custom(on(Command::OpenCustom));

    {
        // Back: where the view says.
        let (run, shown) = (run.clone(), shown.clone());
        d.on_close_games(move || {
            let back = match shown.borrow().as_ref() {
                Some(View::Games(v)) => Some(v.back),
                Some(View::Replay(v)) => Some(v.back),
                _ => None,
            };
            if let Some(command) = back {
                run(command);
            }
        });
    }
    // A training's first screen: the puzzles', the openings'.
    {
        let training = |command: fn(&TrainingView) -> Command| {
            let (run, shown) = (run.clone(), shown.clone());
            move || {
                let command = match shown.borrow().as_ref() {
                    Some(View::Training(v)) => Some(command(v)),
                    _ => None,
                };
                if let Some(command) = command {
                    run(command);
                }
            }
        };
        d.on_training_back(training(|v| v.back));
        d.on_training_choose(training(|v| v.choose));
        d.on_training_start(training(|v| v.begin));
    }
    d.on_training_first(from_view(|view, i| match view {
        View::Training(v) => v.choices[0].commands.get(i).copied(),
        _ => None,
    }));
    d.on_training_second(from_view(|view, i| match view {
        View::Training(v) => v.choices[1].commands.get(i).copied(),
        _ => None,
    }));
    d.on_games_tab(from_view(|view, i| match view {
        View::Games(v) => v.tab_commands.get(i).copied(),
        _ => None,
    }));
    d.on_games_row(from_view(|view, i| match view {
        View::Games(v) => match v.items.get(i)? {
            VintageItem::Row(row) => Some(row.command),
            _ => None,
        },
        _ => None,
    }));
    {
        let run = run.clone();
        d.on_replay_step(move |forward| {
            run(if forward {
                Command::StepForward
            } else {
                Command::StepBack
            });
        });
    }
    d.on_replay_action(from_view(|view, i| match view {
        View::Replay(v) => v.actions.get(i).map(|a| a.command),
        _ => None,
    }));

    d.on_set_up_pieces(on(Command::SetUpPieces));
    d.on_go_home(on(Command::Home));
    d.on_home_tile(from_view(|view, i| match view {
        View::Home(v) => v.tiles.get(i).filter(|t| t.enabled)?.command,
        _ => None,
    }));
}
