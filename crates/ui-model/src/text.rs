//! The texts of the screens, in the player's language: each a message of the language's Fluent
//! file (`crates/i18n/locales/`, English the reference), found by a function named as the message
//! (`new_game` is `new-game`). Names (of programs, engines, players, openings) and the chess
//! notation are not translated: they stay here, as constants.
//!
//! A text that `format!` composed is a whole message with its variables, so that a language can
//! order its words; the separators of the screens' lines (" · ") are layout, left to the callers.

use femtochess_core::game::GameEnd;
use femtochess_core::session::Note;
use femtochess_core::shakmaty::{CastlingSide, Chess, Color, Move, Position, Role};
pub use femtochess_i18n::{Arg, Language, message};

/// Texts without variables: a function of the language for each, named as its message.
macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident = $id:literal;)*) => {
        $(
            $(#[$doc])*
            pub fn $name(lang: Language) -> String {
                message!(lang, $id)
            }
        )*
    };
}

// Words used on many screens.
texts! {
    you = "you";
    white = "white";
    black = "black";
    random = "random";
    start = "start";
    cancel = "cancel";
    close = "close";
    undo = "undo";
    set_up = "set-up";
    try_again = "try-again";
    /// On the buttons that open the New game screen, and under the board when a game begins.
    new_game = "new-game";
    accept = "accept";
    decline = "decline";
    forget = "forget";
    never = "never";
}

/// The setting just chosen, as a notice: "Clock: 15+10".
pub fn setting_chosen(lang: Language, name: &str, value: &str) -> String {
    message!(lang, "setting-chosen", name = name, value = value)
}

/// "Level 3": a vintage program's level on its own, Lichess AI's.
pub fn level(lang: Language, level: u8) -> String {
    message!(lang, "level", level = level)
}

/// A vintage program's level, on its own: "Level 3".
pub fn level_number(lang: Language, n: u8) -> String {
    level(lang, n)
}

// The names that are not translated.
/// The top bar's name, when the time is not shown there.
pub const NAME: &str = "FemtoChess";
/// The strong opponent's name.
pub const GAIA: &str = "Gaia";
pub const LICHESS: &str = "Lichess";
/// The board's page for the browsers of the network.
pub const FEMTOCHESS_WEB: &str = "FemtoChess Web";
/// Its code, for a phone's camera or typed.
pub const QR_PIN: &str = "QR / PIN";
/// The network by a cable.
pub const ETHERNET: &str = "Ethernet";
/// The endgame tables, and their distance to zeroing (the next capture or pawn move).
pub const SYZYGY: &str = "Syzygy";
pub const DTZ: &str = "DTZ";
/// The time while it is not known.
pub const UNKNOWN_TIME: &str = "--:--";

/// "Maia 1500".
pub fn maia(elo: u32) -> String {
    format!("Maia {elo}")
}

/// A program's strength, from the catalogue: "≈2040".
pub fn about_elo(elo: u16) -> String {
    format!("≈{elo}")
}

// The Home screen (#176).
texts! {
    /// Back to it: from the set-up screen, a game no longer in progress, Gaia's analysis.
    home = "home";
    /// Its card that opens New game.
    play_card = "play-card";
    /// Its card's way to the set-up screen.
    or_set_up = "or-set-up";
    analyse = "analyse";
    online = "online";
    puzzles = "puzzles";
    openings = "openings";
    /// Under Openings, before one is chosen.
    openings_detail = "openings-detail";
    /// Its tile that opens the settings: shorter than their title, if need be.
    settings_tile = "settings-tile";
    /// Under Settings.
    settings_detail = "settings-detail";
    /// Analyse, without Gaia's network on the card (nor a computer of the network in its place).
    no_gaia = "no-gaia";
}

// The recorded games (#91).
texts! {
    /// The lists' title, and Home's tile.
    games_title = "games-title";
    /// Under the tile's name.
    games_detail = "games-detail";
    /// The games the board saved.
    games_played = "games-played";
    /// The PGN files copied to the card.
    games_files = "games-files";
    /// A file that holds a list of games.
    several_games = "several-games";
    unreadable_game = "unreadable-game";
    more_games = "more-games";
    no_games_played = "no-games-played";
    no_games_files = "no-games-files";
    /// The button that replays the game on the board.
    replay = "replay";
    /// A game whose moves stop before its end.
    replay_cut = "replay-cut";
    replay_set_up = "replay-set-up";
    replay_set_up_note = "replay-set-up-note";
    replay_play = "replay-play";
    replay_end = "replay-end";
    take_over = "take-over";
}

// The puzzles (#100).
texts! {
    puzzles_missing = "puzzles-missing";
    puzzle_theme = "puzzle-theme";
    puzzle_any = "puzzle-any";
    puzzle_any_about = "puzzle-any-about";
    /// The headings of the themes.
    puzzle_mates = "puzzle-mates";
    puzzle_tactics = "puzzle-tactics";
    puzzle_stages = "puzzle-stages";
    puzzle_level = "puzzle-level";
    puzzle_easier = "puzzle-easier";
    puzzle_mine = "puzzle-mine";
    puzzle_harder = "puzzle-harder";
    puzzle_pieces = "puzzle-pieces";
    puzzle_pieces_any = "puzzle-pieces-any";
    puzzle_pieces_few = "puzzle-pieces-few";
    puzzle_none = "puzzle-none";
    puzzle_set_up = "puzzle-set-up";
    puzzle_another = "puzzle-another";
    puzzle_white_played = "puzzle-white-played";
    puzzle_black_played = "puzzle-black-played";
    puzzle_find = "puzzle-find";
    puzzle_look = "puzzle-look";
    puzzle_solution = "puzzle-solution";
    puzzle_wrong = "puzzle-wrong";
    puzzle_wrong_text = "puzzle-wrong-text";
    puzzle_right = "puzzle-right";
    puzzle_solved = "puzzle-solved";
    puzzle_over = "puzzle-over";
    puzzle_next = "puzzle-next";
}

// The openings (#101).
texts! {
    repertoire = "repertoire";
    /// A file never trained.
    repertoire_new = "repertoire-new";
    repertoire_books = "repertoire-books";
    repertoire_no_files = "repertoire-no-files";
    repertoire_no_line = "repertoire-no-line";
    repertoire_unreadable = "repertoire-unreadable";
    opening_side = "opening-side";
    opening_moves = "opening-moves";
    opening_from_memory = "opening-from-memory";
    /// The moves shown; and the button that shows the one to find.
    opening_show = "opening-show";
    opening_set_up = "opening-set-up";
    opening_from_start = "opening-from-start";
    opening_next_set_up = "opening-next-set-up";
    opening_your_move = "opening-your-move";
    /// Under the repertoire's first move, when another one is asked for.
    opening_other = "opening-other";
    opening_wrong = "opening-wrong";
    opening_leave = "opening-leave";
    opening_done = "opening-done";
    opening_again = "opening-again";
    opening_play_on = "opening-play-on";
    opening_next = "opening-next";
}

/// "31 of 42 lines": those the player knows.
pub fn repertoire_known(lang: Language, known: u32, all: u32) -> String {
    message!(
        lang,
        "repertoire-known",
        known = Arg::Count(known.into()),
        count = Arg::Count(all.into())
    )
}

/// The next line starts at this move, from another reply of the opponent.
pub fn opening_back_reply(lang: Language, number: u32) -> String {
    message!(lang, "opening-back-reply", number = number)
}

/// Or where the player has another move.
pub fn opening_back_move(lang: Language, number: u32) -> String {
    message!(lang, "opening-back-move", number = number)
}

/// "2 missed": the moves of a line that took help or a mistake.
pub fn opening_missed(lang: Language, count: usize) -> String {
    message!(lang, "opening-missed", count = Arg::Count(count as u64))
}

/// "Rated 1556": a puzzle.
pub fn puzzle_rated(lang: Language, rating: u32) -> String {
    message!(lang, "puzzle-rated", rating = rating)
}

/// "5 in a row".
pub fn puzzle_streak(lang: Language, count: u32) -> String {
    message!(lang, "puzzle-streak", count = Arg::Count(count.into()))
}

/// The message of a theme named as Lichess does: "backRankMate" is `theme-back-rank-mate`.
fn theme_id(theme: &str) -> String {
    let mut id = "theme-".to_string();
    for c in theme.chars() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            id.push('-');
        }
        id.push(c.to_ascii_lowercase());
    }
    id
}

/// A puzzle's theme: "Back-rank mate".
pub fn theme(lang: Language, theme: &str) -> String {
    lang.text(&theme_id(theme))
}

/// And what it is, in a few words.
pub fn theme_about(lang: Language, theme: &str) -> String {
    lang.text(&format!("{}-about", theme_id(theme)))
}

/// A recorded game's date: "23 Dec 2026".
pub fn game_date(lang: Language, year: u16, month: u8, day: u8) -> String {
    let month = month_short(lang, month);
    message!(
        lang,
        "game-date",
        day = Arg::Count(day.into()),
        month = &month,
        year = year
    )
}

/// The Play card's line: the opponent and the clock of the next game, "Maia 1500 · 15+10".
pub fn next_game(
    lang: Language,
    opponent: &str,
    cadence: &femtochess_core::clock::Cadence,
) -> String {
    format!("{opponent} · {}", self::cadence(lang, cadence))
}

// The game's other actions (#214).
texts! {
    /// The button that makes the opponent play at once.
    move_now = "move-now";
    switch_sides = "switch-sides";
    /// The button that undoes the change just made.
    switch_back = "switch-back";
    /// Beside the opponent's first move after it.
    now_white = "now-white";
    now_black = "now-black";
    /// Under "Set up a position" in the menu.
    set_up_detail = "set-up-detail";
}

/// The opponent takes White, the player Black.
pub fn takes_white(lang: Language, opponent: &str) -> String {
    message!(lang, "takes-white", who = opponent)
}

/// The opponent takes Black, the player White.
pub fn takes_black(lang: Language, opponent: &str) -> String {
    message!(lang, "takes-black", who = opponent)
}

/// In the saved game, where the sides changed.
pub fn sides_switched(lang: Language, player: Color) -> String {
    match player {
        Color::White => message!(lang, "sides-switched-white"),
        Color::Black => message!(lang, "sides-switched-black"),
    }
}

// The set-up screen, and a game a power cut interrupted.
texts! {
    set_up_title = "set-up-title";
    set_up_hint = "set-up-hint";
    board_disconnected = "board-disconnected";
    /// The set-up screen while the link to the board is lost.
    board_lost_set_up = "board-lost-set-up";
    /// A game a power cut interrupted, offered when the board is switched on again.
    interrupted_title = "interrupted-title";
    interrupted_hint = "interrupted-hint";
    resume = "resume";
    /// The button that opens the position setup.
    set_up_a_position_button = "set-up-a-position-button";
}

/// The interrupted game: its move and the player's side.
pub fn interrupted_detail(lang: Language, move_number: u32, human: Color) -> String {
    let side = match human {
        Color::White => "white",
        Color::Black => "black",
    };
    message!(lang, "interrupted-detail", move = move_number, side = side)
}

// The New game screen.
texts! {
    /// Its title, short: the link to Lichess shares its bar.
    new_game_title = "new-game-title";
    human_like = "human-like";
    strong = "strong";
    vintage = "vintage";
    elo = "elo";
    /// The strong opponent, in place of the Elo: what it is.
    gaia_about = "gaia-about";
    /// A machine whose ROM is not on the card, in place of its description.
    rom_missing = "rom-missing";
}

/// Under Maia's Elo on the New game screen: "you 1720", "you 1519?", "you +100".
pub fn you_rated(lang: Language, elo: &str) -> String {
    message!(lang, "you-rated", elo = elo)
}

/// A vintage program's level: "Level 3 · 20 s a move".
pub fn vintage_level(lang: Language, n: u8, pace: femtochess_core::preferences::Pace) -> String {
    let pace = vintage_pace(lang, pace);
    message!(lang, "vintage-level", level = n, pace = &pace)
}

/// How long a vintage program's level thinks: "30 s a move", "40 moves in 2 h".
pub fn vintage_pace(lang: Language, pace: femtochess_core::preferences::Pace) -> String {
    use femtochess_core::preferences::Pace;
    match pace {
        Pace::Depth(depth) => message!(lang, "cadence-depth", depth = depth),
        Pace::Move(s) if s < 60 || s % 60 != 0 => {
            message!(lang, "vintage-pace-seconds-a-move", seconds = s)
        }
        Pace::Move(s) => message!(lang, "vintage-pace-minutes-a-move", minutes = s / 60),
        Pace::Game(m) => message!(lang, "vintage-pace-minutes-a-game", minutes = m),
        Pace::Moves(moves, minutes) if minutes % 60 == 0 => message!(
            lang,
            "vintage-pace-moves-in-hours",
            moves = Arg::Count(moves.into()),
            hours = minutes / 60
        ),
        Pace::Moves(moves, minutes) => message!(
            lang,
            "vintage-pace-moves-in-minutes",
            moves = Arg::Count(moves.into()),
            minutes = minutes
        ),
    }
}

/// The vintage opponent's programs, by their name in the preferences: what the New game screen
/// and the picker show, never translated.
#[expect(clippy::too_many_lines, reason = "to be generated by #282")]
pub fn vintage_name(set: &str) -> &'static str {
    match set {
        "microchess" => "MicroChess 1976",
        "sargon25" => "Sargon 2.5 1980",
        "gms30" => "Sargon 3.0 GMS 1981",
        "gms40" => "Sargon 4.0 GMS 1984",
        "sargon35" => "Sargon 3.5 1983",
        "arbv2" => "Sargon 4.0",
        "rebel5" => "Rebel 5.0 1986",
        "mm4" => "MM IV 1987",
        "mm5" => "MM V 1990",
        "ssensor4" => "Super Sensor IV 1981",
        "const" => "Constellation 1983",
        "const36" => "Constellation 3.6 1984",
        "constq" => "Constellation Quattro 1986",
        "supercon" => "Super Constellation 1984",
        "fexcel12a" => "Excellence EP12 1985",
        "fexcel12" => "Excellence EP12 4 MHz 1985",
        "fexcela" => "Excellence 1985",
        "fexcel" => "Excellence 1987",
        "fexcelp" => "Par Excellence 1986",
        "granits" => "Granit S 1986",
        "glasgow" => "Glasgow 1984",
        "amsterd" => "Amsterdam 1985",
        "amsterdg" => "Amsterdam (Glasgow) 1985",
        "dallas16" => "Dallas 1986",
        "dallas16g" => "Dallas (Glasgow) 1986",
        "roma16" => "Roma 1987",
        "roma16g" => "Roma (Glasgow) 1987",
        "dallas32" => "Dallas 68020 1986",
        "dallas32a" => "Dallas 68020 (2) 1986",
        "roma32" => "Roma 68020 1987",
        "const36a" => "Constellation 3.6 1986",
        "cexpert" => "Constellation Expert 1985",
        "cfortea" => "Constellation Forte A 1986",
        "cfortea1" => "Constellation Forte A2 1986",
        "cforteb" => "Constellation Forte B 1987",
        "cforteb1" => "Constellation Forte B2 1987",
        "sexperta" => "Super Expert A 1988",
        "sexperta1" => "Super Expert A2 1987",
        "sexperta2" => "Super Expert A3 1987",
        "sexpertb" => "Super Expert B 1988",
        "sexpertc" => "Super Expert C 3.6 1990",
        "sexpertc1" => "Super Expert C 3.0 1990",
        "sexpertc2" => "Super Expert C 1.2 1990",
        "sfortea" => "Super Forte A 1987",
        "sfortea1" => "Super Forte A2 1987",
        "sfortea2" => "Super Forte A3 1987",
        "sforteb" => "Super Forte B 1988",
        "sfortec" => "Super Forte C 3.6 1990",
        "sfortec1" => "Super Forte C 1.2 1990",
        "sgalaxyb" => "Galaxy 1.03 1988",
        "sgalaxya" => "Galaxy 2.00 1988",
        "sgalaxy" => "Galaxy 2.03 1988",
        "sdtora" => "Dominator 2.04 1989",
        "sdtor" => "Dominator 2.05 1989",
        "scmder" => "Commander 2.00 1989",
        "y532xl" => "532 XL 1989",
        "mondial" => "Mondial 1985",
        "bup" => "B&P 1985",
        "bupa" => "B&P (set 2) 1985",
        "bupb" => "B&P (set 3) 1985",
        "bupp" => "B&P (prototype) 1985",
        "mm2" => "MM II 1985",
        "mm2a" => "MM II v3.00 1985",
        "mm2b" => "MM II v2.00 1985",
        "mm2c" => "MM II (set 4) 1985",
        "mm2d" => "MM II (set 5) 1985",
        "mm2e" => "MM II (set 6) 1985",
        "mm2f" => "MM II (set 7) 1985",
        "mm2nona" => "Nona (MM II) 1985",
        "smondial" => "Super Mondial 1986",
        "smondialab" => "Super Mondial (AB) 1986",
        "smondialb" => "Super Mondial (B) 1986",
        "rebel5a" => "Rebel 5.0 (set 2) 1986",
        "rebel5b" => "Rebel 5.0 (set 3) 1986",
        "mm4a" => "MM IV v7.00 1987",
        "mm4b" => "MM IV v6.00 1987",
        "mm4tk" => "MM IV TurboKit 1987",
        "montec" => "Monte Carlo 1987",
        "monteca" => "Monte Carlo (MC2) 1987",
        "mondial2" => "Mondial II 1987",
        "mega4" => "Mega IV 1988",
        "mega4a" => "Mega IV (set 2) 1988",
        "smondial2" => "Super Mondial II 1989",
        "academy" => "Academy 1989",
        "academyg" => "Academy (German) 1989",
        "academyga" => "Academy (German, set 2) 1989",
        "academygb" => "Academy (German, set 3) 1989",
        "academyd" => "Academy (Dutch) 1989",
        "academytt" => "Academy T+T 1989",
        "mm4rebel" => "Rebel (MM IV) 1989",
        "montec4" => "Monte Carlo IV 1989",
        "polgara" => "Polgar v1.10 1989",
        "polgar" => "Polgar 1990",
        "polgar10" => "Polgar 10 MHz 1990",
        "polgar101" => "Polgar 10 MHz v10.1 1990",
        "montec4le" => "Monte Carlo IV LE 1990",
        "mm5a" => "MM V v5.0 1990",
        "milano" => "Milano 1991",
        "milanoa" => "Milano v1.01 1991",
        "modena" => "Modena 1992",
        "modenaa" => "Modena (set 2) 1992",
        "modenab" => "Modena (set 3) 1992",
        "nshort" => "Nigel Short 1993",
        "milano10" => "Milano v1.02 10 MHz 1991",
        "milanoa10" => "Milano v1.01 10 MHz 1991",
        "nshort10" => "Nigel Short 10 MHz 1993",
        "nshort20" => "Nigel Short 20 MHz 1993",
        "bup25" => "B&P 25.2 2025",
        "mondl68k" => "Mondial 68000XL 1988",
        "alm16" => "Almeria 16 Bit 1988",
        "roma2" => "Roma II 1989",
        "port16" => "Portorose 16 Bit 1989",
        "port32" => "Portorose 32 Bit 1989",
        "port32_oc" => "Portorose 32 Bit (v1.04, 24 MHz) 1989",
        "port32a" => "Portorose 32 Bit (v1.03) 1989",
        "port32a_oc" => "Portorose 32 Bit (v1.03, 24 MHz) 1989",
        "port32b" => "Portorose 32 Bit (v1.01) 1989",
        "port32b_oc" => "Portorose 32 Bit (v1.01, 24 MHz) 1989",
        "port32t" => "Portorose 68030 1989",
        "lyon16" => "Lyon 16 Bit 1990",
        "lyon16a" => "Lyon 16 Bit (v2.07) 1990",
        "lyon32" => "Lyon 32 Bit 1990",
        "lyon32_oc" => "Lyon 32 Bit (24 MHz) 1990",
        "lyon32t" => "Lyon 68030 1990",
        "lyon32t8" => "TM Lyon 1990",
        "van16" => "Vancouver 16 Bit 1991",
        "van32" => "Vancouver 32 Bit 1991",
        "van32_oc" => "Vancouver 32 Bit (24 MHz) 1991",
        "van32t" => "Vancouver 68030 1991",
        "van32t8" => "TM Vancouver 1991",
        "berl32t8p" => "TM Berlin (prototype) 1991",
        "berl16" => "Berlin 68000 1992",
        "berl16_oc" => "Berlin 68000 (v0.03, 24 MHz) 1992",
        "berl16a" => "Berlin 68000 (v0.02) 1992",
        "berl16a_oc" => "Berlin 68000 (v0.02, 24 MHz) 1992",
        "gen32" => "Genius 68030 1993",
        "gen32_oc" => "Genius 68030 (v4.01, 66 MHz) 1993",
        "gen32a" => "Genius 68030 (v4.00) 1993",
        "gen32a_oc" => "Genius 68030 (v4.00, 66 MHz) 1993",
        "montreal" => "Montreal 1993",
        "berlinp" => "Berlin Professional 1994",
        "lond16" => "London 16 Bit 1996",
        "lond32" => "London 32 Bit 1996",
        "lond32_oc" => "London 32 Bit (24 MHz) 1996",
        "lond32t" => "London 68030 1996",
        "lond32t8" => "TM London 1996",
        "gen32l" => "Genius 68030 (London) 1996",
        "gen32l_oc" => "Genius 68030 (London, 66 MHz) 1996",
        "berl16l" => "Berlin 68000 (London) 1996",
        "berl16l_oc" => "Berlin 68000 (London, 24 MHz) 1996",
        "berlinpl" => "Berlin Professional (London) 1996",
        "fex68k" => "Excel 68000 1987",
        "fex68ka" => "Excel 68000 (2) 1987",
        "fex68kb" => "Excel 68000 (3) 1987",
        "fdes2000d" => "Designer 2000 Display 1988",
        "fdes2100d" => "Designer 2100 Display 1988",
        "fdes2100da" => "Designer 2100 Display (2) 1988",
        "fex68km2" => "Excel Mach II 1988",
        "fex68km2a" => "Excel Mach II (2) 1988",
        "fex68km3" => "Excel Mach III 1988",
        "fex68km3a" => "Excel Mach III (2) 1988",
        "fex68km3b" => "Excel Mach III (3) 1988",
        "feagv2" => "Elite Avant Garde V2 1989",
        "feagv3" => "Elite Avant Garde V3 1989",
        "feagv4" => "Elite Avant Garde 2265 1989",
        "feagv4a" => "Elite Avant Garde 2265 (2) 1989",
        "feagv4b" => "Elite Avant Garde 2265 (3) 1989",
        "feagv5" => "Elite Avant Garde V5 1989",
        "feagv6" => "Elite Avant Garde V6 20 MHz 1989",
        "feagv6_oc" => "Elite Avant Garde V6 25 MHz 1989",
        "feagv7a_oc" => "Elite Avant Garde V7 (2) 28 MHz 1989",
        "feagv7c_oc" => "Elite Avant Garde V7 (4) 28 MHz 1989",
        "feagv9" => "Elite Avant Garde V9 (1) 32 MHz 1989",
        "feagv9_oc" => "Elite Avant Garde V9 (1) 40 MHz 1989",
        "feagv9a" => "Elite Avant Garde V9 (2) 32 MHz 1989",
        "feagv9a_oc" => "Elite Avant Garde V9 (2) 40 MHz 1989",
        "feagv9b" => "Elite Avant Garde V9 (3) 32 MHz 1989",
        "feagv9b_oc" => "Elite Avant Garde V9 (3) 40 MHz 1989",
        "feagv9c" => "Elite Avant Garde V9 (4) 32 MHz 1989",
        "feagv9c_oc" => "Elite Avant Garde V9 (4) 40 MHz 1989",
        "fcc20" => "The Final ChessCard 2.0 1989",
        "fcc36" => "The Final ChessCard 3.6 1990",
        "fcc10" => "The Final ChessCard 1.0 1989",
        "fcc15" => "The Final ChessCard 1.5 1990",
        "feagv7" => "Elite Avant Garde 2325 1989",
        "feagv7a" => "Elite Avant Garde 2325 (2) 1989",
        "feagv7b" => "Elite Avant Garde 2325 (3) 1989",
        "feagv7c" => "Elite Avant Garde 2325 (4) 1989",
        "fdes2265" => "Designer Mach III 1989",
        "fdes2265a" => "Designer Mach III (2) 1989",
        "fex68km4" => "Excel Mach IV 1989",
        "fex68km4a" => "Excel Mach IV (2) 1989",
        "feagv10" => "Elite Avant Garde V10 1990",
        "fdes2325" => "Designer Mach IV 1991",
        "premiere" => "Elite Premiere 1992",
        "feagv11" => "Elite Avant Garde V11 2001",
        "diablo68" => "Diablo 68000 1991",
        "diablo68a" => "Diablo 68000 (2) 1991",
        "diablo68b" => "Diablo 68000 (3) 1991",
        "diablo68c" => "Diablo 68000 (4) 1991",
        "scorpio68" => "Scorpio 68000 1991",
        "sphinx40" => "Sphinx 40 1987",
        "chmate" => "Chessmate 1978",
        "prodigy" => "Destiny Prodigy 1982",
        "ssystem3" => "Super System III 1979",
        "ssystem4" => "Super System IV 1980",
        "intchess" => "Intelligent Chess 1980",
        "cncchess3" => "Computer Chess 7013 (Conic) 1981",
        "cncchess2" => "Computer Chess (Conic) 1980",
        "cncchess2x" => "Computer Chess (Conic, modified) 1980",
        "schess" => "Sensor Chess 1981",
        "ccmk5" => "Mark V 1981",
        "prschess" => "President Chess 1982",
        "compan" => "Chess Companion 1982",
        "ccmk6" => "Mark VI/Philidor 1982",
        "conc" => "Conchess 1982",
        "conca" => "Conchess (2) 1982",
        "sstar28k" => "Superstar 28K 1983",
        "concgla" => "Princhess Glasgow 1984",
        "concglap" => "Plymate Glasgow Plus 1984",
        "concglapa" => "Plymate Glasgow Plus (2) 1984",
        "tstar432" => "Turbostar 432 1985",
        "tstar432a" => "Turbostar 432 (2) 1985",
        "tstar432b" => "Turbostar 432 (3) 1985",
        "concams" => "Plymate Amsterdam 1985",
        "concams5" => "Plymate Amsterdam 5.5 MHz 1985",
        "concams8" => "Plymate Amsterdam A2/8 1985",
        "stratos" => "Stratos 1987",
        "stratosa" => "Stratos (2) 1987",
        "tkinga" => "Turbo King 1988",
        "tkingb" => "Turbo King (2) 1988",
        "cc2150" => "Chess Champion 2150 1988",
        "coronaa" => "Corona 1988",
        "coronab" => "Corona (2) 1988",
        "simultanoa" => "Simultano B 1989",
        "simultano" => "Simultano 1989",
        "tking" => "Turbo King II 1990",
        "tkingx" => "Turbo King II D++ 1990",
        "corona" => "Corona II 1990",
        "coronax" => "Corona II D++ 1990",
        "concvicp" => "Plymate Victoria 1990",
        "csc" => "Champion Sensory Challenger 1981",
        "csce" => "Elite Champion Challenger 1981",
        "cscet" => "Elite Champion Travemünde 1981",
        "fpres" => "Prestige 1982",
        "fpresa" => "Prestige (set 2) 1982",
        "fpresb" => "Prestige (set 3) 1982",
        "fpresc" => "Prestige (set 4) 1982",
        "fpresd" => "Prestige (set 5) 1982",
        "fprese" => "Prestige (set 6) 1982",
        "fscc9b" => "Sensory 9 (rev. B) 1982",
        "fscc9c" => "Sensory 9 (rev. C) 1982",
        "fscc9" => "Sensory 9 1982",
        "super9cc" => "Super 9 Sensory Challenger 1983",
        "feas" => "Elite A/S 1983",
        "fpresbu" => "Prestige Budapest 1983",
        "feasbu" => "Elite A/S Budapest 1983",
        "feasbua" => "Elite A/S Budapest EWC 1983",
        "fscc9ps" => "Sensory 9 Playmatic S 1983",
        "fpresgla" => "Prestige Glasgow 1984",
        "feasgla" => "Elite A/S Glasgow 1984",
        "feasglaa" => "Elite A/S Glasgow (set 2) 1984",
        "feasglab" => "Elite A/S Glasgow (set 3) 1984",
        "fscc12a" => "Sensory 12 1984",
        "felega" => "Elegance AS12 1984",
        "felega1" => "Elegance AS12 (set 2) 1984",
        "felega2" => "Elegance AS12 (set 3) 1984",
        "felega3" => "Elegance AS12 (set 4) 1984",
        "feasx" => "Elite A/S Experimental 1985",
        "fexceld" => "Excel Display 1987",
        "fexcelv" => "Voice Excellence 1987",
        "fexcelpa" => "Par Excellence (set 2) 1986",
        "feag" => "Elite Avant Garde 1986",
        "feagpriv" => "Elite Private Line 1986",
        "feag2100" => "Elite Avant Garde 2100 1986",
        "feag2100a" => "Elite Avant Garde 2100 (set 2) 1986",
        "feleg" => "Elegance 1986",
        "fscc12" => "Sensory 12 B 1986",
        "chesstera" => "Chesster 1990",
        "chesster" => "Chesster 1.3 1990",
        "kishona" => "Kishon Chesster 2.2 1991",
        "kishon" => "Kishon Chesster 2.3 1991",
        "compan2" => "Chess Companion II 1983",
        "expchess" => "Explorer Chess 1983",
        "turbo16k" => "Turbo 16K 1986",
        "t1850" => "1850 Table Chess 1986",
        "leonardob" => "Leonardo 1.0 1986",
        "leonardoa" => "Leonardo 1.2 1986",
        "leonardo" => "Leonardo 1.4 1986",
        "turbos24k" => "Turbo S-24K 1986",
        "galileo" => "Galileo 1988",
        "conquist" => "Conquistador 1988",
        "renaissa" => "Renaissance 1989",
        "renaissaa" => "Renaissance (2) 1989",
        "renaissab" => "Renaissance (3) 1989",
        "constjr" => "Constellation Junior 1985",
        "nvip" => "VIP 1987",
        "nprimo" => "Primo 1987",
        "accord" => "Accord 1987",
        "supremo" => "Supremo 1988",
        "nsvipc" => "Super VIP 1.01 1989",
        "nsvipb" => "Super VIP 1.03 1989",
        "nsvipa" => "Super VIP 3.6 1989",
        "nsvip" => "Super VIP 3.7 1989",
        "mentor16" => "Mentor 16 1989",
        "beluga" => "Beluga 1990",
        "nsnova" => "Super Nova 1990",
        "nsnovaa" => "Super Nova (2) 1990",
        "enterp" => "Enterprise S 1984",
        "senterp" => "Super Enterprise 1986",
        "senterpc" => "Super Enterprise 210.C 1986",
        "scprof" => "Chess Professor 1989",
        "y301xl" => "301 XL 1988",
        "y416xl" => "416 XL 1989",
        "europa" => "Europa 1988",
        "triomphe" => "Triomphe 1985",
        "cmpchess" => "CompuChess 1977",
        "ccmk1" => "MK I 1978",
        "cmpchess2" => "CompuChess Second Edition 1978",
        "borisa" => "Boris rev. 00 1978",
        "boris" => "Boris 1978",
        "borisdpl" => "Boris Diplomat 1979",
        "cncchess" => "Computer Chess 7011 1979",
        "chesstrv" => "Chess Traveler 1980",
        "ccdelta1" => "Delta-1 1980",
        "cp2000" => "Chess Partner 2000 1980",
        "mchess" => "Computer Chess (Teletape) 1980",
        "exechess" => "Executive Chess 1981",
        "tchess" => "Electronic Chess 1981",
        "chesstrvi" => "Intercontinental Traveler 1982",
        "nmicro" => "Micro Chess 1981",
        "nmicro2" => "Micro II 1982",
        "mephisto" => "Nitsche-Henne I 1980",
        "mephistoa" => "Nitsche-Henne I (2) 1980",
        "mephisto1x" => "Nitsche-Henne 1X 1981",
        "mephisto2" => "Nitsche-Henne II 1981",
        "mephisto2a" => "Nitsche-Henne II (2) 1981",
        "mephisto2b" => "Nitsche-Henne II (3) 1981",
        "mephistoe2o" => "ESB II (ESB II board) 1981",
        "mephistoe2" => "ESB II 1981",
        "mephistoe2a" => "ESB II (2) 1981",
        "mephistoj" => "Junior 1982",
        "mephisto3" => "Nitsche-Henne III 1983",
        "mephisto3a" => "Nitsche-Henne III (2) 1983",
        "mephisto3b" => "Nitsche-Henne III (3) 1983",
        "mephisto3c" => "Nitsche-Henne III (4) 1983",
        "mephisto3d" => "Nitsche-Henne III (5) 1983",
        "mm1" => "MM I 1983",
        "mm1a" => "MM I (A) 1983",
        "mmirage" => "Mirage 1984",
        "miniscco" => "Mini Sensory Z8 1981",
        "cac_z8" => "Challenger Advanced Chess Z8 1982",
        "cbo_z8" => "Challenger Book Openings Z8 1982",
        "miniscc" => "Mini Sensory II 1982",
        "classica" => "Classic CC8 1985",
        "classic" => "Classic 1986",
        "gambitv" => "Gambit Voice 1987",
        "feldo" => "Eldorado 1990",
        "im01" => "IM-01 1986",
        "im01t" => "IM-01T 1991",
        "im05" => "IM-05 1993",
        "debutm" => "Mirage (Debut-M) 1994",
        "chesskng" => "Chess King 1994",
        "cc1" => "Chess Challenger 1977",
        "cc1x" => "Chess Challenger 1 (modified) 1977",
        "cc3" => "Chess Challenger 3 1977",
        "cc10a" => "Chess Challenger 10 A 1978",
        "cc10" => "Chess Challenger 10 B 1978",
        "cc10c" => "Chess Challenger 10 C 1979",
        "cc7a" => "Chess Challenger 7 1979",
        "vcca" => "Voice Chess Challenger A 1979",
        "vcc" => "Voice Chess Challenger 1979",
        "cc7" => "Chess Challenger 7 1980",
        "avcc" => "Advanced Voice Chess Challenger 1980",
        "fscc8" => "Sensory Chess Challenger 8 1980",
        "vsc" => "Voice Sensory Chess Challenger 1980",
        "sc2a" => "SC 2 1981",
        "sc2" => "SC 2 E 1981",
        "regence" => "La Régence 1982",
        "chessmsta" => "Chess-Master G-5003-500 1984",
        "chessmst" => "Chess-Master 1984",
        "chessmstdm" => "Chess-Master Diamond 1987",
        "lc80e" => "LC 80 Export · SC-80",
        "poly880s" => "Poly-Computer 880 · SC 1",
        "slc1a" => "SLC 1 · SC 1 v2",
        "slc1" => "SLC 1 1989",
        "ch2001" => "Chess 2001 1984",
        "savant" => "Savant 1981",
        "savant2" => "Savant II 1982",
        "robotadv" => "Chess Robot Adversary 1982",
        "avrmax" => "AVR-Max 2009",
        "avrmaxg" => "AVR-Max-Schachzwerg 2009",
        "atm18mcc" => "ATM18 Mini Chess 2009",
        "cc2schach" => "CC2-Schachzwerg 2009",
        "smchess" => "Mini Chess 1981",
        "tschess" => "Travel Sensor Chess 1982",
        "strong" => "Strong Play 1981",
        "csss" => "Classical Super Strong 1982",
        "hmss" => "Hyper Modern Super Strong 1982",
        "fscc6" => "Sensory Chess Challenger 6 1982",
        "cac" => "Challenger Advanced Chess 1982",
        "compan3" => "Companion III 1986",
        "tmate" => "Team-Mate 1988",
        "scpchess" => "Sensor Computachess 1985",
        "scpchessa" => "Sensor Computachess 1981",
        "ch3008" => "Chess 3008 1987",
        "master" => "Master 1983",
        "excal" => "Excalibur 1983",
        "excaltm" => "Excalibur WCCC 1983",
        "boris25" => "Boris 2.5 1980",
        "morphy" => "Morphy 1981",
        "sandy" => "Sandy 1981",
        "steinitz" => "Steinitz 1982",
        "chess" => "Intellect-02 (3 levels) 1986",
        "chess2" => "Intellect-02 (4 levels) 1989",
        "kblitz" => "Kasparov Blitz 1990",
        "kblitza" => "Kasparov Blitz (early) 1990",
        "kblitzx" => "Kasparov Blitz X 1990",
        "kblitzxa" => "Kasparov Blitz X (early) 1990",
        "prisma" => "Kasparov Prisma 1990",
        "gk2000a" => "Kasparov GK 2000 1992",
        "gk2100" => "Kasparov GK 2100 1994",
        "gk2000" => "Kasparov GK 2000 1997",
        "centurion" => "Kasparov Centurion 1998",
        "cougar" => "Kasparov Cougar 1998",
        "tatraina" => "Turbo Advanced Trainer 1992",
        "tatrain" => "Turbo Advanced Trainer 1997",
        "chessac" => "Kasparov Chess Academy 1997",
        "schachak" => "Schachakademie 1997",
        "mm6" => "MM VI 1996",
        "sapphire" => "Sapphire 1994",
        "sapphire2" => "Sapphire II 1997",
        "diamond" => "Diamond 1994",
        "diamond2" => "Diamond II 1997",
        "zircon2" => "Zircon II 1995",
        "emerclp" => "Emerald Classic Plus 1997",
        "obsidian" => "Obsidian 2003",
        "ivanto" => "Ivan the Terrible 1996",
        "ivant" => "Ivan the Terrible 1997",
        "igor" => "Igor 1997",
        "egrandmas" => "Grandmaster 1997",
        "slegend" => "Sphinx Legend 1992",
        "kchala" => "Challenge 1994",
        "kchal" => "Challenge 1996",
        "regency" => "Regency 1996",
        "cpchess2" => "Computachess II 1982",
        "pchess" => "Pocketchess 1986",
        "electrio" => "Electronic Trio 1985",
        "mk12" => "Kasparov Mk 12 1986",
        "pmicrodx" => "Pocket Micro De-Luxe 1984",
        "sdiamond" => "Star Diamond 2003",
        "ssapphire" => "Star Sapphire 2003",
        "sjunior" => "Sphinx Junior 1988",
        "sroyal" => "Sphinx Royal 1988",
        "granada" => "Sphinx Granada 1988",
        "supra" => "Sphinx Supra 1988",
        "osa_maestroa" => "Maestro A1 1986",
        "osa_maestro" => "Maestro D1 1989",
        "osa_maestroa2" => "Maestro A2 1986",
        "osa_maestrob1" => "Maestro B1 1987",
        "osa_maestrob2" => "Maestro B2 1987",
        "osa_maestrob3" => "Maestro B3 1987",
        "osa_maestroc1" => "Maestro C1 1988",
        "osa_maestroc2" => "Maestro C2 1988",
        "osa_maestroc3" => "Maestro C3 1988",
        "osa_maestrod2" => "Maestro D2 1989",
        "osa_maestrodp" => "Maestro D+ 1990",
        "osa_maestrodpp" => "Maestro D++ 1990",
        "osa_analystb" => "Analyst B 1987",
        "osa_analystc1" => "Analyst C1 1988",
        "osa_analystc2" => "Analyst C2 1988",
        "osa_analystc3" => "Analyst C3 1988",
        "osa_analystd1" => "Analyst D1 1989",
        "osa_analyst" => "Analyst D2 1989",
        "osa_analystdp" => "Analyst D+ 1990",
        "osa_analystdpp" => "Analyst D++ 1990",
        "osa_bforce" => "Brute Force 1992",
        "osa_sparc" => "Kasparov SPARC 518 1993",
        "osa_sparc512a" => "Kasparov SPARC 512A 1993",
        "risc2500" => "RISC 2500 1.04 1992",
        "risc2500a" => "RISC 2500 1.03 1992",
        "montreux" => "Montreux 1994",
        "tascr30" => "Tasc R30 King 2.50 1995",
        "tascr30a" => "Tasc R30 King 2.20 1993",
        "tascr30b" => "Tasc R30 King 2.23 1993",
        "tascr30g" => "Tasc R30 Gideon 1993",
        "tascr40" => "Tasc R40 King 2.50 1994",
        "tascr40a" => "Tasc R40 King 2.20 1994",
        "tascr40b" => "Tasc R40 King 2.23 1994",
        "tascr40g" => "Tasc R40 Gideon 1994",
        "mrisc" => "Mephisto RISC 1.2 1992",
        "mrisca" => "Mephisto RISC 1.0 1992",
        "mrisc2" => "Mephisto RISC II 1994",
        _ => "Turochamp 1948",
    }
}

/// What a vintage program is, under its name. Asked of the language's own file (which has every
/// message: the tests see to it), so that the English bundle is not parsed besides.
pub fn vintage_about(lang: Language, set: &str) -> String {
    let id = format!("vintage-about-{set}");
    if lang.has(&id) {
        lang.text(&id)
    } else {
        message!(lang, "vintage-about-turochamp")
    }
}

// A machine's cartridges.
texts! {
    vintage_no_module = "vintage-no-module";
}

/// The cartridge in the machine.
pub fn vintage_module(lang: Language, name: &str) -> String {
    message!(lang, "vintage-module", name = name)
}

// The clock screen.
texts! {
    clock = "clock";
    per_move = "per-move";
    depth = "depth";
    nodes = "nodes";
    /// Under a time a move's tile.
    a_move = "a-move";
    /// Under a depth's and a nodes' tiles.
    depth_unit = "depth-unit";
    nodes_unit = "nodes-unit";
}

/// The clock screen's modes, in [`femtochess_core::preferences::CADENCES`]'s order.
pub fn clock_modes(lang: Language) -> [String; 5] {
    [
        message!(lang, "clock-mode-game"),
        message!(lang, "clock-mode-tournament"),
        message!(lang, "clock-mode-move"),
        message!(lang, "clock-mode-depth"),
        message!(lang, "clock-mode-nodes"),
    ]
}

/// A clock in a line, as its preferences write it ("15+10", "40/90/30+30", "5s"), but for its
/// words: "depth 12", "nodes 5000".
pub fn cadence(lang: Language, cadence: &femtochess_core::clock::Cadence) -> String {
    use femtochess_core::clock::Cadence;
    match *cadence {
        Cadence::Depth(depth) => message!(lang, "cadence-depth", depth = depth),
        Cadence::Nodes(nodes) => message!(lang, "cadence-nodes", nodes = nodes),
        _ => cadence.text(),
    }
}

// The player's own time controls (#219).
texts! {
    /// On the clock screen, the way to set one.
    custom = "custom";
    custom_clock = "custom-clock";
    field_minutes = "field-minutes";
    field_increment = "field-increment";
    field_moves = "field-moves";
    /// The time after a tournament's first moves.
    field_then = "field-then";
    unit_minutes = "unit-minutes";
    unit_seconds = "unit-seconds";
    custom_exactly = "custom-exactly";
    custom_on_average = "custom-on-average";
}

/// What a game's clocks give, in words.
pub fn custom_game(lang: Language, minutes: u32, increment: u32) -> String {
    if increment == 0 {
        return message!(lang, "custom-sudden", minutes = minutes);
    }
    message!(
        lang,
        "custom-game",
        minutes = minutes,
        increment = increment
    )
}

/// And a tournament's.
pub fn custom_tournament(
    lang: Language,
    moves: u32,
    minutes: u32,
    then: u32,
    increment: u32,
) -> String {
    let moves = Arg::Count(moves.into());
    if increment == 0 {
        return message!(
            lang,
            "custom-tournament",
            moves = moves,
            minutes = minutes,
            then = then
        );
    }
    message!(
        lang,
        "custom-tournament-increment",
        moves = moves,
        minutes = minutes,
        then = then,
        increment = increment
    )
}

/// A time a move the opponent never overruns.
pub fn custom_exact(lang: Language, seconds: u32) -> String {
    message!(lang, "custom-exact", seconds = seconds)
}

/// Or keeps to on average.
pub fn custom_average(lang: Language, seconds: u32) -> String {
    message!(lang, "custom-average", seconds = seconds)
}

pub fn custom_depth(lang: Language, depth: u32) -> String {
    message!(lang, "custom-depth", depth = Arg::Count(depth.into()))
}

pub fn custom_nodes(lang: Language, nodes: u32) -> String {
    message!(lang, "custom-nodes", nodes = Arg::Count(nodes.into()))
}

/// The button that keeps it and chooses it: "Use 25+10".
pub fn custom_use(lang: Language, clock: &str) -> String {
    message!(lang, "custom-use", clock = clock)
}

// The vintage machines' picker.
texts! {
    recent = "recent";
    strength = "strength";
    maker = "maker";
    /// The Strength tab: "near 1900 Elo".
    near = "near";
    by_year = "by-year";
    /// The Maker tab's group of the makers of a single program, and of the programs without one.
    other_makers = "other-makers";
    /// At the end of the Maker tab: the brands name groups of machines, no more.
    not_affiliated = "not-affiliated";
    /// The Recent tab before any machine was chosen.
    no_recent = "no-recent";
    /// A program's version the picker offers first: the strongest, then the newest.
    recommended = "recommended";
}

/// The picker's title line: "103 on the card", the programs it offers.
pub fn on_card(lang: Language, programs: usize) -> String {
    message!(lang, "on-card", count = Arg::Count(programs as u64))
}

/// A maker's line: "41 programs · 22 on the card".
pub fn maker_programs(lang: Language, programs: usize, on_card: usize) -> String {
    format!(
        "{} · {}",
        message!(lang, "maker-programs", count = Arg::Count(programs as u64)),
        message!(
            lang,
            "maker-programs-on-card",
            count = Arg::Count(on_card as u64)
        )
    )
}

/// The heading of a maker's programs without their ROM: "Not on the card · 19".
pub fn not_on_card(lang: Language, programs: usize) -> String {
    message!(lang, "not-on-card", count = Arg::Count(programs as u64))
}

// The game.
texts! {
    to_move = "to-move";
    you_play_white = "you-play-white";
    you_play_black = "you-play-black";
    /// The link to the board is lost: in a local game, the clock waits for it.
    board_lost = "board-lost";
    /// The link to the board is lost in an online game: the server's clock runs.
    board_lost_online = "board-lost-online";
    clocks_paused = "clocks-paused";
    undo_my_move = "undo-my-move";
    fix_the_board = "fix-the-board";
    put = "put";
    clear = "clear";
    /// Under the board to fix.
    fix_the_board_hint = "fix-the-board-hint";
}

/// The player's last move: "You played · move 12".
pub fn you_played(lang: Language, move_number: u32) -> String {
    message!(lang, "you-played", move = move_number)
}

/// The opponent's last move: "Maia 1500 played · move 12".
pub fn played(lang: Language, who: &str, move_number: u32) -> String {
    message!(lang, "played", who = who, move = move_number)
}

pub fn plays(lang: Language, who: &str) -> String {
    message!(lang, "plays", who = who)
}

pub fn thinking(lang: Language, who: &str) -> String {
    message!(lang, "thinking", who = who)
}

/// The computer the engine runs on does not answer: the game waits.
pub fn engine_lost(lang: Language, who: &str) -> String {
    message!(lang, "engine-lost", who = who)
}

pub fn note(lang: Language, note: Note) -> String {
    match note {
        Note::NewGame => new_game(lang),
        Note::TakenBack(n) => message!(lang, "note-taken-back", count = Arg::Count(n as u64)),
        Note::OtherMoveAccepted => message!(lang, "note-other-move-accepted"),
        Note::BoardFixed => message!(lang, "note-board-fixed"),
        Note::BoardBack => message!(lang, "note-board-back"),
        Note::GameResumed => message!(lang, "note-game-resumed"),
    }
}

pub fn game_end(lang: Language, end: GameEnd, human: Color) -> String {
    let outcome = match end.winner() {
        None => message!(lang, "outcome-draw"),
        Some(winner) if winner == human => message!(lang, "outcome-you-win"),
        Some(_) => message!(lang, "outcome-you-lose"),
    };
    let reason = match end {
        GameEnd::Checkmate { .. } => message!(lang, "game-end-checkmate"),
        GameEnd::Stalemate => message!(lang, "game-end-stalemate"),
        GameEnd::InsufficientMaterial => message!(lang, "game-end-insufficient-material"),
        GameEnd::Timeout { .. } => message!(lang, "game-end-timeout"),
        GameEnd::Resignation { .. } => message!(lang, "game-end-resignation"),
        GameEnd::Draw => return message!(lang, "game-end-draw"),
        GameEnd::Abandoned { .. } => message!(lang, "game-end-abandoned"),
        GameEnd::Aborted => return message!(lang, "game-end-aborted"),
    };
    format!("{reason} · {outcome}")
}

/// A piece's name: "Knight".
fn piece(lang: Language, role: Role) -> String {
    match role {
        Role::Pawn => message!(lang, "piece-pawn"),
        Role::Knight => message!(lang, "piece-knight"),
        Role::Bishop => message!(lang, "piece-bishop"),
        Role::Rook => message!(lang, "piece-rook"),
        Role::Queen => message!(lang, "piece-queen"),
        Role::King => message!(lang, "piece-king"),
    }
}

/// The move as said aloud: "Knight f6", "d takes e5", "Castles kingside", ", check".
pub fn spoken(lang: Language, before: &Chess, m: Move) -> String {
    let mut text = match m {
        Move::Castle { .. } => match m.castling_side() {
            Some(CastlingSide::KingSide) => message!(lang, "spoken-castles-kingside"),
            _ => message!(lang, "spoken-castles-queenside"),
        },
        _ => {
            let square = m.to().to_string();
            match (m.role(), m.is_capture(), m.from()) {
                (Role::Pawn, true, Some(from)) => {
                    let file = from.file().to_string();
                    message!(lang, "spoken-pawn-takes", file = &file, square = &square)
                }
                (Role::Pawn, false, _) => square,
                (role, true, _) => {
                    let piece = piece(lang, role);
                    message!(lang, "spoken-piece-takes", piece = &piece, square = &square)
                }
                (role, false, _) => {
                    let piece = piece(lang, role);
                    message!(lang, "spoken-piece-moves", piece = &piece, square = &square)
                }
            }
        }
    };
    if let Some(role) = m.promotion() {
        let key = match role {
            Role::Queen => "queen",
            Role::Rook => "rook",
            Role::Bishop => "bishop",
            _ => "knight",
        };
        text.push_str(&message!(lang, "spoken-promotes", piece = key));
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        text.push_str(&message!(lang, "spoken-checkmate"));
    } else if after.is_check() {
        text.push_str(&message!(lang, "spoken-check"));
    }
    text
}

// Position setup.
texts! {
    set_up_position = "set-up-position";
    to_move_label = "to-move-label";
    castling = "castling";
    flip = "flip";
    setup_hint = "setup-hint";
}

/// What is wrong with a position, for the setup screen.
pub fn position_error(
    lang: Language,
    kinds: femtochess_core::shakmaty::PositionErrorKinds,
) -> String {
    use femtochess_core::shakmaty::PositionErrorKinds as K;
    if kinds.contains(K::EMPTY_BOARD) {
        message!(lang, "position-empty-board")
    } else if kinds.contains(K::MISSING_KING) {
        message!(lang, "position-missing-king")
    } else if kinds.contains(K::TOO_MANY_KINGS) {
        message!(lang, "position-too-many-kings")
    } else if kinds.contains(K::PAWNS_ON_BACKRANK) {
        message!(lang, "position-pawns-on-backrank")
    } else if kinds.contains(K::OPPOSITE_CHECK) {
        message!(lang, "position-opposite-check")
    } else if kinds.contains(K::IMPOSSIBLE_CHECK) {
        message!(lang, "position-impossible-check")
    } else if kinds.contains(K::TOO_MUCH_MATERIAL) {
        message!(lang, "position-too-much-material")
    } else {
        message!(lang, "position-illegal")
    }
}

// A phone app on the board.
texts! {
    phone_app = "phone-app";
    /// The app's state, under its title.
    phone_app_connected = "phone-app-connected";
    app_asks = "app-asks";
    phone_hint = "phone-hint";
    phone_lights = "phone-lights";
}

// Gaia watching, and the hint.
texts! {
    hint = "hint";
    analysis = "analysis";
    /// Back to a game against the engine, from a mode where Gaia watches.
    play = "play";
    mode = "mode";
    best_move = "best-move";
    white_to_move = "white-to-move";
    black_to_move = "black-to-move";
    thinking_short = "thinking-short";
    lichess_cloud = "lichess-cloud";
    /// The opening tree's section of the analysis: "Players 1400–1599 · 1 234 games".
    players = "players";
}

/// "Hint: ♘f3".
pub fn hint_move(lang: Language, san: &str) -> String {
    message!(lang, "hint-move", move = san)
}

/// Gaia's search, after its name: "depth 22".
pub fn depth_value(lang: Language, depth: u32) -> String {
    message!(lang, "depth-value", depth = depth)
}

/// "12 345 games".
pub fn games(lang: Language, games: u64) -> String {
    message!(lang, "games", count = Arg::Count(games))
}

/// A share, in percent and rounded: "38%".
pub fn percent(lang: Language, percent: f32) -> String {
    percent_of(lang, f64::from(percent), 0)
}

/// The same, with `places` decimals.
pub fn percent_of(lang: Language, percent: f64, places: usize) -> String {
    message!(lang, "percent", percent = Arg::Decimal(percent, places))
}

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

/// Lichess's name for a clock's speed, from its estimated length (base + 40 increments).
pub fn speed(lang: Language, tc: femtochess_core::clock::TimeControl) -> String {
    match tc.base.as_secs() + 40 * tc.increment.as_secs() {
        0..29 => message!(lang, "speed-ultra-bullet"),
        29..179 => message!(lang, "speed-bullet"),
        179..479 => message!(lang, "speed-blitz"),
        479..1499 => message!(lang, "speed-rapid"),
        _ => message!(lang, "speed-classical"),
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

/// What players of a rating play: "6% of players at 1500 play it" (`percent` as [`percent`]
/// writes it, `rating` a rating or a band).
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
pub fn not_paired(lang: Language, why: &crate::NotPaired) -> String {
    use crate::NotPaired;
    let why = match why {
        NotPaired::Cancelled => message!(lang, "pairing-cancelled"),
        NotPaired::NotInTime => message!(lang, "pairing-not-in-time"),
        NotPaired::Refused => message!(lang, "pairing-refused"),
        NotPaired::NotFound => message!(lang, "pairing-not-found"),
        NotPaired::NotABridge => message!(lang, "pairing-not-a-bridge"),
        NotPaired::OldBridge => message!(lang, "pairing-old-bridge"),
        NotPaired::OldBoard => message!(lang, "pairing-old-board"),
        NotPaired::Failed(why) => why.clone(),
    };
    message!(lang, "not-paired", why = &why)
}

// The settings: FemtoChess Web.
texts! {
    web_enable = "web-enable";
    web_disable = "web-disable";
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

// The date and time (#170).
texts! {
    date_and_time = "date-and-time";
    time_zone = "time-zone";
    time = "time";
    format_label = "format-label";
    clock_at_rest = "clock-at-rest";
    screen_off = "screen-off";
    in_the_top_bar = "in-the-top-bar";
    time_and_date = "time-and-date";
    /// Nothing in the top bar: neither the time nor the date.
    bar_off = "bar-off";
    /// Where the time came from, after it: "14:32 · from the network".
    from_network = "from-network";
    set_by_hand = "set-by-hand";
    not_set = "not-set";
    time_not_set = "time-not-set";
    sets_itself = "sets-itself";
    set_it_by_hand = "set-it-by-hand";
    move_or_touch = "move-or-touch";
    set_the_time = "set-the-time";
    /// Keeps the time set by hand.
    set = "set";
}

/// The time set by hand's fields: hour, minute, day, month, year.
pub fn time_fields(lang: Language) -> [String; 5] {
    [
        message!(lang, "time-field-hour"),
        message!(lang, "time-field-minute"),
        message!(lang, "time-field-day"),
        message!(lang, "time-field-month"),
        message!(lang, "time-field-year"),
    ]
}

const WEEKDAYS: [&str; 7] = [
    "sunday",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
];
const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The day of the week, in full or short: "Wednesday", "Wed".
fn weekday(lang: Language, t: &femtochess_platform::DateTime, short: bool) -> String {
    t.weekday().map_or(String::new(), |d| {
        let day = WEEKDAYS[usize::from(d) % 7];
        lang.text(&if short {
            format!("weekday-short-{day}")
        } else {
            format!("weekday-{day}")
        })
    })
}

fn month(lang: Language, m: u8) -> String {
    lang.text(&format!(
        "month-{}",
        MONTHS[usize::from(m.clamp(1, 12)) - 1]
    ))
}

/// A month, short: "Dec".
pub fn month_short(lang: Language, m: u8) -> String {
    lang.text(&format!(
        "month-short-{}",
        MONTHS[usize::from(m.clamp(1, 12)) - 1]
    ))
}

/// The time: "14:32", or on 12 hours "2:32" and "PM".
pub fn time_of_day(
    lang: Language,
    t: &femtochess_platform::DateTime,
    twelve: bool,
) -> (String, String) {
    if twelve {
        let hour = match t.hour % 12 {
            0 => 12,
            h => h,
        };
        let suffix = if t.hour < 12 {
            message!(lang, "time-am")
        } else {
            message!(lang, "time-pm")
        };
        (format!("{hour}:{:02}", t.minute), suffix)
    } else {
        (format!("{:02}:{:02}", t.hour, t.minute), String::new())
    }
}

/// "Wed 16 Dec".
pub fn short_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-short",
        weekday = &weekday(lang, t, true),
        day = day(t),
        month = &month_short(lang, t.month)
    )
}

/// "Wednesday 16 December".
pub fn long_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-long",
        weekday = &weekday(lang, t, false),
        day = day(t),
        month = &month(lang, t.month)
    )
}

/// "Wednesday 16 December 2026".
pub fn full_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    message!(
        lang,
        "date-full",
        weekday = &weekday(lang, t, false),
        day = day(t),
        month = &month(lang, t.month),
        year = t.year
    )
}

/// The day as a count: a language may write the first apart ("1er", "1º").
fn day(t: &femtochess_platform::DateTime) -> Arg<'static> {
    Arg::Count(t.day.into())
}

/// An offset east of UTC, in seconds: "UTC+1", "UTC+5:30", "UTC−3", "UTC+0".
pub fn utc_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { "−" } else { "+" };
    let minutes = seconds.unsigned_abs() / 60;
    match minutes % 60 {
        0 => format!("UTC{sign}{}", minutes / 60),
        m => format!("UTC{sign}{}:{m:02}", minutes / 60),
    }
}

/// The format's row: "24-hour · as the language".
pub fn time_format(lang: Language, format: femtochess_core::preferences::TimeFormat) -> String {
    use femtochess_core::preferences::TimeFormat;
    match format {
        // Every language so far writes 24 hours (#98).
        TimeFormat::Auto => message!(lang, "time-format-auto"),
        TimeFormat::H24 => message!(lang, "time-format-24"),
        TimeFormat::H12 => message!(lang, "time-format-12"),
    }
}

/// The clock at rest's row: "After 2 min · not in a game", "Never".
pub fn clock_at_rest_after(lang: Language, minutes: Option<u8>) -> String {
    match minutes {
        Some(m) => message!(lang, "clock-at-rest-after", minutes = m),
        None => never(lang),
    }
}

/// A region's tab.
pub fn region(lang: Language, region: femtochess_core::zones::Region) -> String {
    use femtochess_core::zones::Region;
    match region {
        Region::Europe => message!(lang, "region-europe"),
        Region::Americas => message!(lang, "region-americas"),
        Region::Asia => message!(lang, "region-asia"),
        Region::Other => message!(lang, "region-other"),
    }
}

/// A time zone's city, as the language names it: "Paris".
pub fn city(lang: Language, zone: &femtochess_core::zones::Zone) -> String {
    lang.text(&city_id(zone))
}

/// The message of a zone's city: "Europe/Paris" is `city-europe-paris`.
fn city_id(zone: &femtochess_core::zones::Zone) -> String {
    format!("city-{}", zone.name)
        .chars()
        .map(|c| match c {
            '/' | '_' => '-',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// The clock at rest's line: "Board ready · Maia 1500 · 15+10".
pub fn board_ready(
    lang: Language,
    opponent: &str,
    cadence: &femtochess_core::clock::Cadence,
) -> String {
    let cadence = self::cadence(lang, cadence);
    message!(lang, "board-ready", opponent = opponent, cadence = &cadence)
}

/// What the set-up screen says of the link to the e-board.
pub fn link_status(lang: Language, status: &crate::LinkStatus) -> String {
    use crate::LinkStatus;
    match status {
        LinkStatus::Quiet => String::new(),
        LinkStatus::WaitingOnDevice { bluetooth: false } => {
            message!(lang, "link-waiting-on-device")
        }
        LinkStatus::WaitingOnDevice { bluetooth: true } => {
            message!(lang, "link-waiting-on-device-or-bluetooth")
        }
        LinkStatus::WaitingOn(port) => message!(lang, "link-waiting-on", port = port),
        LinkStatus::Connected(name) => message!(lang, "link-connected", name = name),
        LinkStatus::Lost(why) => {
            use femtochess_core::reader::Lost;
            match why {
                Lost::Unplugged => message!(lang, "link-unplugged"),
                Lost::Unanswered(_) => message!(lang, "link-unanswered"),
                Lost::NotSupported(_) => message!(lang, "link-not-supported"),
                Lost::NoLink => part_absent(lang, femtochess_platform::Part::Eboard),
                Lost::Failed(why) => message!(lang, "link-lost", why = why),
            }
        }
    }
}

// Settings › Updates (#58).
texts! {
    /// The settings' row, and its page's title.
    updates = "updates";
    /// The row: the card's new files downloaded, to use from the next start.
    updates_ready_files = "updates-ready-files";
    updates_text_not_checked = "updates-text-not-checked";
    updates_text_checking = "updates-text-checking";
    updates_text_ready = "updates-text-ready";
    updates_ready_files_headline = "updates-ready-files-headline";
    updates_text_ready_files = "updates-text-ready-files";
    updates_text_installing = "updates-text-installing";
    /// The board's own screen while it writes the new firmware: not to be switched off.
    updates_text_writing = "updates-text-writing";
    updates_check_now = "updates-check-now";
    updates_restart_to_install = "updates-restart-to-install";
    updates_restart_to_use = "updates-restart-to-use";
    /// The line of the card's files a release withdraws.
    updates_withdrawn = "updates-withdrawn";
    /// In place of the buttons, during a game.
    updates_after_the_game = "updates-after-the-game";
}

/// The row: the firmware's version, never checked: "0.1.0 · not checked".
pub fn updates_not_checked(lang: Language, version: &str) -> String {
    message!(lang, "updates-not-checked", version = version)
}

pub fn updates_checking(lang: Language, version: &str) -> String {
    message!(lang, "updates-checking", version = version)
}

pub fn updates_up_to_date(lang: Language, version: &str) -> String {
    message!(lang, "updates-up-to-date", version = version)
}

/// A newer release: "0.2.0 available" (the row, Home's Settings tile).
pub fn updates_available(lang: Language, release: &str) -> String {
    message!(lang, "updates-available", release = release)
}

/// "Downloading 45 %": `percent` as [`percent`] writes it.
pub fn updates_downloading(lang: Language, percent: &str) -> String {
    message!(lang, "updates-downloading", percent = percent)
}

/// The row: the release's firmware downloaded, to install.
pub fn updates_ready(lang: Language, release: &str) -> String {
    message!(lang, "updates-ready", release = release)
}

pub fn updates_failed(lang: Language, version: &str) -> String {
    message!(lang, "updates-failed", version = version)
}

/// Home's news of a release found.
pub fn updates_notice(lang: Language, release: &str) -> String {
    message!(lang, "updates-notice", release = release)
}

/// Home's news after an update: "Updated to FemtoChess 0.2.0".
pub fn updates_updated(lang: Language, version: &str) -> String {
    message!(lang, "updates-updated", version = version)
}

/// The page's headline: the firmware that runs.
pub fn updates_firmware(lang: Language, version: &str) -> String {
    message!(lang, "updates-firmware", version = version)
}

/// The page's headline: a release that changes something.
pub fn updates_release(lang: Language, release: &str) -> String {
    message!(lang, "updates-release", release = release)
}

pub fn updates_text_up_to_date(lang: Language, release: &str) -> String {
    message!(lang, "updates-text-up-to-date", release = release)
}

/// Under a release's headline: the firmware that runs, and that nothing changes before the
/// restart.
pub fn updates_text_available(lang: Language, version: &str) -> String {
    message!(lang, "updates-text-available", version = version)
}

/// A release that only offers items.
pub fn updates_text_offered(lang: Language, release: &str) -> String {
    message!(lang, "updates-text-offered", release = release)
}

pub fn updates_downloading_release(lang: Language, release: &str) -> String {
    message!(lang, "updates-downloading-release", release = release)
}

/// "3.1 MB of 14.2 MB".
pub fn updates_progress(lang: Language, done: &str, total: &str) -> String {
    message!(lang, "updates-progress", done = done, total = total)
}

pub fn updates_ready_headline(lang: Language, release: &str) -> String {
    message!(lang, "updates-ready-headline", release = release)
}

pub fn updates_installing(lang: Language, release: &str) -> String {
    message!(lang, "updates-installing", release = release)
}

/// A release's firmware, on its line: "Firmware 0.2.0".
pub fn updates_firmware_row(lang: Language, version: &str) -> String {
    message!(lang, "updates-firmware-row", version = version)
}

/// An item's files to download, when they are several: "3 files".
pub fn updates_files(lang: Language, count: usize) -> String {
    message!(lang, "updates-files", count = count)
}

/// The card's files a release withdraws: "2 files go from the card".
pub fn updates_removed(lang: Language, count: usize) -> String {
    message!(lang, "updates-removed", count = count)
}

/// The button: "Download 14.2 MB".
pub fn updates_download(lang: Language, size: &str) -> String {
    message!(lang, "updates-download", size = size)
}

/// A size in megabytes, with `places` decimals: "13.9 MB".
pub fn megabytes(lang: Language, megabytes: f64, places: usize) -> String {
    message!(lang, "megabytes", size = Arg::Decimal(megabytes, places))
}

/// The releases' server answered with an error.
pub fn update_failed_server(lang: Language, status: u16) -> String {
    message!(lang, "update-failed-server", status = i64::from(status))
}

/// Too little room on the card: the sizes needed and free, as [`megabytes`] writes them.
pub fn update_failed_space(lang: Language, needed: &str, free: &str) -> String {
    message!(lang, "update-failed-space", needed = needed, free = free)
}

/// A file not the one the release names: its name.
pub fn update_failed_file(lang: Language, file: &str) -> String {
    message!(lang, "update-failed-file", file = file)
}

// What the board asks on its squares, as notices.
texts! {
    /// A level asked of Gaia on the board.
    full_strength = "full-strength";
    switching_off = "switching-off";
    restarting = "restarting";
}

/// A book chosen on the board.
pub fn book_chosen(lang: Language, name: &str, maia: bool) -> String {
    if maia {
        message!(lang, "book-chosen-not-for-maia", name = name)
    } else {
        message!(lang, "book-chosen", name = name)
    }
}

/// Maia's level chosen on the board: "Maia plays at 1500 Elo".
pub fn maia_level_chosen(lang: Language, elo: u32) -> String {
    message!(lang, "maia-level-chosen", elo = elo)
}

/// An engine chosen on the board.
pub fn engine_chosen(lang: Language, name: &str) -> String {
    message!(lang, "engine-chosen", name = name)
}

/// A mode chosen.
pub fn mode_chosen(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    message!(lang, "mode-chosen", mode = &mode)
}

/// The message key of a part of the device.
fn part_key(part: femtochess_platform::Part) -> &'static str {
    use femtochess_platform::Part;
    match part {
        Part::Eboard => "eboard",
        Part::Card => "card",
        Part::Ble => "ble",
        Part::Wifi => "wifi",
        Part::AudioOut => "audio-out",
        Part::Microphone => "microphone",
    }
}

/// Why what needs a part is greyed: the device has none.
pub fn part_absent(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-absent-{}", part_key(part)))
}

/// Why what needs a part is greyed: the device has it, but it did not start.
pub fn part_failed(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-failed-{}", part_key(part)))
}

/// Why a tile of Home is greyed, short enough for it: the device has no such part.
pub fn part_absent_short(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-absent-short-{}", part_key(part)))
}

/// The same, the part did not start.
pub fn part_failed_short(lang: Language, part: femtochess_platform::Part) -> String {
    lang.text(&format!("part-failed-short-{}", part_key(part)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::clock::TimeControl;
    use femtochess_core::commands::Mode;
    use femtochess_core::preferences::{TimeFormat, VINTAGE, VintageSpeed};
    use femtochess_core::zones::{Region, ZONES};
    use femtochess_platform::{DateTime, Part};

    const EN: Language = Language::En;

    /// The texts whose message is found by a key: each finds its own (a missing one would fail
    /// in debug builds, or fall back to English, or to Turochamp's for a program).
    #[test]
    fn every_text_found_by_a_key_has_its_message() {
        for set in VINTAGE {
            assert!(EN.has(&format!("vintage-about-{set}")), "{set}");
        }
        for zone in &ZONES {
            assert_eq!(city(EN, zone), zone.city, "{}", zone.name);
        }
        for part in Part::ALL {
            for text in [
                part_absent(EN, part),
                part_failed(EN, part),
                part_absent_short(EN, part),
                part_failed_short(EN, part),
            ] {
                assert!(!text.is_empty() && !text.starts_with("part-"), "{part:?}");
            }
        }
        for mode in [
            Mode::Normal,
            Mode::PgnReplay,
            Mode::Analysis,
            Mode::Kibitz,
            Mode::Observe,
            Mode::Ponder,
            Mode::Training,
            Mode::Remote,
            Mode::Brain,
        ] {
            assert!(!mode_name(EN, mode).starts_with("mode-"));
        }
        for r in Region::ALL {
            assert!(!region(EN, r).starts_with("region-"));
        }
        for failure in [
            femtochess_update::Failure::Offline,
            femtochess_update::Failure::Signature,
            femtochess_update::Failure::Manifest,
            femtochess_update::Failure::Later,
            femtochess_update::Failure::Cut,
            femtochess_update::Failure::Card,
            femtochess_update::Failure::Install,
            femtochess_update::Failure::Server(503),
            femtochess_update::Failure::Space { needed: 1, free: 0 },
            femtochess_update::Failure::File("a".into()),
        ] {
            assert!(EN.has(failure.id()), "{failure:?}");
        }
        for speed in [VintageSpeed::Live, VintageSpeed::Real, VintageSpeed::Fast] {
            assert!(!vintage_speed(EN, speed).is_empty());
        }
        for format in [TimeFormat::Auto, TimeFormat::H24, TimeFormat::H12] {
            assert_ne!(
                time_format(EN, format).starts_with("24-hour"),
                (format == TimeFormat::H12)
            );
        }
        let speeds: Vec<String> = [0, 1, 3, 10, 30]
            .map(|minutes| speed(EN, TimeControl::fischer(minutes, 0)))
            .into();
        assert_eq!(
            speeds,
            ["UltraBullet", "Bullet", "Blitz", "Rapid", "Classical"]
        );
        assert_eq!(
            clock_modes(EN),
            ["Game", "Tourn.", "Move", "Depth", "Nodes"]
        );
        assert_eq!(time_fields(EN), ["Hour", "Min", "Day", "Month", "Year"]);
        let months: Vec<String> = (1..=12).map(|m| month_short(EN, m)).collect();
        assert_eq!(
            months.join(" "),
            "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec"
        );
        // 2026-12-13 to 19: Sunday to Saturday.
        let week: Vec<String> = (13..=19)
            .map(|day| {
                let t = DateTime {
                    year: 2026,
                    month: 12,
                    day,
                    hour: 14,
                    minute: 32,
                    second: 0,
                };
                long_date(EN, &t)
            })
            .collect();
        assert_eq!(week[0], "Sunday 13 December");
        assert_eq!(week[6], "Saturday 19 December");
    }

    #[test]
    fn whole_sentences_keep_their_english() {
        let t = DateTime {
            year: 2026,
            month: 12,
            day: 16,
            hour: 14,
            minute: 32,
            second: 0,
        };
        assert_eq!(short_date(EN, &t), "Wed 16 Dec");
        // The first day of a month, as French and Italian write it.
        let first = DateTime { day: 1, ..t };
        assert_eq!(long_date(Language::Fr, &first), "mardi 1er décembre");
        assert_eq!(long_date(Language::It, &first), "Martedì 1º dicembre");
        assert_eq!(long_date(Language::Fr, &t), "mercredi 16 décembre");
        assert_eq!(
            full_date(Language::De, &first),
            "Dienstag, 1. Dezember 2026"
        );
        assert_eq!(full_date(EN, &t), "Wednesday 16 December 2026");
        assert_eq!(
            time_of_day(EN, &t, true),
            ("2:32".to_string(), "PM".to_string())
        );
        assert_eq!(
            interrupted_detail(EN, 12, Color::Black),
            "Move 12 · you play Black"
        );
        assert_eq!(note(EN, Note::TakenBack(1)), "One move taken back");
        assert_eq!(note(EN, Note::TakenBack(3)), "3 moves taken back");
        assert_eq!(
            vintage_level(EN, 3, femtochess_core::preferences::Pace::Move(20)),
            "Level 3 · 20 s a move"
        );
        assert_eq!(
            vintage_pace(EN, femtochess_core::preferences::Pace::Moves(40, 120)),
            "40 moves in 2 h"
        );
        assert_eq!(maker_programs(EN, 1, 0), "1 program · none on the card");
        assert_eq!(maker_programs(EN, 41, 22), "41 programs · 22 on the card");
        assert_eq!(games(EN, 12_345), "12\u{a0}345 games");
        assert_eq!(games(EN, 1), "1 game");
        assert_eq!(
            vintage_pace(EN, femtochess_core::preferences::Pace::Moves(1, 30)),
            "1 move in 30 min"
        );
        assert_eq!(percent(EN, 37.5), "38%");
        assert_eq!(
            kept_unused(EN, "Study PC", &part_absent(EN, Part::Wifi)),
            "Study PC · No Wi-Fi on this device"
        );
        assert_eq!(
            link_status(EN, &crate::LinkStatus::WaitingOnDevice { bluetooth: true }),
            "Waiting for the board on the USB-A port or over Bluetooth…"
        );
        assert_eq!(
            cadence(EN, &femtochess_core::clock::Cadence::Depth(12)),
            "depth 12"
        );
    }

    /// The engine's move said in words.
    #[test]
    fn moves_said_in_words() {
        use femtochess_core::shakmaty::fen::Fen;
        use femtochess_core::shakmaty::uci::UciMove;
        use femtochess_core::shakmaty::{CastlingMode, Chess};
        let said = |fen: &str, uci: &str| {
            let position: Chess = fen
                .parse::<Fen>()
                .expect("FEN")
                .into_position(CastlingMode::Standard)
                .expect("legal");
            let m = uci
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(&position)
                .expect("legal");
            spoken(EN, &position, m)
        };
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(said(start, "g1f3"), "Knight f3");
        assert_eq!(said(start, "e2e4"), "e4");
        assert_eq!(
            said("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1", "b7b8r"),
            "b8, promotes to rook, check"
        );
        assert_eq!(
            said("r3k3/8/8/8/8/8/8/4K2R w K - 0 1", "e1g1"),
            "Castles kingside"
        );
        assert_eq!(
            said("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5"),
            "e takes d5"
        );
    }
}
