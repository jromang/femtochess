use super::*;
use femtochess_test_support::esp_image::app_image;

/// An image of the board's chip, with `segments`.
fn image(segments: &[&[u8]]) -> Vec<u8> {
    app_image(300, 399, segments)
}

fn check(image: &[u8]) -> Result<Extent, ImageError> {
    let extent = Extent::of(image)?;
    extent.header.is_for(ESP32_P4)?;
    extent.check_checksum(image)?;
    extent.check_hash(image)?;
    check_description(image)?;
    Ok(extent)
}

#[test]
fn a_whole_image_passes_every_check() {
    let image = image(&[b"code", &[7; 1000]]);
    let extent = check(&image).expect("an image");
    assert_eq!(extent.size() as usize, image.len());
    assert_eq!(extent.header.min_revision, 300);
    assert_eq!(extent.header.max_revision, 399);
}

#[test]
fn an_image_may_be_padded_after_its_end() {
    // As a partition read back: erased flash, or zeros.
    let mut padded = image(&[b"code"]);
    let len = padded.len();
    padded.extend_from_slice(&[0xff; 40]);
    padded.extend_from_slice(&[0; 40]);
    assert_eq!(check(&padded).map(|extent| extent.size() as usize), Ok(len));
    padded.push(1);
    assert_eq!(check(&padded), Err(ImageError::Trailing(len as u32)));
}

#[test]
fn an_image_without_a_hash_ends_at_its_checksum() {
    let mut image = image(&[b"code"]);
    image.truncate(image.len() - 32);
    assert!(matches!(check(&image), Err(ImageError::Short { .. })));
    image[23] = 0;
    assert_eq!(
        check(&image).map(|extent| extent.size() as usize),
        Ok(image.len())
    );
}

#[test]
fn every_cut_is_refused() {
    let image = image(&[b"code", b"data"]);
    for len in 0..image.len() {
        assert!(check(&image[..len]).is_err(), "{len} bytes");
    }
}

#[test]
fn a_changed_byte_is_found() {
    let image = image(&[b"code"]);
    let changed = |at: usize| {
        let mut changed = image.clone();
        changed[at] ^= 1;
        check(&changed)
    };
    assert_eq!(changed(HEADER + 8 + 200), Err(ImageError::Checksum));
    assert_eq!(changed(image.len() - 1), Err(ImageError::Hash));
    // A segment's address is in no checksum: the hash finds it.
    assert_eq!(changed(HEADER), Err(ImageError::Hash));
}

#[test]
fn another_file_is_told_by_its_header() {
    let mut other = image(&[b"code"]);
    other[0] = 0x7f;
    assert_eq!(check(&other), Err(ImageError::Magic(0x7f)));

    let mut esp32c6 = image(&[b"code"]);
    esp32c6[12] = 0x0d;
    let chip = ImageError::Chip {
        found: 0x000d,
        expected: ESP32_P4,
    };
    assert_eq!(check(&esp32c6), Err(chip));

    for segments in [0, 17, 255] {
        let mut many = image(&[b"code"]);
        many[1] = segments;
        assert_eq!(check(&many), Err(ImageError::Segments(segments)));
    }
}

/// A flash that holds `headers` from its start on, and erased bytes after them.
fn flash(headers: Vec<u8>) -> impl FnMut(u32, &mut [u8]) -> Result<(), &'static str> {
    move |at, buf| {
        for (n, byte) in buf.iter_mut().enumerate() {
            *byte = headers.get(at as usize + n).copied().unwrap_or(0xff);
        }
        Ok(())
    }
}

#[test]
fn a_length_past_the_address_space_is_refused() {
    // On the chip, 8 + 0xFFFFFFF8 is 0: the same header would be read again.
    for len in [
        u32::MAX,
        u32::MAX - 7,
        u32::MAX - 32,
        u32::MAX - 33,
        u32::MAX - 48,
    ] {
        let mut headers = image(&[b"code"]);
        headers.truncate(HEADER + 8);
        headers[HEADER + 4..].copy_from_slice(&len.to_le_bytes());
        assert_eq!(
            Extent::measure(flash(headers.clone())),
            Err(MeasureError::Image(ImageError::TooLong)),
            "{len:#x}"
        );
        assert!(Extent::of(&headers).is_err());
    }
}

#[test]
fn a_flash_is_measured_from_its_headers() {
    let image = image(&[b"code", &[7; 1000]]);
    let whole = Extent::of(&image).expect("an image");
    let mut bytes_read = 0;
    let measured = Extent::measure(|at, buf: &mut [u8]| {
        bytes_read += buf.len();
        flash(image.clone())(at, buf)
    });
    assert_eq!(measured, Ok(whole));
    assert_eq!(bytes_read, HEADER + 2 * 8);

    let broken = Extent::measure(|_, _: &mut [u8]| Err("no flash"));
    assert_eq!(broken, Err(MeasureError::Read("no flash")));
    let erased = Extent::measure(flash(Vec::new()));
    assert_eq!(erased, Err(MeasureError::Image(ImageError::Magic(0xff))));
}

#[test]
fn the_description_tells_the_build() {
    let image = image(&[b"code"]);
    let found = Description::read(&image).expect("a description");
    assert_eq!(found.version, "0.2.0");
    assert_eq!(found.project, "femtochess");
    assert_eq!(found.built, "Dec 18 2026 15:00:00");
    assert_eq!(found.idf, "v6.1.1");
    assert_eq!((found.min_efuse_blocks, found.max_efuse_blocks), (0, 99));

    // A field without an end is taken whole, and never read past.
    let mut full = image.clone();
    full[DESCRIPTION..][VERSION].fill(b'x');
    let found = Description::read(&full).expect("a description");
    assert_eq!(found.version, "x".repeat(32));

    assert_eq!(
        Description::read(&image[..DESCRIPTION + 20]),
        Err(ImageError::EndsEarly)
    );
    let mut none = image;
    none[DESCRIPTION] = 0;
    assert_eq!(check_description(&none), Err(ImageError::NoDescription));
}
