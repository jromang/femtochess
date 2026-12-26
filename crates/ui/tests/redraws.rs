//! What a change that comes again and again costs: the engines play on the processor that draws, so
//! a clock's second must not draw the whole screen, nor a tick without a change do anything. And
//! the finger that is down as it comes loses nothing.

use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

use allocation_counter::measure;

use femtochess_ui::platform::{
    self, RenderingRotation, RepaintBufferType, Rgb565Pixel, SoftwarePlatform,
};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH, touch};
use femtochess_ui_model::{Command, Language, View, VoiceView, samples};
use slint::{ComponentHandle as _, LogicalPosition};

/// The most allocations that such a change makes before it is drawn.
const ALLOCATIONS: u64 = 30;

/// A colour that no screen has: what still has it was not drawn.
const UNDRAWN: Rgb565Pixel = Rgb565Pixel(0xf81f);

fn sample(name: &str) -> Result<View, String> {
    samples::views(Language::En)
        .find_map(|(sample, view)| (sample == name).then_some(view))
        .ok_or(format!("no sample {name}"))
}

/// A change: its name, the views before and after it, and the most pixels it may draw.
type Change = (&'static str, View, View, usize);

fn changes() -> Result<Vec<Change>, Box<dyn Error>> {
    let game = sample("game")?;
    let mut second = game.clone();
    if let View::Game(v) = &mut second {
        v.you.clock = "15:36".into();
    }
    let analysis = sample("analysis")?;
    let mut deeper = analysis.clone();
    if let View::Analysis(v) = &mut deeper {
        v.engine = "Gaia · depth 19".into();
    }
    let downloading = sample("updates-downloading")?;
    let mut further = downloading.clone();
    if let View::Updates(v) = &mut further {
        v.progress = Some(0.6);
    }
    let voice = |level| {
        View::Voice(Box::new(VoiceView {
            progress: Some(("Moves".into(), "12/89".into(), 0.1)),
            line: "Foxtrot 3".into(),
            level: Some(level),
            bar: vec!["Redo".into(), "Pause".into()],
            ..VoiceView::default()
        }))
    };
    Ok(vec![
        ("a second of the clock", game, second, 23_000),
        ("one more ply of analysis", analysis, deeper, 37_000),
        ("more of a download", downloading, further, 68_000),
        ("a louder voice", voice(0.4), voice(0.5), 68_000),
    ])
}

/// The middles of a grid's squares, closer than the smallest button is wide.
fn places() -> impl Iterator<Item = LogicalPosition> {
    let along = || (12_u16..480).step_by(24).map(f32::from);
    along().flat_map(move |y| along().map(move |x| LogicalPosition::new(x, y)))
}

#[test]
fn a_change_that_comes_again_costs_little() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let given: Rc<RefCell<Vec<Command>>> = Rc::default();
    let received = Rc::clone(&given);
    let screen = Screen::new(window, move |command| received.borrow_mut().push(command));
    let window = screen.window().window();
    platform::set_frames(
        window,
        RepaintBufferType::ReusedBuffer,
        RenderingRotation::NoRotation,
    );
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
    let mut over = Vec::new();
    for (name, before, after, limit) in changes()? {
        screen.show(before.clone());
        platform::render(window, &mut frame).ok_or("not drawn")?;

        // The same view, as most ticks have it.
        let same = before.clone();
        let nothing = measure(|| screen.show(same));
        assert_eq!(nothing.count_total, 0, "{name}: the same view allocates");
        assert!(
            platform::render_if_needed(window, &mut frame).is_none(),
            "{name}: the same view is drawn"
        );

        frame.fill(UNDRAWN);
        let next = after.clone();
        let change = measure(|| screen.show(next));
        if change.count_total > ALLOCATIONS {
            over.push(format!("{name}: {} allocations", change.count_total));
        }
        platform::render_if_needed(window, &mut frame).ok_or("not drawn")?;
        let drawn = frame.iter().filter(|&&pixel| pixel != UNDRAWN).count();
        if drawn > limit {
            over.push(format!("{name}: {drawn} pixels, over {limit}"));
        }

        // The finger is down as the change comes: its touch does what it does without it.
        for place in places() {
            let touched = |comes: &View| {
                screen.show(before.clone());
                for event in touch::transitions(None, Some(place)) {
                    window.dispatch_event(event);
                }
                screen.show(comes.clone());
                for event in touch::transitions(Some(place), None) {
                    window.dispatch_event(event);
                }
                given.borrow_mut().drain(..).collect::<Vec<_>>()
            };
            assert_eq!(touched(&after), touched(&before), "{name}, at {place:?}");
        }
    }
    assert!(over.is_empty(), "too much again:\n  {}", over.join("\n  "));
    Ok(())
}
