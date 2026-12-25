//! A QR code as an image.

use femtochess_ui_model::Qr;

use crate::QrData;

/// The quiet zone around a code, in modules.
const QUIET: usize = 4;

/// The code, when there is one, in a square of `target` pixels at most.
pub(super) fn data(qr: Option<&Qr>, target: usize) -> QrData {
    QrData {
        shown: qr.is_some(),
        code: qr.map(|qr| image(qr, target)).unwrap_or_default(),
    }
}

/// A QR code as black modules on white, with the quiet zone around it, at the largest whole
/// number of pixels per module that fits `target` pixels.
fn image(qr: &Qr, target: usize) -> slint::Image {
    let modules = qr.size + 2 * QUIET;
    let scale = (target / modules).max(1);
    let side = modules * scale;
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(side as u32, side as u32);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (i % side / scale, i / side / scale);
        let inside = (QUIET..QUIET + qr.size).contains(&x) && (QUIET..QUIET + qr.size).contains(&y);
        let dark = inside && qr.dark[(y - QUIET) * qr.size + (x - QUIET)];
        let v = if dark { 0 } else { 255 };
        *pixel = slint::Rgb8Pixel { r: v, g: v, b: v };
    }
    slint::Image::from_rgb8(buffer)
}
