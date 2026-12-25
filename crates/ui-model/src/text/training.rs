//! The texts of what is trained and gone through on the board: the recorded games, the puzzles, the
//! openings.

use super::{Arg, Language, message, month_short};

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
pub(super) fn theme_id(theme: &str) -> String {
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
