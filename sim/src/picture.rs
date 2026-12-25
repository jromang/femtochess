//! Pictures of the screens, as the board draws them.

use std::path::Path;

use femtochess_ui::platform::{self, Rgb565Pixel};
use slint::ComponentHandle;

use crate::Error;

/// Saves `window` at `path` as a PPM image: the board's pixels (RGB565, at scale 1), widened to 8
/// bits a channel. It must be drawn in memory (`femtochess_ui::platform`).
pub fn save(window: &impl ComponentHandle, path: &Path) -> Result<(), Error> {
    let size = window.window().size();
    let mut frame = vec![Rgb565Pixel::default(); size.width as usize * size.height as usize];
    let drawn = platform::render(window.window(), &mut frame)
        .ok_or_else(|| std::io::Error::other("this window is not drawn in memory"));
    drawn
        .and_then(|size| {
            let mut ppm = format!("P6\n{} {}\n255\n", size.width, size.height).into_bytes();
            ppm.extend(frame.into_iter().flat_map(platform::rgb888));
            std::fs::write(path, ppm)
        })
        .map_err(|error| Error::Picture {
            path: path.into(),
            error,
        })
}
