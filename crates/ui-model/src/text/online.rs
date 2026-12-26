//! The texts of Lichess's screens and of an online game.

use super::{Language, message};

// Lichess.
texts! {
    signed_in = "signed-in";
    /// Over a QR code: Lichess's sign-in, the board's own network.
    scan = "scan";
    scan_hint = "scan-hint";
    checking = "checking";
    not_signed_in = "not-signed-in";
    sign_in = "sign-in";
    sign_out = "sign-out";
    cannot_sign_in = "cannot-sign-in";
    ready_online = "ready-online";
    lichess_ai = "lichess-ai";
    casual = "casual";
    rated = "rated";
    no_engine_help = "no-engine-help";
    looking = "looking";
    starting = "starting";
    anonymous = "anonymous";
    offer_draw = "offer-draw";
    accept_draw = "accept-draw";
    draw_offered = "draw-offered";
    opponent_gone = "opponent-gone";
    resign = "resign";
    confirm_resign = "confirm-resign";
    confirm_resign_hint = "confirm-resign-hint";
    abort = "abort";
    claim_victory = "claim-victory";
    claim_hint = "claim-hint";
    reconnecting = "reconnecting";
    challenge = "challenge";
    random_colours = "random-colours";
}

/// "Signed in as jromang".
pub fn signed_in_as(lang: Language, user: &str) -> String {
    message!(lang, "signed-in-as", user = user)
}

/// "Lichess AI level 3".
pub fn ai_name(lang: Language, level: u8) -> String {
    message!(lang, "lichess-ai-level", level = level)
}

/// The AI on the game screens, where room is short: "AI level 3".
pub fn ai_short(lang: Language, level: u8) -> String {
    message!(lang, "ai-level", level = level)
}

/// Lichess's name for a clock's speed.
pub fn speed(lang: Language, tc: femtochess_core::clock::TimeControl) -> String {
    use femtochess_lichess::play::Kind;
    match Kind::of(tc) {
        Kind::UltraBullet => message!(lang, "speed-ultra-bullet"),
        Kind::Bullet => message!(lang, "speed-bullet"),
        Kind::Blitz => message!(lang, "speed-blitz"),
        Kind::Rapid => message!(lang, "speed-rapid"),
        Kind::Classical => message!(lang, "speed-classical"),
    }
}

/// "Casual · Rapid 10+5".
pub fn online_caption(
    lang: Language,
    rated: bool,
    tc: femtochess_core::clock::TimeControl,
) -> String {
    let mode = if rated {
        self::rated(lang)
    } else {
        casual(lang)
    };
    format!("{mode} · {} {}", speed(lang, tc), tc.label())
}

/// "Your clock: 8:05".
pub fn your_clock(lang: Language, clock: &str) -> String {
    message!(lang, "your-clock", clock = clock)
}

/// Why Lichess failed: signing in, a request.
pub fn failure(lang: Language, why: &crate::Failure) -> String {
    why.text(lang)
}

/// The board's sign-in page, for a computer: "PC: 192.168.1.20:8645/K7QX2M".
pub fn or_open(lang: Language, address: &str) -> String {
    let short = address.trim_start_matches("http://").trim_end_matches('/');
    message!(lang, "or-open", address = short)
}
