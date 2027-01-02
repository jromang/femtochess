//! The networks a scan can show and why ESP-IDF gives a network up.

use femtochess_platform::WifiFailure;

#[derive(Debug, thiserror::Error)]
pub enum ScanError {
    #[error(transparent)]
    Unterminated(#[from] std::ffi::FromBytesUntilNulError),
    #[error(transparent)]
    Encoding(#[from] std::str::Utf8Error),
}

/// A hidden network has no advertised name. Never substitute replacement characters
/// for invalid bytes, since joining that name could select a different network.
pub fn advertised_name(field: &[u8]) -> Result<Option<&str>, ScanError> {
    let name = std::ffi::CStr::from_bytes_until_nul(field)?.to_str()?;
    Ok((!name.is_empty()).then_some(name))
}

/// ESP-IDF's reasons (`wifi_err_reason_t`), those that are told apart here. The board's crate
/// checks them against ESP-IDF's own when it is compiled.
pub mod reason {
    pub const MIC_FAILURE: u16 = 14;
    pub const FOUR_WAY_HANDSHAKE_TIMEOUT: u16 = 15;
    pub const NO_AP_FOUND: u16 = 201;
    pub const AUTH_FAIL: u16 = 202;
    pub const HANDSHAKE_TIMEOUT: u16 = 204;
    pub const NO_AP_FOUND_W_COMPATIBLE_SECURITY: u16 = 210;
    pub const NO_AP_FOUND_IN_AUTHMODE_THRESHOLD: u16 = 211;
    pub const NO_AP_FOUND_IN_RSSI_THRESHOLD: u16 = 212;
}

/// Why the module gave up joining, from ESP-IDF's `reason`.
pub fn failure(reason: u16) -> WifiFailure {
    match reason {
        reason::NO_AP_FOUND | reason::NO_AP_FOUND_IN_RSSI_THRESHOLD => WifiFailure::NotFound,
        reason::FOUR_WAY_HANDSHAKE_TIMEOUT
        | reason::HANDSHAKE_TIMEOUT
        | reason::AUTH_FAIL
        | reason::MIC_FAILURE => WifiFailure::WrongPassword,
        reason::NO_AP_FOUND_W_COMPATIBLE_SECURITY | reason::NO_AP_FOUND_IN_AUTHMODE_THRESHOLD => {
            WifiFailure::Other(
                "incompatible Wi-Fi security (use WPA, WPA2 or WPA3 Personal)".into(),
            )
        }
        _ => WifiFailure::Other(format!("the network refused the board (reason {reason})")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_names_are_exact_and_hidden_networks_are_distinct_from_bad_records() {
        assert!(matches!(advertised_name(b"\0"), Ok(None)));
        assert!(matches!(
            advertised_name(b"caf\xc3\xa9\0\xff"),
            Ok(Some("café"))
        ));
        assert!(matches!(
            advertised_name(b"bad\xff\0"),
            Err(ScanError::Encoding(_))
        ));
        assert!(matches!(
            advertised_name(b"bad"),
            Err(ScanError::Unterminated(_))
        ));
        let full = "a".repeat(32);
        assert_eq!(
            advertised_name(format!("{full}\0").as_bytes()).expect("terminated SSID"),
            Some(full.as_str())
        );
    }

    #[test]
    fn a_wrong_password_shows_in_the_handshake() {
        for reason in [
            reason::FOUR_WAY_HANDSHAKE_TIMEOUT,
            reason::HANDSHAKE_TIMEOUT,
            reason::AUTH_FAIL,
            reason::MIC_FAILURE,
        ] {
            assert_eq!(failure(reason), WifiFailure::WrongPassword, "{reason}");
        }
    }

    #[test]
    fn a_network_out_of_reach_is_not_found() {
        for reason in [reason::NO_AP_FOUND, reason::NO_AP_FOUND_IN_RSSI_THRESHOLD] {
            assert_eq!(failure(reason), WifiFailure::NotFound, "{reason}");
        }
    }

    #[test]
    fn a_network_too_weak_or_too_strong_for_us_is_neither() {
        let incompatible = failure(reason::NO_AP_FOUND_W_COMPATIBLE_SECURITY);
        assert!(matches!(incompatible, WifiFailure::Other(_)));
        assert_eq!(
            failure(reason::NO_AP_FOUND_IN_AUTHMODE_THRESHOLD),
            incompatible
        );
    }

    #[test]
    fn any_other_reason_keeps_its_number() {
        let WifiFailure::Other(why) = failure(36) else {
            panic!("a reason of its own");
        };
        assert!(why.contains("36"));
        assert_ne!(failure(36), failure(8));
    }
}
