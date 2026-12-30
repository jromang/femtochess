//! The texts of the settings' pages, of the player's rating and of the tutor.

use super::{Language, message};

// The settings.
texts! {
    settings = "settings";
    maias_time = "maias-time";
    human_time = "human-time";
    instant = "instant";
    /// The settings' row of the vintage machines' speed, and its values.
    vintage_time = "vintage-time";
    vintage_live = "vintage-live";
    vintage_real = "vintage-real";
    vintage_fast = "vintage-fast";
    your_rating = "your-rating";
}

/// The vintage machines' speed, as the settings' row shows it.
pub fn vintage_speed(lang: Language, speed: femtochess_core::preferences::VintageSpeed) -> String {
    use femtochess_core::preferences::VintageSpeed;
    match speed {
        VintageSpeed::Live => vintage_live(lang),
        VintageSpeed::Real => vintage_real(lang),
        VintageSpeed::Fast => vintage_fast(lang),
    }
}

/// The settings' row: "Lichess Rapid 1720".
pub fn rating_lichess(lang: Language, pool: &str, elo: u32) -> String {
    message!(lang, "rating-lichess", pool = pool, elo = elo)
}

// The player's rating: its page, the end of a game, and the guests.
texts! {
    guest = "guest";
    guest_plays = "guest-plays";
    guest_detail = "guest-detail";
    /// Under Maia's level on New game, when it follows the player's.
    your_level = "your-level";
    rating_none = "rating-none";
    rating_set = "rating-set";
    rating_start_over = "rating-start-over";
    /// The same button, tapped once.
    rating_sure = "rating-sure";
    rating_from = "rating-from";
    rating_automatic = "rating-automatic";
    rating_by_hand = "rating-by-hand";
    rating_maia = "rating-maia";
    maia_as_set = "maia-as-set";
    maia_follows = "maia-follows";
    result_won = "result-won";
    result_drawn = "result-drawn";
    result_lost = "result-lost";
    who_played = "who-played";
    who_played_detail = "who-played-detail";
    who_me = "who-me";
    who_guest = "who-guest";
}

/// Under the player's rating: "Your Lichess Rapid rating".
pub fn rating_from_lichess(lang: Language, pool: &str) -> String {
    message!(lang, "rating-from-lichess", pool = pool)
}

/// "9 games · still settling".
pub fn rating_settling(lang: Language, games: u32) -> String {
    message!(lang, "rating-settling", games = games)
}

pub fn rating_games(lang: Language, games: u32) -> String {
    message!(lang, "rating-games", games = games)
}

/// Under a rating set by hand: what the games say.
pub fn rating_beside(lang: Language, elo: &str) -> String {
    message!(lang, "rating-beside", elo = elo)
}

/// Why a game over does not count: "Not counted: a hint".
pub fn not_counted(lang: Language, why: femtochess_core::estimate::Uncounted) -> String {
    use femtochess_core::estimate::Uncounted;
    let why = match why {
        Uncounted::Guest => "guest",
        Uncounted::Hint => "hint",
        Uncounted::TakenBack => "takeback",
        Uncounted::Switched => "sides",
        Uncounted::MovedNow => "now",
        Uncounted::FromPosition => "position",
        Uncounted::Short => "short",
    };
    message!(lang, "not-counted", why = why)
}

/// A choice kept that the device cannot use now: "Study PC · No Wi-Fi on this device".
pub fn kept_unused(lang: Language, choice: &str, why: &str) -> String {
    message!(lang, "kept-unused", choice = choice, why = why)
}

// The settings: the language.
texts! {
    /// The settings' row, and its page's title.
    language = "language";
    /// On the language page, under the language in use.
    language_in_use = "language-in-use";
}

/// Under a language on the language page: its name in the language of the screens, "French".
pub fn language_name(lang: Language, language: Language) -> String {
    lang.text(&format!("language-name-{}", language.code()))
}

/// PicoChess's modes.
pub fn mode_name(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    use femtochess_core::commands::Mode;
    match mode {
        Mode::Normal => message!(lang, "mode-normal"),
        Mode::PgnReplay => message!(lang, "mode-pgn-replay"),
        Mode::Analysis => message!(lang, "mode-analysis"),
        Mode::Kibitz => message!(lang, "mode-kibitz"),
        Mode::Observe => message!(lang, "mode-observe"),
        Mode::Ponder => message!(lang, "mode-ponder"),
        Mode::Training => message!(lang, "mode-training"),
        Mode::Remote => message!(lang, "mode-remote"),
        Mode::Brain => message!(lang, "mode-brain"),
    }
}

/// A mode that does not exist yet.
pub fn mode_unavailable(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    message!(lang, "mode-unavailable", mode = &mode)
}

/// A mode that needs Gaia, without its network on the card.
pub fn needs_gaia(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    message!(lang, "mode-needs-gaia", mode = &mode)
}

// The tutor (#90): its settings, its screen, its news, its comments in the saved game.
texts! {
    /// The settings' row, and its page.
    tutor = "tutor";
    /// On the page, under the level in use.
    tutor_in_use = "tutor-in-use";
    /// The tutor's screen's buttons: the move taken back, or left as it is.
    tutor_take_back = "tutor-take-back";
    tutor_keep = "tutor-keep";
    /// A `?!`, in the game's news.
    tutor_dubious = "tutor-dubious";
}

/// A level's name: "Off", "Your mistakes".
pub fn tutor_level(lang: Language, level: femtochess_core::preferences::TutorLevel) -> String {
    use femtochess_core::preferences::TutorLevel;
    match level {
        TutorLevel::Off => message!(lang, "tutor-level-off"),
        TutorLevel::Mistakes => message!(lang, "tutor-level-mistakes"),
        TutorLevel::Players => message!(lang, "tutor-level-players"),
    }
}

/// What a level does, under its name on the tutor's page.
pub fn tutor_about(lang: Language, level: femtochess_core::preferences::TutorLevel) -> String {
    use femtochess_core::preferences::TutorLevel;
    match level {
        TutorLevel::Off => message!(lang, "tutor-about-off"),
        TutorLevel::Mistakes => message!(lang, "tutor-about-mistakes"),
        TutorLevel::Players => message!(lang, "tutor-about-players"),
    }
}

/// A bad mark's name: "Blunder", "Mistake", "Dubious move"; the good ones have none.
pub fn tutor_mark(lang: Language, mark: crate::tutor::Mark) -> String {
    use crate::tutor::Mark;
    match mark {
        Mark::Blunder => message!(lang, "tutor-blunder"),
        Mark::Mistake => message!(lang, "tutor-mistake"),
        Mark::Dubious => message!(lang, "tutor-dubious"),
        Mark::Brilliant | Mark::Good | Mark::Interesting => String::new(),
    }
}

/// Why a move is bad: "loses a piece".
pub fn tutor_reason(lang: Language, reason: crate::tutor::Reason) -> String {
    use crate::tutor::Reason;
    match reason {
        Reason::AllowsMate => message!(lang, "tutor-allows-mate"),
        Reason::MissesMate => message!(lang, "tutor-misses-mate"),
        Reason::LosesQueen => message!(lang, "tutor-loses-queen"),
        Reason::LosesRook => message!(lang, "tutor-loses-rook"),
        Reason::LosesExchange => message!(lang, "tutor-loses-exchange"),
        Reason::LosesPiece => message!(lang, "tutor-loses-piece"),
        Reason::LosesPawn => message!(lang, "tutor-loses-pawn"),
        Reason::LosesAdvantage => message!(lang, "tutor-loses-advantage"),
        Reason::BetterMove => message!(lang, "tutor-better-move"),
    }
}

/// The opponent's answer to fear: "Threat …♞xe5".
pub fn tutor_threat(lang: Language, m: &str) -> String {
    message!(lang, "tutor-threat", move = m)
}

/// The better move: "Better ♗b5".
pub fn tutor_better(lang: Language, m: &str) -> String {
    message!(lang, "tutor-better", move = m)
}

/// What players of a rating play: "6% of players at 1500 play it" (`percent` as
/// [`percent`](super::game::percent) writes it, `rating` a rating or a band).
pub fn tutor_players(lang: Language, percent: &str, rating: &str) -> String {
    message!(
        lang,
        "tutor-players-share",
        percent = percent,
        rating = rating
    )
}

/// The better move in the saved game's comments: "Better: Bb5 (+0.4)".
pub fn tutor_pgn_better(lang: Language, m: &str, eval: &str) -> String {
    message!(lang, "tutor-pgn-better", move = m, eval = eval)
}

/// What the tutor lacks, after its level on the settings' row: "no verdict against Maia".
pub fn tutor_row_missing(lang: Language, why: Option<crate::tutor::Missing>) -> String {
    use crate::tutor::Missing;
    match why {
        Some(Missing::Gaia) => message!(lang, "tutor-row-no-gaia"),
        Some(Missing::Room) => message!(lang, "tutor-row-no-room"),
        None => message!(lang, "tutor-row-tree-only"),
    }
}

/// The same, once in a game's news.
pub fn tutor_missing_notice(lang: Language, why: Option<crate::tutor::Missing>) -> String {
    use crate::tutor::Missing;
    match why {
        Some(Missing::Gaia) => message!(lang, "tutor-notice-no-gaia"),
        Some(Missing::Room) => message!(lang, "tutor-notice-no-room"),
        None => message!(lang, "tutor-notice-tree-only"),
    }
}

// The settings: sound and voice.
texts! {
    sound_and_voice = "sound-and-voice";
    /// The sounds' level: none.
    sounds_off = "sounds-off";
    /// The voice: none.
    voice_off = "voice-off";
    sounds = "sounds";
    /// The settings' row of the voice, and its page's title.
    voice = "voice";
    /// On the voice's page, under the voice chosen.
    voice_in_use = "voice-in-use";
    /// The voice's row, the card having none of the screens' language.
    no_voices = "no-voices";
    moves_said = "moves-said";
    essential = "essential";
    all = "all";
    man = "man";
    woman = "woman";
    opponents = "opponents";
    both_sides = "both-sides";
    /// Says a sample move.
    try_voice = "try-voice";
    no_voice = "no-voice";
}

// The settings: the playing profiles.
texts! {
    playing_profiles = "playing-profiles";
    local_player = "local-player";
    player_locked = "player-locked";
    temporary_guest = "temporary-guest";
    player_active = "player-active";
    player_loading = "player-loading";
    /// A profile's name, before its number.
    playing_profile = "playing-profile";
    /// What a profile needs is not there.
    profile_missing = "profile-missing";
    profile_save = "profile-save";
    profile_failed = "profile-failed";
}

// The settings: lend your voice (#104).
texts! {
    voice_title = "voice-title";
    voice_summary = "voice-summary";
    voice_intro = "voice-intro";
    voice_restarts = "voice-restarts";
    voice_go_on = "voice-go-on";
}

// The settings: the opening book.
texts! {
    opening_book = "opening-book";
    no_book = "no-book";
    not_for_maia = "not-for-maia";
    no_books_on_card = "no-books-on-card";
}

// The settings: the computers of the network, for their engines.
texts! {
    computer_engine = "computer-engine";
    board_only = "board-only";
    in_use = "in-use";
    in_use_not_found = "in-use-not-found";
    paired = "paired";
    tap_to_pair = "tap-to-pair";
    tap_to_pair_again = "tap-to-pair-again";
    pairing = "pairing";
    /// Under a pairing's code and the computer that accepts it.
    tap_to_cancel = "tap-to-cancel";
    search_again = "search-again";
    no_computer = "no-computer";
}

/// The pairing's code, as the computer shows it too: "Code 123 456".
pub fn pairing_code(lang: Language, code: &str) -> String {
    let code = femtochess_remote::spaced(code);
    message!(lang, "pairing-code", code = &code)
}

/// Under the code: "Accept it on Study PC", then [`tap_to_cancel`] on a line of its own.
pub fn accept_on(lang: Language, computer: &str) -> String {
    message!(lang, "accept-on", computer = computer)
}

/// Why a pairing failed: "Not paired: refused on the computer".
pub fn not_paired(lang: Language, why: crate::NotPaired) -> String {
    use crate::NotPaired;
    let why = match why {
        NotPaired::Cancelled => message!(lang, "pairing-cancelled"),
        NotPaired::NotInTime => message!(lang, "pairing-not-in-time"),
        NotPaired::Refused => message!(lang, "pairing-refused"),
        NotPaired::Busy => message!(lang, "pairing-busy"),
        NotPaired::NoAnswer => message!(lang, "pairing-no-answer"),
        NotPaired::NotFound => message!(lang, "pairing-not-found"),
        NotPaired::NotABridge => message!(lang, "pairing-not-a-bridge"),
        NotPaired::OldBridge => message!(lang, "pairing-old-bridge"),
        NotPaired::OldBoard => message!(lang, "pairing-old-board"),
        NotPaired::NotKept => message!(lang, "pairing-not-kept"),
    };
    message!(lang, "not-paired", why = &why)
}

// The settings: FemtoChess Web.
texts! {
    web_enable = "web-enable";
    web_disable = "web-disable";
    web_disable_pin = "web-disable-pin";
    web_stop = "web-stop";
    web_pin_required = "web-pin-required";
    web_require_pin = "web-require-pin";
    web_no_pin = "web-no-pin";
    web_pin_warning = "web-pin-warning";
    web_pin_not_saved = "web-pin-not-saved";
    /// While it is closed.
    web_trusted = "web-trusted";
    /// A browser holds the board's code.
    web_paired = "web-paired";
    /// The code is no longer known: the board started again gives another.
    web_restart = "web-restart";
}

// The settings: Wi-Fi.
texts! {
    wifi = "wifi";
    checking_wifi = "checking-wifi";
    not_set_up = "not-set-up";
    no_network_in_range = "no-network-in-range";
    setting_up = "setting-up";
    on_it = "on-it";
    connecting = "connecting";
    offline = "offline";
    /// The board on the network, before its address: "Connected · 192.168.1.20".
    wifi_connected = "wifi-connected";
    none_in_range = "none-in-range";
    wifi_why = "wifi-why";
    set_up_a_network = "set-up-a-network";
    another_network = "another-network";
    scan_wifi_hint = "scan-wifi-hint";
    on_your_phone = "on-your-phone";
    choose_on_phone = "choose-on-phone";
    try_again_on_phone = "try-again-on-phone";
    wrong_password = "wrong-password";
    not_in_range = "not-in-range";
    no_address = "no-address";
}

/// A network that failed, and why: "Home: wrong password".
pub fn wifi_failed(lang: Language, ssid: &str, why: &str) -> String {
    message!(lang, "wifi-failed", ssid = ssid, why = why)
}

pub fn connecting_to(lang: Language, ssid: &str) -> String {
    message!(lang, "connecting-to", ssid = ssid)
}

pub fn could_not_join(lang: Language, ssid: &str, why: &str) -> String {
    message!(lang, "could-not-join", ssid = ssid, why = why)
}

/// The board's own network, under the QR code.
pub fn own_network(lang: Language, network: &str, password: &str) -> String {
    message!(lang, "own-network", network = network, password = password)
}

/// For a phone whose page did not open by itself.
pub fn page_address(lang: Language, address: &str) -> String {
    message!(lang, "page-address", address = address)
}
