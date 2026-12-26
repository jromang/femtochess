//! ESP-Hosted's versions, on the two sides of the link to the radio's module.

use std::fmt;

/// An ESP-Hosted version: major, minor, patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Both sides' versions, and what the module says of itself.
#[derive(Clone, Debug)]
pub struct Versions {
    pub host: Version,
    pub module: Version,
    /// The module's chip, as ESP-IDF names targets (`esp32c6`), when its firmware tells.
    pub chip: Option<String>,
    /// Its firmware's project, version, ESP-IDF and build date, when it tells.
    pub firmware: Option<String>,
}

impl Versions {
    /// Whether both sides speak the same ESP-Hosted, as ESP-Hosted itself judges it: the same
    /// major and minor versions.
    pub fn compatible(&self) -> bool {
        (self.host.0, self.host.1) == (self.module.0, self.module.1)
    }

    /// ESP-Hosted's verdict, for the log.
    pub fn verdict(&self) -> &'static str {
        if self.compatible() {
            "compatible (the same major and minor versions)"
        } else if self.host > self.module {
            "MISMATCH: the module's firmware is older, ESP-Hosted asks for it to be updated \
             (requests may time out)"
        } else {
            "MISMATCH: the module's firmware is newer, ESP-Hosted asks for the host's to be \
             updated"
        }
    }
}

impl fmt::Display for Versions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ESP-Hosted {} here, {} on the module",
            self.host, self.module
        )?;
        let about: Vec<&str> = [self.chip.as_deref(), self.firmware.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if !about.is_empty() {
            write!(f, " ({})", about.join(", "))?;
        }
        write!(f, ": {}", self.verdict())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn versions(host: Version, module: Version) -> Versions {
        Versions {
            host,
            module,
            chip: None,
            firmware: None,
        }
    }

    #[test]
    fn the_patch_alone_may_differ() {
        assert!(versions(Version(2, 11, 0), Version(2, 11, 7)).compatible());
        for module in [Version(2, 10, 0), Version(2, 12, 0), Version(1, 11, 0)] {
            assert!(!versions(Version(2, 11, 0), module).compatible());
        }
    }

    #[test]
    fn the_verdict_says_which_side_is_older() {
        let ours = Version(2, 11, 3);
        let verdict = |module| versions(ours, module).verdict();
        assert!(verdict(Version(2, 9, 9)).contains("module's firmware is older"));
        assert!(verdict(Version(3, 0, 0)).contains("module's firmware is newer"));
        assert_eq!(verdict(ours), verdict(Version(2, 11, 0)));
    }

    #[test]
    fn the_log_tells_what_the_module_told() {
        let mut said = versions(Version(2, 11, 0), Version(2, 11, 0));
        let verdict = said.verdict();
        assert_eq!(
            said.to_string(),
            format!("ESP-Hosted 2.11.0 here, 2.11.0 on the module: {verdict}")
        );
        said.chip = Some("esp32c6 (chip id 13)".into());
        said.firmware = Some("built today".into());
        assert!(
            said.to_string()
                .contains(" (esp32c6 (chip id 13), built today): ")
        );
    }
}
