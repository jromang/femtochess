//! A touch panel that tells only where its finger is now (the CoreP4X's CST3530), read on a
//! thread of its own: the finger's changes, as the window's pointer events, wait in a channel for
//! the application's loop, which gives them to the window at its next turn ([`read_on_thread`]).
//!
//! Read by the loop itself, between two of its turns, a tap that began and ended within one turn
//! left nothing to read: the panel had no finger any more. Turns of 100 to 300 ms happen (under
//! esp-emu, whose taps last 150 ms: Gaia's thread started with a game, the opening tree read on the
//! card for the tutor, a game saved), and a tap there was lost (the tutor's run tapped Hint, and
//! no hint was ever asked for). Read on a thread of its own, at a higher priority than the loop's,
//! the panel is read while the loop works, and the tap's press and release wait for it.

use std::io;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use slint::LogicalPosition;
use slint::platform::{PointerEventButton, WindowEvent};

/// The window's pointer events from the finger `before` to the finger `now` (where each is, in
/// the window's coordinates, or none): put down (pressed), moved, lifted (released, then the
/// pointer gone, as on a touch screen).
pub fn transitions(
    before: Option<LogicalPosition>,
    now: Option<LogicalPosition>,
) -> Vec<WindowEvent> {
    let button = PointerEventButton::Left;
    match (before, now) {
        (None, Some(position)) => vec![WindowEvent::PointerPressed { position, button }],
        (Some(was), Some(position)) if was != position => {
            vec![WindowEvent::PointerMoved { position }]
        }
        (Some(position), None) => vec![
            WindowEvent::PointerReleased { position, button },
            WindowEvent::PointerExited,
        ],
        _ => Vec::new(),
    }
}

/// Reads a touch panel with `read` every `period`, on the thread `start` starts: the pointer
/// events of each reading ([`transitions`]), in their order, wait in the channel returned until
/// the application's loop takes them. The thread ends at its first event once the channel's
/// receiver is dropped.
pub fn read_on_thread(
    mut read: impl FnMut() -> Vec<WindowEvent> + Send + 'static,
    period: Duration,
    start: impl FnOnce(Box<dyn FnOnce() + Send>) -> io::Result<()>,
) -> io::Result<Receiver<WindowEvent>> {
    let (events, received) = mpsc::channel();
    start(Box::new(move || {
        loop {
            for event in read() {
                if events.send(event).is_err() {
                    return;
                }
            }
            std::thread::sleep(period);
        }
    }))?;
    Ok(received)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// A tap of 150 ms (esp-emu's) while the application's loop is busy for 500 ms: read on a
    /// thread of its own, the panel tells of the tap, whose press and release wait for the loop;
    /// read by the loop itself, before its busy turn and after it, the panel had no finger either
    /// time, and the tap was lost.
    #[test]
    fn a_tap_while_the_loop_is_busy_reaches_the_window() {
        let started = Instant::now();
        let tap = LogicalPosition::new(53.0, 437.0);
        // The panel: the finger down from 100 ms to 250 ms.
        let panel = move || {
            let at = started.elapsed();
            (at >= Duration::from_millis(100) && at < Duration::from_millis(250)).then_some(tap)
        };
        // Read by the loop: before its turn, then after it.
        let before = panel();
        let mut down = None;
        let read = move || {
            let now = panel();
            let events = transitions(down, now);
            down = now;
            events
        };
        let events = read_on_thread(read, Duration::from_millis(20), |run| {
            std::thread::Builder::new().spawn(run).map(|_| ())
        })
        .expect("a thread");
        // The loop's busy turn.
        std::thread::sleep(Duration::from_millis(500));
        let after = panel();
        assert!(
            transitions(before, after).is_empty(),
            "read by the loop, the tap leaves nothing"
        );
        let taken: Vec<WindowEvent> = events.try_iter().collect();
        assert!(
            matches!(
                taken[..],
                [
                    WindowEvent::PointerPressed { position: p, .. },
                    WindowEvent::PointerReleased { position: r, .. },
                    WindowEvent::PointerExited,
                ] if p == tap && r == tap
            ),
            "{taken:?}"
        );
    }

    /// The finger's changes: put down, moved, held still (nothing), lifted.
    #[test]
    fn a_fingers_changes_are_the_pointers_events() {
        let (a, b) = (
            LogicalPosition::new(1.0, 2.0),
            LogicalPosition::new(3.0, 4.0),
        );
        assert!(matches!(
            transitions(None, Some(a))[..],
            [WindowEvent::PointerPressed { position, .. }] if position == a
        ));
        assert!(matches!(
            transitions(Some(a), Some(b))[..],
            [WindowEvent::PointerMoved { position }] if position == b
        ));
        assert!(transitions(Some(b), Some(b)).is_empty());
        assert!(transitions(None, None).is_empty());
        assert!(matches!(
            transitions(Some(b), None)[..],
            [
                WindowEvent::PointerReleased { position, .. },
                WindowEvent::PointerExited
            ] if position == b
        ));
    }
}
