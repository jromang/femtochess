//! What to say, for the screens that teach it: the very words that are understood.

use femtochess_i18n::Language;
use shakmaty::{File, Role};

use crate::phrases::{Order, piece};
use crate::words::Lines;

/// A piece's name: "knight".
pub fn piece_name(language: Language, role: Role) -> &'static str {
    word(language, piece(role))
}

/// A file's radio word: "Alpha".
pub fn radio_word(language: Language, file: File) -> &'static str {
    word(language, 14 + usize::from(file))
}

/// The shortest way to give an order: "take back".
pub fn order_name(language: Language, order: Order) -> &'static str {
    order
        .commands()
        .first()
        .map_or("", |&at| command(language, at))
}

/// "castles kingside".
pub fn castling_name(language: Language) -> &'static str {
    command(language, 0)
}

fn word(language: Language, at: usize) -> &'static str {
    Lines::of(language).words.get(at).map_or("", String::as_str)
}

fn command(language: Language, at: usize) -> &'static str {
    Lines::of(language)
        .commands
        .get(at)
        .map_or("", String::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_taught_is_in_the_lines() {
        let fr = Language::Fr;
        assert_eq!(piece_name(fr, Role::Bishop), "fou");
        assert_eq!(radio_word(fr, File::H), "Hotel");
        assert_eq!(order_name(fr, Order::TakeBack), "reprends le coup");
        assert_eq!(castling_name(fr), "petit roque");
        for language in Language::ALL {
            assert!(
                Order::ALL
                    .iter()
                    .all(|&o| !order_name(language, o).is_empty())
            );
        }
    }
}
