//! What an install must find on the card.
//!
//! The image waits on the card from the download to the next start, and the firmware that ran
//! before waits there for the rescue. Anyone may write the card: the board keeps in its own flash
//! which images it means, and installs no other, however well signed.

use std::fmt;

use femtochess_sdpack::{Firmware, Version};

/// A firmware's image, told from any other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub version: Version,
    /// In lowercase hexadecimal.
    pub sha256: String,
}

impl fmt::Display for Image {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.version, self.sha256)
    }
}

impl Image {
    fn parse(text: &str) -> Option<Image> {
        let (version, sha256) = text.split_once(' ')?;
        let hexadecimal = |b| matches!(b, b'0'..=b'9' | b'a'..=b'f');
        if sha256.len() != 64 || !sha256.bytes().all(hexadecimal) {
            return None;
        }
        let version = Version::parse(version).ok();
        version.map(|version| Image {
            version,
            sha256: sha256.to_owned(),
        })
    }
}

/// The request that the next start installs `image`, as the flash keeps it.
pub fn request(image: &Image) -> String {
    format!("{UPDATE} {image}")
}

const UPDATE: &str = "update";

/// Reads a [`request`]: none when it names no image.
pub fn requested(kept: &[u8]) -> Option<Image> {
    let kept = str::from_utf8(kept).ok();
    Image::parse(kept?.strip_prefix(UPDATE)?.trim_start())
}

/// Why the release on the card is not installed.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Refused {
    #[error("the firmware is for the {0}")]
    Board(String),
    #[error("the card has firmware {found}, not {asked} that was asked for")]
    Another {
        found: Box<Image>,
        asked: Box<Image>,
    },
    #[error("firmware {found} is not newer than {running}, which runs")]
    NotNewer {
        found: Box<Version>,
        running: Box<Version>,
    },
}

/// Checks that the card's signed release is the one that was asked for, for this `board`, and that
/// it is newer than what is `running`. Going back is the rescue's alone.
pub fn check(
    found: &Firmware,
    asked: &Image,
    board: &str,
    running: &Version,
) -> Result<(), Refused> {
    if found.board != board {
        return Err(Refused::Board(found.board.clone()));
    }
    let image = Image {
        version: found.version.clone(),
        sha256: found.sha256.clone(),
    };
    if image != *asked {
        return Err(Refused::Another {
            found: Box::new(image),
            asked: Box::new(asked.clone()),
        });
    }
    if image.version <= *running {
        return Err(Refused::NotNewer {
            found: Box::new(image.version),
            running: Box::new(running.clone()),
        });
    }
    Ok(())
}

/// The firmware that the rescue may put back, as the flash keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Previous {
    /// Never written: a firmware up to 0.2.9 made the last install, and only the card knows.
    Unknown,
    Nothing,
    Image(Image),
}

impl Previous {
    /// Reads what the flash keeps. What cannot be read vouches for nothing.
    pub fn read(kept: Option<&[u8]>) -> Previous {
        match kept {
            None => Previous::Unknown,
            Some(kept) => str::from_utf8(kept)
                .ok()
                .and_then(Image::parse)
                .map_or(Previous::Nothing, Previous::Image),
        }
    }
}

/// How the flash says that there is no firmware to go back to.
pub const NO_PREVIOUS: &str = "none";

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = "corep4x";

    fn version(text: &str) -> Version {
        Version::parse(text).expect("a version")
    }

    fn image(number: &str, digit: &str) -> Image {
        Image {
            version: version(number),
            sha256: digit.repeat(64),
        }
    }

    fn release(image: &Image, board: &str) -> Firmware {
        Firmware {
            board: board.into(),
            version: image.version.clone(),
            url: "https://example.org/a.bin".into(),
            size: 1,
            sha256: image.sha256.clone(),
        }
    }

    #[test]
    fn a_request_names_its_image() {
        let asked = image("0.3.0", "a");
        assert_eq!(requested(request(&asked).as_bytes()), Some(asked));
        let short = format!("update 0.3.0 {}", "a".repeat(63));
        let upper = format!("update 0.3.0 {}", "A".repeat(64));
        let no_version = format!("update new {}", "a".repeat(64));
        // The bare word is what firmwares up to 0.2.9 wrote.
        for bad in ["", "update", "previous", &short, &upper, &no_version] {
            assert_eq!(requested(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(requested(&[0xFF; 80]), None);
    }

    #[test]
    fn only_the_release_asked_for_is_installed() {
        let (asked, running) = (image("0.3.0", "a"), version("0.2.9"));
        let verdict = |found: &Firmware| check(found, &asked, BOARD, &running);
        assert_eq!(verdict(&release(&asked, BOARD)), Ok(()));
        // Signed too, but older, newer, or built again.
        for other in [
            image("0.2.8", "b"),
            image("0.4.0", "c"),
            image("0.3.0", "d"),
        ] {
            let refused = verdict(&release(&other, BOARD));
            assert!(matches!(refused, Err(Refused::Another { found, .. }) if *found == other));
        }
        assert_eq!(
            verdict(&release(&asked, "another")),
            Err(Refused::Board("another".into()))
        );
    }

    #[test]
    fn an_install_never_goes_back() {
        for older in ["0.2.8", "0.2.9", "0.2.9-rc.1"] {
            let asked = image(older, "a");
            let running = version("0.2.9");
            assert_eq!(
                check(&release(&asked, BOARD), &asked, BOARD, &running),
                Err(Refused::NotNewer {
                    found: Box::new(asked.version.clone()),
                    running: Box::new(running.clone()),
                })
            );
        }
    }

    #[test]
    fn the_rescue_trusts_what_the_flash_keeps() {
        let kept = image("0.2.9", "a");
        let read = |text: &str| Previous::read(Some(text.as_bytes()));
        assert_eq!(read(&kept.to_string()), Previous::Image(kept));
        assert_eq!(read(NO_PREVIOUS), Previous::Nothing);
        assert_eq!(read("0.2.9"), Previous::Nothing);
        assert_eq!(Previous::read(None), Previous::Unknown);
    }
}
