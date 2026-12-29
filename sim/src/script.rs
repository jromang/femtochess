//! The scripted runs: the application without a window, touched and played on as a list of steps
//! says, its screens saved on the way.

mod capabilities;
mod game;

use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Duration;

use femtochess_app::App;
use femtochess_core::session::Phase;
use femtochess_ui::{DeviceWindow, ScreenId};
use slint::ComponentHandle;

use crate::board::Emulated;
use crate::{Args, Error, picture};

/// How long a step is waited for.
const PATIENCE: Duration = Duration::from_secs(60);

/// What a script sees, and acts on.
pub(crate) struct Stage<'a> {
    pub(crate) app: &'a App,
    pub(crate) device: &'a DeviceWindow,
    pub(crate) emulated: Option<&'a Emulated>,
}

impl Stage<'_> {
    fn shows(&self, screen: ScreenId) -> bool {
        self.device.get_screen() == screen
    }

    fn phase(&self) -> Phase {
        self.app.session().phase()
    }

    /// Touches the screen, once this tick is over and the application free.
    fn touch(&self, touch: impl FnOnce(DeviceWindow) + Send + 'static) {
        if let Err(e) = self.device.as_weak().upgrade_in_event_loop(touch) {
            eprintln!("the screen is not touched: {e}");
        }
    }
}

/// A window to take a picture of, and the picture's name.
#[derive(Clone, Copy, Debug)]
enum Picture {
    None,
    Device(&'static str),
    Eboard(&'static str),
}

/// One step of a script.
#[derive(Clone, Copy, Debug)]
struct Step {
    /// The least time since the step before.
    after: Duration,
    when: fn(&Stage<'_>) -> bool,
    picture: Picture,
    then: fn(&Stage<'_>),
}

/// A script being played.
#[derive(Debug)]
pub(crate) struct Script {
    steps: &'static [Step],
    /// The step waited for, and since when.
    at: usize,
    since: Duration,
    folder: PathBuf,
    pictures: usize,
}

impl Script {
    /// The command line's, if it names one, its folder made.
    pub(crate) fn asked(args: &Args) -> Result<Option<Script>, Error> {
        let (steps, folder): (&[Step], _) = match (&args.capabilities_demo, &args.snapshots) {
            (Some(folder), _) if args.battery.is_some() => (&capabilities::BATTERY, folder),
            (Some(folder), _) => (&capabilities::STEPS, folder),
            (None, Some(folder)) => (&game::STEPS, folder),
            (None, None) => return Ok(None),
        };
        std::fs::create_dir_all(folder)?;
        Ok(Some(Script {
            steps,
            at: 0,
            since: Duration::ZERO,
            folder: folder.clone(),
            pictures: 0,
        }))
    }

    /// Goes on, once a tick, until the last step is done or one never comes.
    pub(crate) fn advance(&mut self, stage: &Stage<'_>) -> ControlFlow<Result<(), Error>> {
        let Some(step) = self.steps.get(self.at) else {
            return ControlFlow::Break(Ok(()));
        };
        let now = stage.app.now();
        let waited = now.saturating_sub(self.since);
        if waited >= step.after && (step.when)(stage) {
            if let Err(e) = self.take(step.picture, stage) {
                return ControlFlow::Break(Err(e));
            }
            (step.then)(stage);
            self.at += 1;
            self.since = now;
        } else if waited > PATIENCE {
            return ControlFlow::Break(Err(Error::Stalled {
                step: self.at,
                screen: stage.device.get_screen(),
            }));
        }
        ControlFlow::Continue(())
    }

    /// Saves a picture, numbered in the order of the script.
    fn take(&mut self, picture: Picture, stage: &Stage<'_>) -> Result<(), Error> {
        let (Picture::Device(name) | Picture::Eboard(name)) = picture else {
            return Ok(());
        };
        let path = self.folder.join(format!("{:02}-{name}.ppm", self.pictures));
        match (picture, stage.emulated) {
            (Picture::Eboard(_), Some(emulated)) => picture::save(&emulated.window, &path)?,
            _ => picture::save(stage.device, &path)?,
        }
        println!("saved {}", path.display());
        self.pictures += 1;
        Ok(())
    }
}
