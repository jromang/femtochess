//! Manual inspection runs on a private copy. Leaving it never replays keys into guided play.
use crate::follow::{Clocked, Halt};
use crate::machines::novag::{diablo, primo};
use femtochess_engines::panel::{Display, Failure, Frame, Input, Panel, Response};
use shakmaty::{File, Rank, Square};

pub fn supported(set: &str) -> bool {
    primo::Model::of_set(set).is_some() || diablo::Model::of_set(set).is_some()
}

pub(crate) trait Controls: Clocked + Send {
    type Key: Copy + Send + 'static;
    const LABELS: &'static [&'static str];
    const KEYS: &'static [Self::Key];
    const LEVELS: u8;
    fn key(&mut self, key: Self::Key, down: bool);
    fn reset(&mut self) -> Result<(), Halt>;
    fn level_square(&mut self, square: Square) -> Result<(), Halt>;
    fn display(&mut self) -> Display;
}

pub(crate) struct Manual<M: Controls> {
    machine: M,
    held: Option<M::Key>,
}

impl<M: Controls> Manual<M> {
    pub(crate) fn new(machine: M) -> Self {
        Self {
            machine,
            held: None,
        }
    }
}

impl<M: Controls> Panel for Manual<M> {
    fn step(&mut self, input: Input) -> Response {
        let run = match (self.held, input) {
            (None, Input::Down(index)) => {
                let key = *M::KEYS.get(index).ok_or(Failure::Key)?;
                self.machine.key(key, true);
                self.held = Some(key);
                // Even a quick tap must span several scans of the keyboard.
                self.machine.run(0.35, &|| false)
            }
            (Some(key), Input::Up) => {
                self.machine.key(key, false);
                self.held = None;
                self.machine.run(0.2, &|| false)
            }
            (None, Input::Reset) => self.machine.reset(),
            (None, Input::Level(n)) if (1..=M::LEVELS).contains(&n) => {
                let offset = u32::from(n - 1);
                self.machine.level_square(Square::from_coords(
                    File::new(offset / 8),
                    Rank::new(offset % 8),
                ))
            }
            (_, Input::Refresh) => self.machine.run(0.1, &|| false),
            _ => return Err(Failure::Key),
        };
        run.map_err(|_| Failure::Halted)?;
        Ok(Frame {
            display: self.machine.display(),
            keys: M::LABELS,
            levels: M::LEVELS,
        })
    }
}
