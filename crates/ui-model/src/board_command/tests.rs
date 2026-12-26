use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::clock::{Cadence, TimeControl};
use femtochess_core::commands::{BoardCommand, Mode};
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Effect, Session, Settings};
use femtochess_core::shakmaty::{Board, Color, Square};

use crate::{Found, Language, Power, Ui, cadence, text};

const EN: Language = Language::En;

/// A session whose game has just started, the human with `color`.
fn started(color: Color) -> (Session, Vec<Effect>) {
    let mut s = Session::new(Settings::default());
    let orientation = match color {
        Color::White => Orientation::WhiteBottom,
        Color::Black => Orientation::BlackBottom,
    };
    let effects = s.on_board(
        &codes_from_board(&Board::new(), orientation),
        Duration::ZERO,
    );
    (s, effects)
}

fn searches(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| matches!(e, Effect::Search { .. }))
        .count()
}

/// A black queen on the 5th rank: Maia's Elo from 600 (a5) to 2600 (h5), a vintage
/// program's levels spread the same way, and Gaia's full strength left alone.
#[test]
fn levels_on_the_board() {
    let t = Duration::from_secs;
    let (mut s, _) = started(Color::White);
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let applied = ui.on_board_command(&mut s, BoardCommand::Level(2), t(1));
    assert!(applied.preferences_changed);
    assert_eq!(ui.preferences().elo, 1200);
    assert_eq!(
        ui.notice(t(2)),
        Some(text::maia_level_chosen(EN, 1200).as_str())
    );
    ui.on_board_command(&mut s, BoardCommand::Level(7), t(1));
    assert_eq!(ui.preferences().elo, 2600);

    let prefs = Preferences {
        opponent: Opponent::Vintage,
        vintage: "microchess".into(),
        ..Preferences::default()
    };
    let mut ui = Ui::new(prefs, vec![Opponent::Vintage], 1);
    ui.on_board_command(&mut s, BoardCommand::Level(7), t(1));
    assert_eq!(ui.preferences().vintage_level, 3, "MicroChess's strongest");
    ui.on_board_command(&mut s, BoardCommand::Level(0), t(1));
    assert_eq!(ui.preferences().vintage_level, 1);

    let prefs = Preferences {
        opponent: Opponent::Strong,
        ..Preferences::default()
    };
    let mut ui = Ui::new(prefs, vec![Opponent::Strong], 1);
    let applied = ui.on_board_command(&mut s, BoardCommand::Level(3), t(1));
    assert!(!applied.preferences_changed);
    assert_eq!(ui.notice(t(2)), Some(text::full_strength(EN).as_str()));
}

/// A black queen on the 6th rank: the engines this board has, Maia, Gaia, then the
/// historical programs it can play. The engine playing White, already thinking at the
/// first move, starts again: the new one plays it.
#[test]
fn engines_on_the_board() {
    let t = Duration::from_secs;
    let (mut s, effects) = started(Color::Black);
    assert_eq!(searches(&effects), 1, "the engine plays White");
    let mut ui = Ui::new(
        Preferences::default(),
        vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage],
        1,
    );
    ui.found(Found::Vintages(vec![
        "turochamp".into(),
        "microchess".into(),
    ]));
    let applied = ui.on_board_command(&mut s, BoardCommand::Engine(1), t(1));
    assert_eq!(ui.preferences().opponent, Opponent::Strong);
    assert_eq!(
        ui.notice(t(2)),
        Some(text::engine_chosen(EN, text::GAIA).as_str())
    );
    assert!(matches!(
        applied.effects.first(),
        Some(Effect::CancelSearch)
    ));
    assert_eq!(searches(&applied.effects), 1, "a new search, for Gaia");

    ui.on_board_command(&mut s, BoardCommand::Engine(3), t(1));
    assert_eq!(
        (ui.preferences().opponent, ui.preferences().vintage.as_str()),
        (Opponent::Vintage, "microchess")
    );
    // No fifth engine: nothing changes.
    let applied = ui.on_board_command(&mut s, BoardCommand::Engine(4), t(1));
    assert!(!applied.preferences_changed);
    assert_eq!(ui.preferences().vintage, "microchess");
}

/// A white queen on the 3rd, 4th or 6th rank, or the kings alone on the 4th: the time
/// control, for this game if no move has been played, else for the next.
#[test]
fn time_controls_on_the_board() {
    let t = Duration::from_secs;
    let (mut s, _) = started(Color::White);
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let blitz = Cadence::Game(TimeControl::fischer(3, 2));
    ui.on_board_command(&mut s, BoardCommand::Time(blitz), t(1));
    assert_eq!(ui.preferences().cadence, blitz);
    let chosen = |cadence| {
        let (name, value) = cadence::summary(EN, cadence);
        text::setting_chosen(EN, &name, &value)
    };
    assert_eq!(ui.notice(t(2)), Some(chosen(blitz).as_str()));
    assert_eq!(
        s.clock().remaining(Color::White, t(1)),
        Duration::from_secs(180)
    );

    // A move played: the game keeps its clock, the next one takes the new control.
    let mut board = Board::new();
    let pawn = board.remove_piece_at(Square::E2).expect("pawn");
    board.set_piece_at(Square::E4, pawn);
    s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(3));
    let per_move = Cadence::MoveTime(Duration::from_secs(10));
    let applied = ui.on_board_command(&mut s, BoardCommand::Time(per_move), t(4));
    assert!(applied.effects.is_empty());
    assert_eq!(s.settings().cadence, per_move);
    assert_eq!(ui.notice(t(5)), Some(chosen(per_move).as_str()));
}

#[test]
fn modes_and_power_on_the_board() {
    let t = Duration::from_secs;
    let (mut s, _) = started(Color::White);
    let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::PgnReplay), t(1));
    assert!(!applied.preferences_changed);
    assert_eq!(
        ui.notice(t(2)),
        Some(text::mode_unavailable(EN, Mode::PgnReplay).as_str())
    );
    // Gaia's modes, without its network.
    ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), t(1));
    assert_eq!(
        ui.notice(t(2)),
        Some(text::needs_gaia(EN, Mode::Analysis).as_str())
    );
    ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Normal), t(1));
    assert_eq!(
        ui.notice(t(2)),
        Some(text::mode_chosen(EN, Mode::Normal).as_str())
    );
    let applied = ui.on_board_command(&mut s, BoardCommand::PowerOff, t(1));
    assert_eq!(applied.power, Some(Power::Off));
    let applied = ui.on_board_command(&mut s, BoardCommand::Restart, t(1));
    assert_eq!(applied.power, Some(Power::Restart));
}
