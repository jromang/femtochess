//! What the screen shows.

use femtochess_ui::Screen;
use femtochess_ui_model::{self as ui_model, View};

use crate::App;

impl App {
    /// The view on the screen.
    pub fn view(&self) -> View {
        if let Some(panel) = self.panel_view() {
            return View::Panel(panel);
        }
        if let Some(view) = self.import_view() {
            return view;
        }
        if self.session.browser_opponent() || self.session.two_players() {
            return ui_model::view(&self.session, &self.ui, &self.invited_name(), self.now());
        }
        let mut view = ui_model::view(&self.session, &self.ui, self.opponent(), self.now());
        if let View::Game(game) = &mut view
            && !game.menu.is_empty()
            && self.can_open_panel()
        {
            game.menu.insert(
                0,
                ui_model::MenuRow {
                    icon: ui_model::MenuIcon::SetUp,
                    label: self.ui.language().text("panel-open"),
                    detail: self.opponent().into(),
                    command: ui_model::Command::OpenPanel,
                    on: None,
                },
            );
        }
        view
    }

    pub(crate) fn invited_name(&self) -> String {
        ui_model::text::guest(self.ui.language())
    }

    /// The opponent's name, as the screens and the saved games say it.
    pub fn opponent(&self) -> &str {
        self.roster.name()
    }

    /// Shows the view on the device's screen (it is drawn again only where it changed).
    pub fn draw(&self, screen: &Screen) {
        screen.window().set_screen_off(self.ui.screen_off());
        if self.ui.screen_off() {
            return;
        }
        self.show_battery(screen);
        screen.show(self.view());
        screen.window().set_link_status(
            ui_model::text::link_status(self.ui.language(), self.board.status()).into(),
        );
    }
}
