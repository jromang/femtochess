//! Faults made on purpose, to see what the next starts make of them (#278). Never in a release.
//!
//! - Built with `faults`, for a real board: one start after the other, by itself, each kind of
//!   crash of [`TOUR`]. The console tells them, and so does the card's `logs/crash.txt`. Some eight
//!   minutes; the NVS keeps where it is, and that it was done.
//! - Built with `emu`: the one that the card's file asks for (`tools/esp-emu/run.py --scenario
//!   crash`).

use std::time::{Duration, Instant};

use femtochess_platform::{Content, Store};
use femtochess_update::image::TEST_BUILD_MARK;
use log::{info, warn};

use crate::nvs::NvsStore;

/// The card's file that asks for a fault, by its word.
const FILE: &str = "emu-fault.txt";
/// The NVS's key of the tour's next fault.
const TOUR_KEY: &str = "fault-tour";
/// How long the application runs before a fault: its first screen drawn, or, in the tour, the start
/// confirmed, so that it counts as a good one.
const AFTER: Duration = Duration::from_secs(8);
const AFTER_CONFIRMED: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// The interface's thread panics.
    Panic,
    /// It executes an instruction that is none: ESP-IDF's handler, with no message of ours.
    Illegal,
    /// It answers no more.
    Freeze,
    /// It restarts as the player asks, for the next fault to be the first in a row.
    Restart,
    /// The application crashes on the card's content, at each start that reads it.
    Content,
}

const TOUR: [(&str, Fault); 5] = [
    ("panic", Fault::Panic),
    ("illegal", Fault::Illegal),
    ("freeze", Fault::Freeze),
    ("restart", Fault::Restart),
    ("content", Fault::Content),
];
const DONE: &str = "done";

/// The fault of this start.
pub(crate) struct Planned {
    fault: Option<Fault>,
    from: Instant,
    after: Duration,
    /// Where the tour is kept, and its fault after this one.
    next: Option<(NvsStore, &'static str)>,
}

/// Says on the console what this build is: the mark that `release-tool` looks for, so that no such
/// build is ever signed for boards.
pub(crate) fn announce() {
    let mark = std::hint::black_box(TEST_BUILD_MARK);
    warn!("{}", String::from_utf8_lossy(mark));
}

/// The fault to come, if any, when the start does this with the card's `content`.
pub(crate) fn planned(content: Content, store: NvsStore) -> Planned {
    let planned = |fault, after, next| Planned {
        fault,
        from: Instant::now(),
        after,
        next,
    };
    if !cfg!(feature = "faults") {
        return planned(asked_by_the_card(content), AFTER, None);
    }
    let step = store.get(TOUR_KEY);
    let step = step.as_deref().unwrap_or(TOUR[0].0.as_bytes());
    let at = TOUR.iter().position(|(name, _)| name.as_bytes() == step);
    let Some(at) = at else {
        info!("fault: the tour is done");
        return planned(None, AFTER_CONFIRMED, None);
    };
    let next = TOUR.get(at + 1).map_or(DONE, |(name, _)| name);
    let (name, fault) = TOUR[at];
    if content == Content::LeftOut {
        // The content's crashes led here.
        let mut last = planned(None, AFTER_CONFIRMED, Some((store, DONE)));
        last.step_over();
        info!("fault: without the card's content: the tour is done");
        return last;
    }
    info!("fault: {} of {}: {name}", at + 1, TOUR.len());
    planned(Some(fault), AFTER_CONFIRMED, Some((store, next)))
}

/// What the card's file asks for: once, but for its content.
fn asked_by_the_card(content: Content) -> Option<Fault> {
    let path = std::path::Path::new(crate::SD).join(FILE);
    let asked = std::fs::read_to_string(&path)
        .ok()
        .filter(|_| content == Content::Read)?;
    let (_, fault) = TOUR.iter().find(|(name, _)| *name == asked.trim())?;
    info!("fault: the card asks for {fault:?}");
    if *fault != Fault::Content
        && let Err(e) = std::fs::remove_file(&path)
    {
        warn!("fault: {FILE} stays, no fault: {e}");
        return None;
    }
    Some(*fault)
}

impl Planned {
    /// The application reads the ROMs: where a card may crash it.
    pub(crate) fn read_roms(&self) {
        if self.fault == Some(Fault::Content) {
            fail("this card's content crashes the application");
        }
    }

    /// The fault, when its time has come: from the interface's loop.
    pub(crate) fn happen(&mut self) {
        let Some(fault) = self.fault.filter(|_| self.from.elapsed() > self.after) else {
            return;
        };
        self.fault = None;
        self.step_over();
        match fault {
            Fault::Panic => fail("a panic asked for"),
            Fault::Illegal => {
                info!("fault: an illegal instruction");
                // SAFETY: the instruction only raises the exception that ends the firmware.
                unsafe { std::arch::asm!("unimp") }
            }
            Fault::Freeze => {
                info!("fault: the interface's thread stops here");
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
            Fault::Restart => {
                info!("fault: a restart, as the player's");
                esp_idf_svc::hal::reset::restart();
            }
            Fault::Content => {}
        }
    }

    /// The tour's next start makes the next fault.
    fn step_over(&mut self) {
        if let Some((store, next)) = &mut self.next
            && let Err(e) = store.set(TOUR_KEY, next.as_bytes())
        {
            warn!("fault: the tour does not go on: {e}");
        }
    }
}

/// A panic made on purpose.
pub(crate) fn fail(why: &str) -> ! {
    panic!("on purpose: {why}")
}
