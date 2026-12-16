//! The icons (`ui/icons/`), given to the window's `Icons` global: build.rs renders each at its own
//! size, as Slint's compiler renders an SVG file it embeds for the software renderer (resvg, scale
//! 1, premultiplied RGBA). The window draws them at that size and tints them (`colorize`), so a
//! pixel is the icon's coverage in the tint, as an embedded alpha map would be. Each window holds
//! its own copy, about 39 KB for the nine.

use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};

use crate::{DeviceWindow, Icons};

/// An icon's pixels, premultiplied RGBA, rows one after the other.
struct Icon {
    width: u32,
    height: u32,
    pixels: &'static [u8],
}

impl Icon {
    fn image(&self) -> Image {
        let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(self.width, self.height);
        buffer.make_mut_bytes().copy_from_slice(self.pixels);
        Image::from_rgba8_premultiplied(buffer)
    }
}

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// Gives the window its icons.
pub(crate) fn set(window: &DeviceWindow) {
    let icons = window.global::<Icons>();
    icons.set_analyse(ANALYSE.image());
    icons.set_bluetooth(BLUETOOTH.image());
    icons.set_board(BOARD.image());
    icons.set_online(ONLINE.image());
    icons.set_play(PLAY.image());
    icons.set_puzzles(PUZZLES.image());
    icons.set_settings(SETTINGS.image());
    icons.set_wifi(WIFI.image());
    icons.set_wifi_off(WIFI_OFF.image());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icons_are_their_drawn_size() {
        for (icon, size) in [
            (&ANALYSE, 36),
            (&BLUETOOTH, 24),
            (&BOARD, 24),
            (&ONLINE, 36),
            (&PLAY, 48),
            (&PUZZLES, 36),
            (&SETTINGS, 36),
            (&WIFI, 24),
            (&WIFI_OFF, 24),
        ] {
            assert_eq!((icon.width, icon.height), (size, size));
            assert_eq!(icon.pixels.len(), (size * size * 4) as usize);
            assert!(icon.pixels.as_chunks::<4>().0.iter().any(|p| p[3] == 255));
        }
    }
}
