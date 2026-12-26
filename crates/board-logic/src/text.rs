//! Bytes as the log shows them.

/// A zero-ended C string in its field, or the whole field.
pub fn zero_ended(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// Bytes in hexadecimal, and as text where they are printable.
pub fn dump(data: &[u8]) -> String {
    let printable = |&b: &u8| match b {
        0x20..0x7F => b as char,
        _ => '.',
    };
    let text: String = data.iter().map(printable).collect();
    format!("{} |{text}|", hexadecimal(data, " "))
}

/// A network interface's or a Bluetooth device's address.
pub fn address(bytes: &[u8]) -> String {
    hexadecimal(bytes, ":")
}

fn hexadecimal(bytes: &[u8], between: &str) -> String {
    let bytes: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    bytes.join(between)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_ends_at_its_zero_or_with_its_field() {
        assert_eq!(zero_ended(b"DGT\0\0junk"), "DGT");
        assert_eq!(zero_ended(b"DGT"), "DGT");
        assert_eq!(zero_ended(b"\0"), "");
        assert_eq!(zero_ended(b""), "");
        assert_eq!(zero_ended(b"\xFFa\0"), "\u{FFFD}a");
    }

    #[test]
    fn a_dump_has_the_bytes_and_their_text() {
        assert_eq!(dump(b"Hi\x00\x7F~"), "48 69 00 7f 7e |Hi..~|");
        assert_eq!(dump(b""), " ||");
    }

    #[test]
    fn an_address_has_colons() {
        assert_eq!(address(&[0x02, 0xAB, 0, 0xFF]), "02:ab:00:ff");
    }
}
