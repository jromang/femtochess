//! What the screen shows.

use femtochess_ui::Screen;
use femtochess_ui_model as ui_model;

use crate::App;

impl App {
    /// Shows the view on the device's screen (it is drawn again only where it changed).
    pub fn draw(&self, screen: &Screen) {
        screen.window().set_screen_off(self.ui.screen_off());
        if self.ui.screen_off() {
            return;
        }
        screen.show(ui_model::view(
            &self.session,
            &self.ui,
            &self.opponent,
            self.now(),
        ));
        screen.window().set_link_status(
            ui_model::text::link_status(self.ui.language(), &self.link_status).into(),
        );
    }
}
