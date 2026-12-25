//! The screen: the device's UI (`femtochess-ui`) drawn by Slint's software renderer straight into
//! the LCD's frame buffers ([`crate::lcd`]); without an LCD (its set-up failed), into a frame of
//! RGB565 pixels in PSRAM, as the simulator's scripted runs draw. The touches go to the window from
//! the application's loop (`main.rs`, [`crate::touch`]).
//!
//! # Feeding the panel (#153)
//!
//! The DPI driver keeps two frame buffers in PSRAM and streams one to the panel without pause.
//! Slint draws into the other, which is then shown from the end of the frame being sent, with no
//! copy: Slint's swapped buffers (`RepaintBufferType::SwappedBuffers`) draw again only what changed
//! since that buffer was last drawn (this frame's changes and the previous one's). The other way,
//! drawing into a frame of our own then copying what changed into the shown frame buffer through
//! the 2D DMA (`esp_lcd_dpi_panel_enable_dma2d`), would take a third frame (450 KB more PSRAM),
//! the copy's PSRAM traffic, and would tear (the copy lands in the buffer being sent) unless the
//! two frame buffers were kept as well; here two buffers suffice, the budget of the design (0.9 MB).
//!
//! Tearing: a buffer is shown only once drawn, and drawn only once the DMA has left it (two frames
//! after the switch, [`Lcd::wait_frames`]), so a frame is never sent half drawn. What remains: a
//! frame sent while the DMA's interrupt is held off (a flash write, the NVS's game in progress
//! after each move, holds interrupts not in IRAM, as in the factory firmware): the DMA restarts
//! late, a frame may be missed or underrun (the driver logs underruns) until the write ends.
//!
//! # Orientation
//!
//! The factory firmware turns its UI by 180° (`set_lvgl_rotation(LV_DISPLAY_ROTATION_180)`, LVGL
//! turning each frame in software): Slint draws each frame turned ([`UPSIDE_DOWN`]), at no cost.
//! The touches are turned the same way ([`crate::touch`]).

use std::time::{Duration, Instant};

use femtochess_ui::platform::{
    self, RenderingRotation, RepaintBufferType, Rgb565Pixel, SoftwarePlatform,
};
use femtochess_ui::slint::{ComponentHandle, PlatformError};
use femtochess_ui::{BootStage, DeviceWindow, HEIGHT, Screen, WIDTH};
use femtochess_ui_model::installing_view;
use log::{info, warn};

use crate::board::{self, Board};
use crate::lcd::Lcd;

/// The panel is mounted upside down: its frames are drawn turned by 180°, as the factory
/// firmware's (and its touches turned the same way, `touch.rs`).
pub(crate) const UPSIDE_DOWN: bool = true;

/// How long a switch of the frame buffers may take before the screen draws all the same: six
/// frames.
const SWITCH_WAIT: Duration = Duration::from_millis(100);

/// Where the window is drawn.
enum Output {
    /// The LCD's frame buffers: `shown` is the one sent to the panel, and `sent` the frames counted
    /// when it was shown, until the other has been waited for.
    Panel {
        lcd: Lcd,
        shown: usize,
        sent: Option<u32>,
        late: u32,
    },
    /// A frame in memory, without an LCD.
    Memory(Vec<Rgb565Pixel>),
}

/// The screen.
pub(crate) struct Display {
    output: Output,
}

impl Display {
    /// Makes Slint draw, opens the device's window and checks the drawing: draws the FemtoChess
    /// startup screen the right way up, and logs the time it
    /// took, a checksum of the frame (`cargo run --release -p femtochess-ui --example
    /// start_screen` prints the PC's: they should match) and the memory taken. With the LCD, the
    /// check is drawn into the frame buffer not shown; then the window is drawn there again for
    /// the panel (turned) and shown, and the backlight turned on once it is (bring-up step 15).
    pub(crate) fn start(
        lcd: Option<Lcd>,
        board: &Board,
    ) -> Result<(Display, DeviceWindow), PlatformError> {
        let free = crate::tasks::heap();
        SoftwarePlatform::install()?;
        let window = DeviceWindow::new()?;
        platform::set_size(window.window(), WIDTH, HEIGHT);
        window.show()?;
        window.set_boot_version(crate::update::VERSION.into());
        window.show_boot(
            BootStage::Hardware,
            femtochess_ui_model::Language::default(),
        );

        let start = Instant::now();
        let (output, drawn, checksum) = match lcd {
            // The first buffer is shown (black): the check goes into the second.
            Some(mut lcd) => {
                let drawn = platform::render(window.window(), lcd.frame_buffer(1));
                let checksum = platform::checksum(lcd.frame_buffer(1));
                let output = Output::Panel {
                    lcd,
                    shown: 0,
                    sent: None,
                    late: 0,
                };
                (output, drawn, checksum)
            }
            // In PSRAM, as Rust's allocations (`heap.rs`).
            None => {
                let mut frame = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
                let drawn = platform::render(window.window(), &mut frame);
                let checksum = platform::checksum(&frame);
                (Output::Memory(frame), drawn, checksum)
            }
        };
        let took = start.elapsed();
        info!("the start screen {drawn:?} drawn in {took:?}, checksum {checksum:08x}");
        let now = crate::tasks::heap();
        let internal = free.0.saturating_sub(now.0) / 1024;
        let psram = free.1.saturating_sub(now.1) / 1024;
        match &output {
            Output::Panel { lcd, .. } => info!(
                "the screen takes {internal} KB of internal RAM and {psram} KB of PSRAM, besides \
                 the LCD's two frame buffers of {} KB",
                lcd.frame_bytes() / 1024
            ),
            Output::Memory(frame) => info!(
                "the screen takes {internal} KB of internal RAM and {psram} KB of PSRAM, of which \
                 {} KB of frame (no LCD)",
                frame.len() * 2 / 1024
            ),
        }

        let mut display = Display { output };
        if let Output::Panel { .. } = display.output {
            let rotation = if UPSIDE_DOWN {
                RenderingRotation::Rotate180
            } else {
                RenderingRotation::NoRotation
            };
            platform::set_frames(window.window(), RepaintBufferType::SwappedBuffers, rotation);
            let start = Instant::now();
            display.refresh(window.window());
            display.light(board, start);
        } else {
            board::skipped(15, "backlight", "no LCD");
        }
        Ok((display, window))
    }

    /// Bring-up step 15: once the first frame is shown, the backlight on (`set_lcd_brightness(100)`
    /// in the factory firmware, which turns it on before clearing the screen).
    fn light(&self, board: &Board, start: Instant) {
        let Output::Panel {
            lcd,
            sent: Some(sent),
            ..
        } = &self.output
        else {
            board::failed(15, "backlight", "the first frame was not shown");
            return;
        };
        let shown = lcd.wait_frames(sent.wrapping_add(1), SWITCH_WAIT);
        let frames = lcd.frames();
        let what = if shown {
            format!(
                "the first frame drawn and shown in {:?} ({frames} frames sent since the LCD's \
                 start)",
                start.elapsed()
            )
        } else {
            format!(
                "the first frame drawn, but the panel did not take it within {SWITCH_WAIT:?} \
                 ({frames} frames sent since the LCD's start: 0 means the DPI's DMA does not run)"
            )
        };
        match board.set_backlight(100) {
            Ok(()) if shown => board::step(15, "backlight", format!("{what}; backlight on")),
            Ok(()) => board::failed(
                15,
                "backlight",
                format!("{what}; backlight on all the same"),
            ),
            Err(e) => board::failed(15, "backlight", format!("{what}; backlight: {e}")),
        }
    }

    /// Draws `window` if anything on it changed, and shows it: the time it took then.
    pub(crate) fn refresh(&mut self, window: &femtochess_ui::slint::Window) -> Option<Duration> {
        match &mut self.output {
            Output::Panel {
                lcd,
                shown,
                sent,
                late,
            } => {
                // The buffer shown before must be left by the DMA before it is drawn into (once:
                // a panel that stopped taking frames is waited for once a frame shown).
                if let Some(n) = sent.take()
                    && !lcd.wait_frames(n.wrapping_add(1), SWITCH_WAIT)
                {
                    *late += 1;
                    if late.is_power_of_two() {
                        warn!(
                            "the LCD did not switch frame buffers within {SWITCH_WAIT:?} ({late} \
                             times): drawing all the same"
                        );
                    }
                }
                let start = Instant::now();
                let hidden = 1 - *shown;
                platform::render_if_needed(window, lcd.frame_buffer(hidden))?;
                match lcd.show(hidden) {
                    Ok(frames) => {
                        *shown = hidden;
                        *sent = Some(frames);
                    }
                    Err(e) => warn!("the LCD did not take the frame: {e}"),
                }
                Some(start.elapsed())
            }
            Output::Memory(frame) => {
                let start = Instant::now();
                platform::render_if_needed(window, frame)?;
                Some(start.elapsed())
            }
        }
    }
}

/// The install mode's screen (`install.rs`, #58), shown on the panel for the flasher, which keeps
/// it there while it writes and fills its progress bar.
pub(crate) struct InstallScreen {
    /// The frame buffer the panel shows (PSRAM), its progress bar empty.
    pub frame: *mut Rgb565Pixel,
    /// The same screen with its bar full, the same way up, for the flasher to copy from.
    pub full: Vec<Rgb565Pixel>,
    pub width: u32,
    pub height: u32,
    /// Where the two differ, in the frame's memory order: columns `.0..` `.1`, rows `.2..` `.3`
    /// (all zero: no bar).
    pub bar: (u32, u32, u32, u32),
}

/// Draws the install's screen ("Installing FemtoChess `version`", not to be switched off, an
/// empty progress bar) in `language` into the LCD's second frame buffer, shows it, lights the
/// backlight; and the same screen with its bar full. `None` without an LCD (nothing then shows
/// the install). Slint's platform is installed here: the start goes no further than the install.
pub(crate) fn install_screen(
    lcd: Option<Lcd>,
    board: &Board,
    language: &str,
    version: &str,
) -> Option<InstallScreen> {
    let mut lcd = lcd?;
    let drawn = (|| -> Result<InstallScreen, PlatformError> {
        SoftwarePlatform::install()?;
        let window = DeviceWindow::new()?;
        platform::set_size(window.window(), WIDTH, HEIGHT);
        window.show()?;
        let rotation = if UPSIDE_DOWN {
            RenderingRotation::Rotate180
        } else {
            RenderingRotation::NoRotation
        };
        platform::set_frames(window.window(), RepaintBufferType::NewBuffer, rotation);
        let screen = Screen::new(window.clone_strong(), |_| {});
        screen.show(installing_view(language, version, 1.0));
        let mut full = vec![Rgb565Pixel::default(); (WIDTH * HEIGHT) as usize];
        platform::render(window.window(), &mut full);
        screen.show(installing_view(language, version, 0.0));
        let empty = lcd.frame_buffer(1);
        platform::render(window.window(), empty);
        let bar = differ(empty, &full, WIDTH);
        let frame = empty.as_mut_ptr();
        #[expect(
            clippy::mem_forget,
            reason = "the window is never closed: the chip restarts at the install's end"
        )]
        std::mem::forget((screen, window));
        Ok(InstallScreen {
            frame,
            full,
            width: WIDTH,
            height: HEIGHT,
            bar,
        })
    })();
    let screen = match drawn {
        Ok(screen) => screen,
        Err(e) => {
            warn!("install: the screen not drawn: {e}");
            return None;
        }
    };
    match lcd.show(1) {
        Ok(sent) => {
            if !lcd.wait_frames(sent.wrapping_add(1), SWITCH_WAIT) {
                warn!(
                    "install: the panel did not take the install's screen within {SWITCH_WAIT:?}"
                );
            }
        }
        Err(e) => warn!("install: the LCD did not take the screen: {e}"),
    }
    if let Err(e) = board.set_backlight(100) {
        warn!("install: the backlight: {e}");
    }
    info!(
        "install: the screen shown ({}×{}), its progress bar at columns {}..{}, rows {}..{} of \
         the frame",
        screen.width, screen.height, screen.bar.0, screen.bar.1, screen.bar.2, screen.bar.3
    );
    Some(screen)
}

/// The smallest box (columns, rows) out of which two frames of `width` columns are the same;
/// zeros when they are.
fn differ(a: &[Rgb565Pixel], b: &[Rgb565Pixel], width: u32) -> (u32, u32, u32, u32) {
    let width = width as usize;
    let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
    for (i, (p, q)) in a.iter().zip(b).enumerate() {
        if p != q {
            let (x, y) = (i % width, i / width);
            x0 = x0.min(x);
            x1 = x1.max(x + 1);
            y0 = y0.min(y);
            y1 = y1.max(y + 1);
        }
    }
    if x1 == 0 {
        return (0, 0, 0, 0);
    }
    (x0 as u32, x1 as u32, y0 as u32, y1 as u32)
}
