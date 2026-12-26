//! Semantic versions (semver.org 2.0.0), to tell whether a firmware is newer than the running one.

// Outside data: an index is one that was checked.
#![cfg_attr(not(test), warn(clippy::indexing_slicing, clippy::string_slice))]

use std::cmp::Ordering;
use std::fmt;

use crate::Error;

/// A semantic version: `MAJOR.MINOR.PATCH`, maybe a pre-release (`0.3.0-rc.1`, older than
/// `0.3.0`) and build metadata (`+g1234abc`), which is kept but never compared.
#[derive(Clone, Debug)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// The pre-release's identifiers, dot-separated; empty for a release.
    pub pre: String,
    /// The build metadata, dot-separated; empty if none.
    pub build: String,
}

impl Version {
    /// Reads `MAJOR.MINOR.PATCH[-PRE][+BUILD]`, strictly: no leading `v`, no leading zeros.
    pub fn parse(text: &str) -> Result<Version, Error> {
        let wrong = || Error::Version(text.to_owned());
        let (rest, build) = match text.split_once('+') {
            Some((rest, build)) => (rest, build),
            None => (text, ""),
        };
        let (core, pre) = match rest.split_once('-') {
            Some((core, pre)) => (core, pre),
            None => (rest, ""),
        };
        let mut numbers = core.split('.');
        let mut number = || {
            numbers
                .next()
                .filter(|n| numeric(n))
                .and_then(|n| n.parse::<u64>().ok())
                .ok_or_else(wrong)
        };
        let (major, minor, patch) = (number()?, number()?, number()?);
        if numbers.next().is_some() {
            return Err(wrong());
        }
        let identifiers_ok = |part: &str, numbers_checked: bool| {
            part.split('.').all(|id| {
                !id.is_empty()
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && (!numbers_checked || !id.bytes().all(|b| b.is_ascii_digit()) || numeric(id))
            })
        };
        if (rest.contains('-') && !identifiers_ok(pre, true))
            || (text.contains('+') && !identifiers_ok(build, false))
        {
            return Err(wrong());
        }
        Ok(Version {
            major,
            minor,
            patch,
            pre: pre.to_owned(),
            build: build.to_owned(),
        })
    }
}

/// Whether `text` is a number as semantic versions write them: digits, no leading zero.
fn numeric(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'))
}

/// Two pre-release identifiers by precedence: numbers by value and before words, words in ASCII
/// order.
fn compare_identifiers(a: &str, b: &str) -> Ordering {
    let number = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    match (number(a), number(b)) {
        // Without leading zeros, the longer number is the larger.
        (true, true) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Version) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                // A pre-release comes before its release.
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    let (mut a, mut b) = (self.pre.split('.'), other.pre.split('.'));
                    loop {
                        match (a.next(), b.next()) {
                            (Some(x), Some(y)) => match compare_identifiers(x, y) {
                                Ordering::Equal => {}
                                unequal => return unequal,
                            },
                            (None, None) => return Ordering::Equal,
                            // More identifiers, all equal so far: the later.
                            (None, Some(_)) => return Ordering::Less,
                            (Some(_), None) => return Ordering::Greater,
                        }
                    }
                }
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Version) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Equal by precedence: the build metadata does not count.
impl PartialEq for Version {
    fn eq(&self, other: &Version) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre)?;
        }
        if !self.build.is_empty() {
            write!(f, "+{}", self.build)?;
        }
        Ok(())
    }
}

impl std::str::FromStr for Version {
    type Err = Error;

    fn from_str(text: &str) -> Result<Version, Error> {
        Version::parse(text)
    }
}

impl serde::Serialize for Version {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for Version {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Version, D::Error> {
        let text = String::deserialize(deserializer)?;
        Version::parse(&text).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn reads_and_writes_versions() {
        let version = v("1.20.3-rc.1+g1234abc");
        assert_eq!((version.major, version.minor, version.patch), (1, 20, 3));
        assert_eq!(version.pre, "rc.1");
        assert_eq!(version.build, "g1234abc");
        assert_eq!(version.to_string(), "1.20.3-rc.1+g1234abc");
        assert_eq!(v("0.2.0").to_string(), "0.2.0");
        assert_eq!(v("1.0.0-x-y.7").pre, "x-y.7");
        assert_eq!(v("1.0.0+build-1.002").build, "build-1.002");
    }

    #[test]
    fn refuses_what_is_not_a_version() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "v1.2.3",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "1.2.3-",
            "1.2.3-01",
            "1.2.3-a..b",
            "1.2.3+",
            "1.2.3+a..b",
            "1.2.3-a_b",
            " 1.2.3",
            "1.2.3 ",
            "1.2.-3",
            "a.b.c",
            "1.2.99999999999999999999",
        ] {
            assert!(Version::parse(text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn orders_versions_as_semver_does() {
        // semver.org's own example, then ours.
        let ordered = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
            "1.0.1",
            "1.1.0",
            "1.9.0",
            "1.10.0",
            "2.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("0.2.0") > v("0.1.0"));
        assert_eq!(v("0.2.0+a"), v("0.2.0+b"), "build metadata does not count");
        assert!(v("1.0.0-2") < v("1.0.0-10"), "numbers by value");
        assert!(v("1.0.0-99") < v("1.0.0-a"), "numbers before words");
    }
}
