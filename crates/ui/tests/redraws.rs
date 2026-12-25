//! How much of the screen a change that comes again and again draws: the engines play on the
//! processor that draws, so a clock's second must not draw the whole screen.

use std::error::Error;

use femtochess_ui::platform::{
    self, RenderingRotation, RepaintBufferType, Rgb565Pixel, SoftwarePlatform,
};
use femtochess_ui::{DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::{Language, View, VoiceView, samples};
use slint::ComponentHandle as _;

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
        ("a second of the clock", game, second, 64_365),
        ("one more ply of analysis", analysis, deeper, 176_192),
        ("more of a download", downloading, further, 138_480),
        ("a louder voice", voice(0.4), voice(0.5), 106_170),
    ])
}

#[test]
fn a_change_that_comes_again_draws_little() -> Result<(), Box<dyn Error>> {
    SoftwarePlatform::install()?;
    let window = DeviceWindow::new()?;
    platform::set_size(window.window(), WIDTH, HEIGHT);
    window.show()?;
    let screen = Screen::new(window, |_| {});
    let window = screen.window().window();
    platform::set_frames(
        window,
        RepaintBufferType::ReusedBuffer,
        RenderingRotation::NoRotation,
    );
    let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
    let mut over = Vec::new();
    for (name, before, after, limit) in changes()? {
        screen.show(before);
        platform::render(window, &mut frame).ok_or("not drawn")?;
        frame.fill(UNDRAWN);
        screen.show(after);
        platform::render_if_needed(window, &mut frame).ok_or("not drawn")?;
        let drawn = frame.iter().filter(|&&pixel| pixel != UNDRAWN).count();
        if drawn > limit {
            over.push(format!("{name}: {drawn} pixels, over {limit}"));
        }
    }
    assert!(over.is_empty(), "drawn again:\n  {}", over.join("\n  "));
    Ok(())
}
