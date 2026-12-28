//! The manual keypad is independent of the guided board.
use femtochess_engines::panel::Display;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    Down(usize),
    Up,
    More,
    Reset,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PanelView {
    pub title: String,
    pub speed: String,
    pub display: Option<Display>,
    pub keys: Vec<String>,
    pub held: Option<usize>,
    pub status: String,
    pub more: String,
    pub reset: String,
    pub close: String,
}
