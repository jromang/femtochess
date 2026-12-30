//! The game's other actions (#214): the menu its last button opens, with the change of sides, and
//! what the opponent can do of them. Gaia and Maia play at once and take either side; a vintage
//! machine, when it has the keys for it.

use femtochess_core::pgn::Annotation;
use femtochess_core::session::{FinishedGame, Phase, Session};
use femtochess_core::shakmaty::Color;
use femtochess_core::vintage::{Keys, keys};

use crate::home::HomeAt;
use crate::navigation::Asked;
use crate::{Command, MenuIcon, MenuRow, Opponent, Ui, text};

impl Ui {
    /// The automatic opening libraries leave the host program and its keyboard intact.
    /// A cartridge with its own program needs its keys verified separately.
    fn vintage_keys(&self) -> Option<Keys> {
        if self.plays() != Opponent::Vintage {
            return None;
        }
        Some(match self.vintage_module() {
            Some(module) if !module.automatic => Keys::default(),
            _ => keys(&self.prefs.vintage),
        })
    }

    /// The cartridge in the vintage machine chosen.
    pub(crate) fn vintage_module(&self) -> Option<&crate::VintageModule> {
        let choice = self.prefs.vintage_module.as_str();
        self.card
            .vintage_modules
            .iter()
            .find(|m| m.host == self.prefs.vintage && m.selected(choice))
    }

    /// Whether the opponent can play at once.
    pub fn moves_now(&self) -> bool {
        self.vintage_keys().is_none_or(|keys| keys.move_now)
    }

    /// Whether the opponent can take the player's side.
    pub fn switches_sides(&self) -> bool {
        self.vintage_keys().is_none_or(|keys| keys.sides)
    }

    /// The menu's rows while it is open, `opponent` playing: none once the game has gone on.
    pub(crate) fn menu(&self, session: &Session, opponent: &str) -> Vec<MenuRow> {
        if self.asked != Asked::Menu(HomeAt::of(session))
            || matches!(session.phase(), Phase::Over(_))
        {
            return Vec::new();
        }
        let lang = self.language();
        let mut rows = Vec::new();
        if matches!(
            self.broadcast_status(session),
            Some(crate::BroadcastStatus::Live(_))
        ) {
            rows.push(MenuRow {
                icon: MenuIcon::Guest,
                label: lang.text("broadcast-live"),
                detail: lang.text("broadcast-stop"),
                command: Command::ShowBroadcast,
                on: None,
            });
        }
        if let Some(action) = self.another_reply(session) {
            rows.push(MenuRow {
                icon: MenuIcon::Switch,
                label: action.label,
                detail: text::opening_book(lang),
                command: action.command,
                on: None,
            });
        }
        if session.can_switch_sides() && self.switches_sides() {
            rows.push(MenuRow {
                icon: MenuIcon::Switch,
                label: text::switch_sides(lang),
                detail: match session.human() {
                    Color::White => text::takes_white(lang, opponent),
                    Color::Black => text::takes_black(lang, opponent),
                },
                command: Command::SwitchSides,
                on: None,
            });
        }
        rows.push(MenuRow {
            icon: MenuIcon::SetUp,
            label: text::set_up_position(lang),
            detail: text::set_up_detail(lang),
            command: Command::OpenSetup,
            on: None,
        });
        if !self.visitor() && !session.two_players() {
            rows.push(MenuRow {
                icon: MenuIcon::Guest,
                label: text::guest_plays(lang),
                detail: text::guest_detail(lang),
                command: Command::ToggleGuest,
                on: Some(self.guest()),
            });
        }
        rows
    }

    /// The changes of sides told in the saved game, after the move before each (on the first
    /// one, when there is none).
    pub fn note_switches(&self, finished: &FinishedGame, notes: &mut Vec<Option<Annotation>>) {
        let lang = self.language();
        let moves = finished.game.ply_count();
        // Back from the last change, which left the player the side they ended with.
        let mut side = finished.human;
        for &at in finished.switches.iter().rev() {
            let text = text::sides_switched(lang, side);
            side = !side;
            if moves == 0 {
                continue;
            }
            notes.resize(moves, None);
            let note = notes[at.saturating_sub(1).min(moves - 1)].get_or_insert_default();
            note.append(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MORE, View, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::preferences::Preferences;
    use femtochess_core::session::{Effect, Settings};
    use femtochess_core::shakmaty::{Board, Chess, Position};
    use std::time::Duration;

    const EN: crate::Language = crate::Language::En;

    fn t(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    fn show(s: &mut Session, ui: &mut Ui, board: &Board, at: u64) -> Vec<Effect> {
        let effects = s.on_board(&codes_from_board(board, Orientation::WhiteBottom), t(at));
        ui.on_board(s);
        effects
    }

    /// A game just started on the screen with the chosen opponent available.
    fn game(prefs: Preferences) -> (Session, Ui) {
        let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        let installed = vec![prefs.vintage.clone()];
        let mut ui = Ui::new(prefs, available, 1);
        ui.found(crate::Found::Vintages(installed));
        let mut s = Session::new(Settings::default());
        show(&mut s, &mut ui, &Board::new(), 0);
        ui.apply(&mut s, Command::OpenNewGame, t(1));
        ui.apply(&mut s, Command::Start, t(1));
        (s, ui)
    }

    fn gaia() -> Preferences {
        Preferences {
            opponent: Opponent::Strong,
            ..Preferences::default()
        }
    }

    fn shown(s: &Session, ui: &Ui) -> crate::GameView {
        match view(s, ui, "Gaia", t(2)) {
            View::Game(v) => v,
            other => panic!("no game: {other:?}"),
        }
    }

    fn commands(v: &crate::GameView) -> Vec<Command> {
        v.actions.iter().map(|a| a.command).collect()
    }

    /// The menu, the change of sides, "move now", the way back.
    #[test]
    fn sides_switched_on_the_screen() {
        let (mut s, mut ui) = game(gaia());
        let v = shown(&s, &ui);
        let mine = format!("{} · {}", text::white(EN), text::to_move(EN));
        assert_eq!(v.you.detail, mine);
        assert_eq!(v.actions.last().map(|a| a.label.as_str()), Some(MORE));
        assert!(v.menu.is_empty() && !v.hurry);
        ui.apply(&mut s, Command::OpenMore, t(2));
        let menu = shown(&s, &ui).menu;
        let rows: Vec<(&str, Command)> = menu
            .iter()
            .map(|r| (r.detail.as_str(), r.command))
            .collect();
        assert_eq!(
            rows,
            [
                (text::takes_white(EN, "Gaia").as_str(), Command::SwitchSides),
                (text::set_up_detail(EN).as_str(), Command::OpenSetup),
                (text::guest_detail(EN).as_str(), Command::ToggleGuest),
            ]
        );
        ui.apply(&mut s, Command::CloseMore, t(2));
        assert!(shown(&s, &ui).menu.is_empty());

        ui.apply(&mut s, Command::OpenMore, t(2));
        let effects = ui.apply(&mut s, Command::SwitchSides, t(3)).effects;
        let search = effects.iter().find_map(|e| match e {
            Effect::Search { id, position, .. } => Some((*id, position.clone())),
            _ => None,
        });
        let (id, position) = search.expect("Gaia to move");
        let v = shown(&s, &ui);
        assert!(v.menu.is_empty() && v.hurry);
        assert_eq!(v.you.detail, text::black(EN));
        assert_eq!(v.actions[0].command, Command::MoveNow);
        // Nothing to switch while it thinks.
        ui.apply(&mut s, Command::OpenMore, t(3));
        assert_eq!(shown(&s, &ui).menu.len(), 2);
        let effects = ui.apply(&mut s, Command::MoveNow, t(3)).effects;
        assert!(matches!(effects[..], [Effect::MoveNow]));
        s.on_engine_move(id, position.legal_moves()[0], t(4));
        let View::EngineMove(v) = view(&s, &ui, "Gaia", t(4)) else {
            panic!("its move")
        };
        assert_eq!(v.news, text::now_black(EN));
        assert_eq!(v.undo.map(|a| a.command), Some(Command::SwitchBack));
        // White at the bottom still, as on the board: a8 comes first.
        assert_eq!(
            v.board,
            crate::board::board_view(
                Chess::default().board(),
                Color::White,
                &[
                    (
                        position.legal_moves()[0].from().expect("from"),
                        crate::Mark::Target
                    ),
                    (position.legal_moves()[0].to(), crate::Mark::Target)
                ],
                &[],
                position.legal_moves()[0]
                    .from()
                    .zip(Some(position.legal_moves()[0].to()))
            )
        );
        ui.apply(&mut s, Command::SwitchBack, t(5));
        assert_eq!(shown(&s, &ui).you.detail, mine);
    }

    /// Once the game has gone on, the menu is closed; over, "Set up" is back in the bar.
    #[test]
    fn the_menu_is_the_games() {
        let (mut s, mut ui) = game(gaia());
        ui.apply(&mut s, Command::OpenMore, t(2));
        let mut played = Chess::default();
        let e4 = played
            .legal_moves()
            .into_iter()
            .find(|m| m.to() == "e4".parse().expect("e4"));
        played.play_unchecked(e4.expect("e4"));
        show(&mut s, &mut ui, played.board(), 3);
        assert!(shown(&s, &ui).menu.is_empty());
        let mut kings = Board::empty();
        kings.set_piece_at("e4".parse().expect("e4"), Color::White.king());
        kings.set_piece_at("d5".parse().expect("d5"), Color::Black.king());
        show(&mut s, &mut ui, &kings, 4);
        assert!(commands(&shown(&s, &ui)).contains(&Command::OpenSetup));
    }

    #[test]
    fn an_opening_library_keeps_the_hosts_play_keys() {
        for (host, set) in [("mm4", "hg440"), ("mm5", "hg550")] {
            for selection in ["auto", set] {
                let (mut s, mut ui) = game(Preferences {
                    opponent: Opponent::Vintage,
                    vintage: host.into(),
                    vintage_module: selection.into(),
                    ..Preferences::default()
                });
                ui.found(crate::Found::VintageModules(vec![crate::VintageModule {
                    host,
                    set,
                    name: set,
                    automatic: true,
                }]));
                ui.apply(&mut s, Command::OpenMore, t(2));
                assert!(
                    shown(&s, &ui)
                        .menu
                        .iter()
                        .any(|row| row.command == Command::SwitchSides)
                );
                ui.apply(&mut s, Command::SwitchSides, t(3));
                assert_eq!(s.human(), Color::Black);
                assert!(commands(&shown(&s, &ui)).contains(&Command::MoveNow));
                let reply = ui.apply(&mut s, Command::MoveNow, t(4));
                assert!(matches!(reply.effects[..], [Effect::MoveNow]));
            }
        }
    }

    #[test]
    fn a_cartridge_program_does_not_inherit_the_keyboard() {
        let (mut s, mut ui) = game(Preferences {
            opponent: Opponent::Vintage,
            vintage: "chessmstdm".into(),
            vintage_module: "pm10".into(),
            ..Preferences::default()
        });
        ui.found(crate::Found::VintageModules(vec![crate::VintageModule {
            host: "chessmstdm",
            set: "pm10",
            name: "PM10",
            automatic: false,
        }]));
        assert!(!ui.moves_now() && !ui.switches_sides());
        ui.apply(&mut s, Command::SwitchSides, t(2));
        assert_eq!(s.human(), Color::White);
    }

    /// A machine without the keys has neither the button nor the row; the commands do nothing.
    #[test]
    fn a_machine_without_the_keys() {
        let prefs = Preferences {
            opponent: Opponent::Vintage,
            vintage: "turochamp".into(),
            ..Preferences::default()
        };
        let (mut s, mut ui) = game(prefs);
        assert!(!ui.switches_sides() && !ui.moves_now());
        ui.apply(&mut s, Command::OpenMore, t(2));
        assert_eq!(shown(&s, &ui).menu.len(), 2);
        assert!(
            ui.apply(&mut s, Command::SwitchSides, t(2))
                .effects
                .is_empty()
        );
        assert_eq!(s.human(), Color::White);
    }

    #[test]
    fn the_saved_game_tells_the_changes() {
        let (_, ui) = game(gaia());
        let mut game = femtochess_core::game::Game::new();
        for _ in 0..4 {
            let m = game.current().legal_moves()[0];
            game.play(m);
        }
        let finished = FinishedGame {
            aids: femtochess_core::session::Aids::default(),
            recorded: false,
            id: 1,
            game,
            human: Color::White,
            switches: vec![0, 3],
            end: None,
            online: false,
            two_players: false,
        };
        let mut notes = Vec::new();
        ui.note_switches(&finished, &mut notes);
        let comments: Vec<Option<&str>> = notes
            .iter()
            .map(|n| n.as_ref()?.comment.as_deref())
            .collect();
        assert_eq!(
            comments,
            [
                Some(text::sides_switched(EN, Color::Black).as_str()),
                None,
                Some(text::sides_switched(EN, Color::White).as_str()),
                None
            ]
        );
    }
}
