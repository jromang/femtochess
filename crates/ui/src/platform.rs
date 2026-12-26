//! The board's way of drawing: Slint's software renderer into memory, at scale 1, in the 16-bit
//! RGB565 of the CoreP4X's LCD, with no window system. The boards draw with it, and so do the
//! simulator's scripted runs (`--snapshots`, `--capabilities-demo`): a frame drawn
//! here is the board's pixels exactly, its pre-rendered glyphs, anti-aliasing and 16-bit colours.
//!
//! A window is drawn when asked ([`render`]), or when it changed ([`render_if_needed`], a board's
//! loop at each tick); a board then hands the frame to its LCD. The event loop runs Slint's timers
//! and what other threads send to it.
//!
//! By default a window's frames are drawn whole, the right way up. A board that draws straight
//! into its panel's frame buffers says how ([`set_frames`]): two buffers shown in turn get only
//! what changed since each was last drawn ([`RepaintBufferType::SwappedBuffers`]), and a panel
//! mounted upside down gets its frames turned ([`RenderingRotation::Rotate180`]), at no cost. The
//! frames are the same pixels, turned: their checksum in the reading order
//! ([`checksum_upside_down`]) is the PC's.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::MinimalSoftwareWindow;
pub use slint::platform::software_renderer::{RenderingRotation, RepaintBufferType, Rgb565Pixel};
use slint::platform::{EventLoopProxy, Platform, WindowAdapter};
use slint::{EventLoopError, PhysicalSize, PlatformError};

thread_local! {
    /// The windows drawn so far, to render them on request, each with how its frames are drawn.
    static WINDOWS: RefCell<Vec<Drawn>> = const { RefCell::new(Vec::new()) };
}

/// A window this platform draws, and how its frames are drawn ([`set_frames`]).
#[derive(Clone)]
struct Drawn {
    window: Rc<MinimalSoftwareWindow>,
    buffers: RepaintBufferType,
    rotation: RenderingRotation,
}

enum Wake {
    Run(Box<dyn FnOnce() + Send>),
    Quit,
}

/// Slint's platform for drawing into memory.
pub struct SoftwarePlatform {
    wake: Sender<Wake>,
    woken: Receiver<Wake>,
    /// Slint's clock (its timers and animations); a board's Slint, without std, has none.
    started: Instant,
}

impl std::fmt::Debug for SoftwarePlatform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoftwarePlatform").finish_non_exhaustive()
    }
}

impl SoftwarePlatform {
    /// Makes Slint draw into memory from now on; before any window is created. Once a process:
    /// Slint keeps the event loop's proxy for good.
    pub fn install() -> Result<(), PlatformError> {
        let (wake, woken) = mpsc::channel();
        let started = Instant::now();
        slint::platform::set_platform(Box::new(SoftwarePlatform {
            wake,
            woken,
            started,
        }))
        .map_err(|e| PlatformError::Other(e.to_string()))
    }
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOWS.with(|w| {
            w.borrow_mut().push(Drawn {
                window: window.clone(),
                buffers: RepaintBufferType::NewBuffer,
                rotation: RenderingRotation::NoRotation,
            });
        });
        Ok(window)
    }

    fn run_event_loop(&self) -> Result<(), PlatformError> {
        loop {
            slint::platform::update_timers_and_animations();
            let wait = slint::platform::duration_until_next_timer_update()
                .unwrap_or(Duration::from_millis(100));
            match self.woken.recv_timeout(wait) {
                Ok(Wake::Run(f)) => f(),
                Ok(Wake::Quit) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(Mutex::new(self.wake.clone()))))
    }

    fn duration_since_start(&self) -> Duration {
        self.started.elapsed()
    }
}

struct Proxy(Mutex<Sender<Wake>>);

impl Proxy {
    fn send(&self, wake: Wake) -> Result<(), EventLoopError> {
        self.0
            .lock()
            .map_err(|_| EventLoopError::EventLoopTerminated)?
            .send(wake)
            .map_err(|_| EventLoopError::EventLoopTerminated)
    }
}

impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        self.send(Wake::Quit)
    }

    fn invoke_from_event_loop(
        &self,
        event: Box<dyn FnOnce() + Send>,
    ) -> Result<(), EventLoopError> {
        self.send(Wake::Run(event))
    }
}

/// Gives a window its size: there is no window manager to do it.
pub fn set_size(window: &slint::Window, width: u32, height: u32) {
    window.set_size(PhysicalSize::new(width, height));
}

/// Says how `window`'s frames are drawn from now on: what the frames given to [`render`] and
/// [`render_if_needed`] hold (`buffers`; `SwappedBuffers`: two frames given in turn, each drawn
/// again only where the window changed since it was last drawn; by default `NewBuffer`, each
/// drawn whole), and how they are turned (`rotation`; `Rotate180`: a panel mounted upside down;
/// by default none). The touches are still given to the window the right way up. False when this
/// platform does not draw `window`.
pub fn set_frames(
    window: &slint::Window,
    buffers: RepaintBufferType,
    rotation: RenderingRotation,
) -> bool {
    WINDOWS.with(|w| {
        let mut windows = w.borrow_mut();
        let Some(drawn) = windows
            .iter_mut()
            .find(|candidate| std::ptr::eq(candidate.window.window(), window))
        else {
            return false;
        };
        drawn.buffers = buffers;
        drawn.rotation = rotation;
        drawn.window.request_redraw();
        true
    })
}

/// Draws `window` into `frame`, its rows one after the other, as the board's LCD takes them:
/// whole, unless its frames are swapped buffers (then what changed since `frame` was last drawn,
/// [`set_frames`]). Its size, or `None` when the window is not drawn by this platform or `frame`
/// is smaller than it.
pub fn render(window: &slint::Window, frame: &mut [Rgb565Pixel]) -> Option<PhysicalSize> {
    let (drawn, size) = adapter(window, frame)?;
    drawn.window.request_redraw();
    draw(&drawn, frame);
    Some(size)
}

/// Draws `window` into `frame` if anything on it changed since it was last drawn (a new view, an
/// animation): a board's loop calls it at each tick and hands the frame to its LCD when it was
/// drawn. Its size then, else `None` (nothing changed, or as [`render`]).
pub fn render_if_needed(window: &slint::Window, frame: &mut [Rgb565Pixel]) -> Option<PhysicalSize> {
    let (drawn, size) = adapter(window, frame)?;
    draw(&drawn, frame).then_some(size)
}

/// The window's adapter, rotation and size, when this platform draws it and `frame` holds it.
fn adapter(window: &slint::Window, frame: &[Rgb565Pixel]) -> Option<(Drawn, PhysicalSize)> {
    let drawn = WINDOWS.with(|w| {
        w.borrow()
            .iter()
            .find(|candidate| std::ptr::eq(candidate.window.window(), window))
            .cloned()
    })?;
    let size = drawn.window.size();
    (frame.len() >= size.width as usize * size.height as usize).then_some((drawn, size))
}

/// Draws the window into `frame` if it needs it; whether it did.
fn draw(drawn: &Drawn, frame: &mut [Rgb565Pixel]) -> bool {
    let size = drawn.window.size();
    // A row of the frame is the window's height long when the window is turned a quarter.
    let stride = match drawn.rotation {
        RenderingRotation::Rotate90 | RenderingRotation::Rotate270 => size.height,
        _ => size.width,
    } as usize;
    drawn.window.draw_if_needed(|renderer| {
        renderer.set_repaint_buffer_type(drawn.buffers);
        renderer.set_rendering_rotation(drawn.rotation);
        renderer.render(frame, stride);
    })
}

/// A pixel widened back to 8 bits a channel, as an image file has it.
pub fn rgb888(pixel: Rgb565Pixel) -> [u8; 3] {
    let widen = |value: u16, bits: u32| {
        let v = u32::from(value);
        ((v << (8 - bits)) | (v >> (2 * bits - 8))) as u8
    };
    [
        widen(pixel.0 >> 11, 5),
        widen((pixel.0 >> 5) & 0x3f, 6),
        widen(pixel.0 & 0x1f, 5),
    ]
}

/// A frame's FNV-1a hash, to compare the board's frames with the PC's.
pub fn checksum(frame: &[Rgb565Pixel]) -> u32 {
    fnv(frame.iter())
}

/// The hash of a frame drawn upside down ([`RenderingRotation::Rotate180`]), in the reading
/// order (its pixels from the last to the first): the [`checksum`] of the same window drawn the
/// right way up, the PC's.
pub fn checksum_upside_down(frame: &[Rgb565Pixel]) -> u32 {
    fnv(frame.iter().rev())
}

/// FNV-1a over the pixels' bytes, little end first.
fn fnv<'a>(pixels: impl Iterator<Item = &'a Rgb565Pixel>) -> u32 {
    pixels.fold(0x811c_9dc5, |hash, pixel| {
        pixel
            .0
            .to_le_bytes()
            .iter()
            .fold(hash, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
    })
}

#[cfg(test)]
mod tests {
    use slint::ComponentHandle;

    use super::*;
    use crate::{BootStage, DeviceWindow, HEIGHT, Screen, ScreenId, WIDTH, sample};

    /// The checks, on one platform (once a process).
    #[test]
    fn drawing() -> Result<(), PlatformError> {
        SoftwarePlatform::install()?;
        wake_touch_only_wakes()?;
        a_window_is_drawn_again_only_when_it_changed()?;
        frames_drawn_upside_down_into_swapped_buffers_are_the_pcs()
    }

    fn wake_touch_only_wakes() -> Result<(), PlatformError> {
        use femtochess_ui_model::Command;
        let window = DeviceWindow::new()?;
        set_size(window.window(), WIDTH, HEIGHT);
        window.show()?;
        let commands = Rc::new(RefCell::new(Vec::new()));
        let received = Rc::clone(&commands);
        let screen = Screen::new(window, move |cmd| received.borrow_mut().push(cmd));
        let device = screen.window();
        device.set_screen(ScreenId::Home);
        let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
        let play = Some(slint::LogicalPosition::new(120., 100.));
        let tap = || {
            for event in crate::touch::transitions(None, play)
                .into_iter()
                .chain(crate::touch::transitions(play, None))
            {
                device.window().dispatch_event(event);
            }
        };
        device.set_screen_off(true);
        render(device.window(), &mut frame);
        assert!(frame.iter().all(|pixel| rgb888(*pixel) == [0, 0, 0]));
        tap();
        assert_eq!(*commands.borrow(), [Command::Wake]);
        device.set_screen_off(false);
        render(device.window(), &mut frame);
        tap();
        assert_eq!(*commands.borrow(), [Command::Wake, Command::OpenNewGame]);
        Ok(())
    }

    /// A board's loop draws the window when it changed, and only then.
    fn a_window_is_drawn_again_only_when_it_changed() -> Result<(), PlatformError> {
        use std::time::Duration;

        use femtochess_core::preferences::{Opponent, Preferences};
        use femtochess_core::session::{Session, Settings};
        use femtochess_ui_model::{self as ui_model, Ui};

        let screen = device()?;
        let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
        let window = screen.window().window();
        screen.show(sample::start_of_game());
        assert!(render_if_needed(window, &mut frame).is_some());
        let game = checksum(&frame);
        assert!(render_if_needed(window, &mut frame).is_none());
        // The same view again: nothing to draw.
        screen.show(sample::start_of_game());
        assert!(render_if_needed(window, &mut frame).is_none());
        // Another (no game yet, Home's set-up screen): drawn again, as `render` draws it.
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let mut waiting = Session::new(Settings::default());
        let set_up = ui_model::HostEvent::Command(ui_model::Command::SetUpPieces);
        ui.on(&mut waiting, set_up, Duration::ZERO);
        screen.show(ui_model::view(&waiting, &ui, "Maia", Duration::ZERO));
        assert!(render_if_needed(window, &mut frame).is_some());
        assert_ne!(checksum(&frame), game);
        let mut again = vec![Rgb565Pixel::default(); frame.len()];
        assert!(render(window, &mut again).is_some());
        assert_eq!(checksum(&again), checksum(&frame));
        // What the e-board's link says, shown on this screen: drawn again.
        screen.window().set_link_status("Board lost".into());
        assert!(render_if_needed(window, &mut frame).is_some());
        // Too small a frame is not drawn into.
        screen.window().set_link_status("".into());
        assert!(render_if_needed(window, &mut frame[..10]).is_none());
        Ok(())
    }

    /// A change of what the screen shows.
    type Change = Box<dyn Fn(&Screen)>;

    /// The screen's changes, from a game about to start: the first move, no game (Home, then its
    /// set-up screen), the e-board lost and found again (shown on that screen), the game again.
    fn changes() -> Vec<Change> {
        use std::time::Duration;

        use femtochess_core::board::{Orientation, codes_from_board};
        use femtochess_core::preferences::{Opponent, Preferences};
        use femtochess_core::session::{Session, Settings};
        use femtochess_core::shakmaty::{Board, Chess, Move, Position, Role, Square};
        use femtochess_ui_model::{self as ui_model, Ui};

        let after_e4 = |screen: &Screen| {
            let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
            let mut session = Session::new(Settings::default());
            let start = Board::new();
            session.on_board(
                &codes_from_board(&start, Orientation::WhiteBottom),
                Duration::ZERO,
            );
            let e4 = Move::Normal {
                role: Role::Pawn,
                from: Square::E2,
                capture: None,
                to: Square::E4,
                promotion: None,
            };
            let Ok(played) = Chess::default().play(e4) else {
                return;
            };
            session.on_board(
                &codes_from_board(played.board(), Orientation::WhiteBottom),
                Duration::from_secs(3),
            );
            screen.show(ui_model::view(
                &session,
                &ui,
                "Maia",
                Duration::from_secs(3),
            ));
        };
        let home = |screen: &Screen| {
            let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
            let session = Session::new(Settings::default());
            screen.show(ui_model::view(&session, &ui, "Maia", Duration::ZERO));
        };
        let waiting = |screen: &Screen| {
            let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
            let mut session = Session::new(Settings::default());
            let set_up = ui_model::HostEvent::Command(ui_model::Command::SetUpPieces);
            ui.on(&mut session, set_up, Duration::ZERO);
            screen.show(ui_model::view(&session, &ui, "Maia", Duration::ZERO));
        };
        let boot = |stage| -> Change {
            Box::new(move |screen| {
                screen
                    .window()
                    .show_boot(stage, femtochess_ui_model::Language::Fr);
            })
        };
        vec![
            boot(BootStage::Hardware),
            boot(BootStage::Tables),
            boot(BootStage::Engine),
            boot(BootStage::Openings),
            boot(BootStage::Roms {
                checked: 0,
                total: 413,
            }),
            boot(BootStage::Roms {
                checked: 209,
                total: 413,
            }),
            boot(BootStage::Roms {
                checked: 413,
                total: 413,
            }),
            Box::new(|screen| screen.show(sample::start_of_game())),
            Box::new(after_e4),
            Box::new(home),
            Box::new(waiting),
            Box::new(|screen| screen.window().set_link_status("Board lost".into())),
            Box::new(|screen| screen.window().set_link_status("".into())),
            Box::new(|screen| screen.show(sample::start_of_game())),
            Box::new(after_e4),
        ]
    }

    /// The device's window, shown on this thread's platform.
    fn device() -> Result<Screen, PlatformError> {
        let window = DeviceWindow::new()?;
        set_size(window.window(), WIDTH, HEIGHT);
        window.show()?;
        Ok(Screen::new(window, |_| {}))
    }

    /// A board checks its drawing at boot with a frame drawn the right way up into the hidden one
    /// of its panel's two frame buffers: the PC's frame. Then it draws upside down into them, in
    /// turn, each drawn again only where the screen changed since it was last drawn: at each
    /// change, the frame drawn whole upside down. (Turned, a few glyphs' pixels may round
    /// differently: the "no game" screen's text differs from the PC's frame turned by 888 pixels.)
    fn frames_drawn_upside_down_into_swapped_buffers_are_the_pcs() -> Result<(), PlatformError> {
        let pixels = (WIDTH * HEIGHT) as usize;
        // The PC's frames, and the same drawn whole upside down.
        let pc = device()?;
        let mut frame = vec![Rgb565Pixel::default(); pixels];
        let turned = device()?;
        assert!(set_frames(
            turned.window().window(),
            RepaintBufferType::NewBuffer,
            RenderingRotation::Rotate180
        ));
        let mut whole = vec![Rgb565Pixel::default(); pixels];
        // The board's, its first buffer shown (black), the second hidden.
        let board = device()?;
        let window = board.window().window();
        let mut buffers = [
            vec![Rgb565Pixel::default(); pixels],
            vec![Rgb565Pixel::default(); pixels],
        ];
        let mut hidden = 1;
        pc.window().show_boot(
            BootStage::Hardware,
            femtochess_ui_model::Language::default(),
        );
        render(pc.window().window(), &mut frame);
        board.window().show_boot(
            BootStage::Hardware,
            femtochess_ui_model::Language::default(),
        );
        assert!(render(window, &mut buffers[hidden]).is_some());
        assert_eq!(checksum(&buffers[hidden]), checksum(&frame));
        assert!(set_frames(
            window,
            RepaintBufferType::SwappedBuffers,
            RenderingRotation::Rotate180
        ));
        let mut shown = None;
        for (n, change) in changes().iter().enumerate() {
            change(&turned);
            render(turned.window().window(), &mut whole);
            let wanted = checksum(&whole);
            change(&board);
            if render_if_needed(window, &mut buffers[hidden]).is_some() {
                assert_eq!(checksum(&buffers[hidden]), wanted, "change {n}");
                // Nothing changed since: nothing drawn, the buffers stay as they are.
                assert!(render_if_needed(window, &mut buffers[1 - hidden]).is_none());
                hidden = 1 - hidden;
            } else {
                assert_eq!(Some(wanted), shown, "change {n} not drawn");
            }
            shown = Some(wanted);
        }
        // Upside down: the game screen is the PC's turned, its last pixel drawn first (but for a
        // few glyphs' pixels).
        pc.show(sample::start_of_game());
        render(pc.window().window(), &mut frame);
        board.show(sample::start_of_game());
        assert!(render_if_needed(window, &mut buffers[hidden]).is_some());
        let unlike = |turned: &mut dyn Iterator<Item = &Rgb565Pixel>| {
            frame.iter().zip(turned).filter(|(a, b)| a != b).count()
        };
        assert!(unlike(&mut buffers[hidden].iter().rev()) < pixels / 100);
        assert!(unlike(&mut buffers[hidden].iter()) > pixels / 10);
        Ok(())
    }
}
