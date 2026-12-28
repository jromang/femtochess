//! An engine worker owns both the guided position and the optional manual copy.
//! A command has one reply. The UI can keep drawing while the machine runs.
use crate::Engine;
use shakmaty::Chess;
use std::sync::mpsc::Sender;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Display {
    Digits([u8; 4]),
    Lines([String; 2]),
}

#[derive(Clone, Debug)]
pub struct Frame {
    pub display: Display,
    /// Fluent identifiers in keypad order. The reset key is separate.
    pub keys: &'static [&'static str],
    pub levels: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Down(usize),
    Up,
    Refresh,
    Level(u8),
    Reset,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Failure {
    #[error("no manual controls")]
    Unsupported,
    #[error("no snapshot for this position")]
    Position,
    #[error("invalid key sequence")]
    Key,
    #[error("machine halted")]
    Halted,
}

pub trait Panel: Send {
    fn step(&mut self, input: Input) -> Result<Frame, Failure>;
}

#[derive(Debug)]
pub enum Action {
    Open(Box<Chess>),
    Input(Input),
    Close,
}

pub type Response = Result<Frame, Failure>;

pub(crate) struct Request {
    pub action: Action,
    pub reply: Sender<Response>,
}

impl Request {
    pub(crate) fn run(self, engine: &mut dyn Engine, panel: &mut Option<Box<dyn Panel>>) {
        let response = match self.action {
            Action::Open(position) => {
                *panel = None;
                engine.open_panel(&position).and_then(|mut machine| {
                    let frame = machine.step(Input::Refresh)?;
                    *panel = Some(machine);
                    Ok(frame)
                })
            }
            Action::Input(input) => panel
                .as_mut()
                .ok_or(Failure::Position)
                .and_then(|machine| machine.step(input)),
            Action::Close => {
                *panel = None;
                return;
            }
        };
        if self.reply.send(response).is_err() {
            // Dropping the receiver withdraws the request, including a held key.
            *panel = None;
        }
    }
}
