//! The keys of ESP-IDF's NVS, the flash's key-value store.

/// The NVS's longest key (15 characters, its terminating zero apart).
const KEY_MAX: usize = 15;

/// The NVS's key for `key`: itself when it fits, else `~` and 14 hexadecimal digits of its FNV-1a
/// hash (`remote.<a bridge's id>` is longer than the NVS allows). A key that starts with `~` is
/// hashed too, so that it is never taken for another's hash.
pub fn nvs_key(key: &str) -> String {
    if key.len() <= KEY_MAX && !key.starts_with('~') {
        return key.to_string();
    }
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("~{:014x}", hash >> 8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_that_fits_is_kept() {
        for key in ["", "wifi", "fw-bad-starts", "123456789012345"] {
            assert_eq!(nvs_key(key), key);
        }
    }

    #[test]
    fn a_long_key_always_has_the_same_short_one() {
        // Boards have secrets stored under it: a change would lose them.
        let key = "~85efefa43c2b5e";
        assert_eq!(nvs_key("remote.0123456789abcdef"), key);
        assert_ne!(nvs_key("remote.0123456789abcdee"), key);
        assert_eq!(key.len(), KEY_MAX);
    }

    #[test]
    fn a_key_counts_in_bytes() {
        // 8 characters, 16 bytes.
        let key = nvs_key("éééééééé");
        assert!(key.starts_with('~') && key.is_ascii() && key.len() == KEY_MAX);
    }

    #[test]
    fn no_key_is_taken_for_another_ones_hash() {
        let hashed = nvs_key("remote.0123456789abcdef");
        assert_ne!(nvs_key(&hashed), hashed);
    }
}
