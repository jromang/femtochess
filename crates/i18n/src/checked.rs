//! Messages checked when the code that names them is compiled: [`message!`](crate::message).

/// Every message of the English file and its variables, both in the order of their names.
const MESSAGES: &[(&str, &[&str])] = include!(concat!(env!("OUT_DIR"), "/messages.rs"));

/// A message in a language, with its variables by their names; an identifier that the English
/// file does not have does not compile, nor does a variable that is missing or unknown.
///
/// ```
/// use femtochess_i18n::{Language, message};
/// let lang = Language::En;
/// let text = message!(lang, "connecting-to", ssid = "Home");
/// assert_eq!(text, lang.format("connecting-to", &[("ssid", "Home".into())]));
/// ```
///
/// ```compile_fail
/// # use femtochess_i18n::{Language, message};
/// message!(Language::En, "conecting-to", ssid = "Home");
/// ```
///
/// ```compile_fail
/// # use femtochess_i18n::{Language, message};
/// message!(Language::En, "connecting-to");
/// ```
///
/// ```compile_fail
/// # use femtochess_i18n::{Language, message};
/// message!(Language::En, "connecting-to", network = "Home");
/// ```
#[macro_export]
macro_rules! message {
    ($lang:expr, $id:literal $(, $name:ident = $value:expr)* $(,)?) => {{
        const { $crate::check_message($id, &[$(stringify!($name)),*]) };
        $crate::Language::format(
            $lang,
            $id,
            &[$((stringify!($name), $crate::Arg::from($value))),*],
        )
    }};
}

/// Panics, which stops the build, unless the message `id` exists with these variables: for
/// [`message!`](crate::message).
#[doc(hidden)]
pub const fn check_message(id: &str, variables: &[&str]) {
    let known = variables_of(id);
    assert!(known.is_some(), "no such message in locales/en.ftl");
    let Some(expected) = known else { return };
    let mut i = 0;
    while i < expected.len() {
        assert!(
            has(variables, expected[i]),
            "a variable of the message is missing"
        );
        i += 1;
    }
    let mut i = 0;
    while i < variables.len() {
        assert!(
            has(expected, variables[i]),
            "the message has no such variable"
        );
        i += 1;
    }
}

const fn variables_of(id: &str) -> Option<&'static [&'static str]> {
    let (mut low, mut high) = (0, MESSAGES.len());
    while low < high {
        let middle = usize::midpoint(low, high);
        let (name, variables) = MESSAGES[middle];
        match compare(name.as_bytes(), id.as_bytes()) {
            0 => return Some(variables),
            1 => high = middle,
            _ => low = middle + 1,
        }
    }
    None
}

const fn has(names: &[&str], name: &str) -> bool {
    let mut i = 0;
    while i < names.len() {
        if compare(names[i].as_bytes(), name.as_bytes()) == 0 {
            return true;
        }
        i += 1;
    }
    false
}

/// 0 when `a` and `b` are the same, 1 when `a` comes after `b`, −1 when it comes before:
/// `Ord` cannot be called in a constant.
const fn compare(a: &[u8], b: &[u8]) -> i8 {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return if a[i] > b[i] { 1 } else { -1 };
        }
        i += 1;
    }
    if a.len() == b.len() {
        0
    } else if a.len() > b.len() {
        1
    } else {
        -1
    }
}
