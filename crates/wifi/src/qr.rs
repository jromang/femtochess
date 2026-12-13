//! The text of a QR code that joins a Wi-Fi network: phones' cameras offer to join it.

/// `WIFI:T:WPA;S:<ssid>;P:<password>;;`, with `\ ; , : "` escaped by a backslash.
pub fn join_code(ssid: &str, password: &str) -> String {
    format!("WIFI:T:WPA;S:{};P:{};;", escape(ssid), escape(password))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | ';' | ',' | ':' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_the_special_characters() {
        assert_eq!(
            join_code("FemtoChess-A1B2", "48213977"),
            "WIFI:T:WPA;S:FemtoChess-A1B2;P:48213977;;"
        );
        assert_eq!(
            join_code(r#"a;b,c:d"e\f"#, "p;"),
            r#"WIFI:T:WPA;S:a\;b\,c\:d\"e\\f;P:p\;;;"#
        );
    }
}
