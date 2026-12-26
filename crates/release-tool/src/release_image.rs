//! What must not be in a firmware that is signed: what the emulator's builds hold.
//!
//! Such a build takes releases signed by the test key, whose private half anyone has, and looks for
//! them on a computer of the local network in plain HTTP. Installed on a board, it would hand it
//! over.

use femtochess_sdpack::{Firmware, TEST_KEY, hex};
use femtochess_update::image::TEST_BUILD_MARK;
use sha2::{Digest, Sha256};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    TestKey,
    TestBuild,
    /// The manifest names another image.
    Another {
        named: String,
        found: String,
    },
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::TestKey => write!(
                f,
                "it holds the test key, which anyone can sign with: a build for tests, never released"
            ),
            Refused::TestBuild => write!(f, "it was built for tests: never released"),
            Refused::Another { named, found } => {
                write!(f, "its SHA-256 is {found}, the manifest's {named}")
            }
        }
    }
}

impl std::error::Error for Refused {}

/// Checks that `image` is no build for tests.
pub(crate) fn check(image: &[u8]) -> Result<(), Refused> {
    let holds = |mark: &[u8]| image.windows(mark.len()).any(|bytes| bytes == mark);
    if holds(&TEST_KEY) || holds(hex(&TEST_KEY).as_bytes()) {
        return Err(Refused::TestKey);
    }
    if holds(TEST_BUILD_MARK) {
        return Err(Refused::TestBuild);
    }
    Ok(())
}

/// Checks that `image` is what the manifest names, and may be released.
pub(crate) fn check_named(firmware: &Firmware, image: &[u8]) -> Result<(), Refused> {
    let found = hex(&Sha256::digest(image));
    if found != firmware.sha256 || image.len() as u64 != firmware.size {
        return Err(Refused::Another {
            named: firmware.sha256.clone(),
            found,
        });
    }
    check(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_test_support::esp_image::app_image;

    #[test]
    fn a_build_for_the_emulator_is_refused() {
        let with = |mark: &[u8]| {
            let data = [b"before", mark, b"after"].concat();
            check(&app_image(300, 399, &[b"code", &data]))
        };
        assert_eq!(with(b""), Ok(()));
        assert_eq!(with(&femtochess_sdpack::RELEASE_KEY), Ok(()));
        assert_eq!(with(&TEST_KEY), Err(Refused::TestKey));
        assert_eq!(with(hex(&TEST_KEY).as_bytes()), Err(Refused::TestKey));
        assert_eq!(with(TEST_BUILD_MARK), Err(Refused::TestBuild));
        assert_eq!(with(&TEST_KEY[..31]), Ok(()), "a part is no key");
    }
}
