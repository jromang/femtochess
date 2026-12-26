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
pub use femtochess_i18n::{Arg, Language};

/// Texts without variables: a function of the language for each, named as its message.
macro_rules! texts {
    ($($(#[$doc:meta])* $name:ident = $id:literal;)*) => {
        $(
            $(#[$doc])*
            pub fn $name(lang: Language) -> String {
                lang.text($id)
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
    lang.format(
        "setting-chosen",
        &[("name", name.into()), ("value", value.into())],
    )
}

/// "Level 3": a vintage program's level on its own, Lichess AI's.
pub fn level(lang: Language, level: u8) -> String {
    lang.format("level", &[("level", level.into())])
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
    lang.format(
        "repertoire-known",
        &[
            ("known", Arg::Count(known.into())),
            ("count", Arg::Count(all.into())),
        ],
    )
}

/// The next line starts at this move, from another reply of the opponent.
pub fn opening_back_reply(lang: Language, number: u32) -> String {
    lang.format("opening-back-reply", &[("number", number.into())])
}

/// Or where the player has another move.
pub fn opening_back_move(lang: Language, number: u32) -> String {
    lang.format("opening-back-move", &[("number", number.into())])
}

/// "2 missed": the moves of a line that took help or a mistake.
pub fn opening_missed(lang: Language, count: usize) -> String {
    lang.format("opening-missed", &[("count", Arg::Count(count as u64))])
}

/// "Rated 1556": a puzzle.
pub fn puzzle_rated(lang: Language, rating: u32) -> String {
    lang.format("puzzle-rated", &[("rating", rating.into())])
}

/// "5 in a row".
pub fn puzzle_streak(lang: Language, count: u32) -> String {
    lang.format("puzzle-streak", &[("count", Arg::Count(count.into()))])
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
    lang.format(
        "game-date",
        &[
            ("day", Arg::Count(day.into())),
            ("month", Arg::Text(&month)),
            ("year", year.into()),
        ],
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
    lang.format("takes-white", &[("who", opponent.into())])
}

/// The opponent takes Black, the player White.
pub fn takes_black(lang: Language, opponent: &str) -> String {
    lang.format("takes-black", &[("who", opponent.into())])
}

/// In the saved game, where the sides changed.
pub fn sides_switched(lang: Language, player: Color) -> String {
    lang.text(match player {
        Color::White => "sides-switched-white",
        Color::Black => "sides-switched-black",
    })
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
    lang.format(
        "interrupted-detail",
        &[("move", move_number.into()), ("side", side.into())],
    )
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
    lang.format("you-rated", &[("elo", elo.into())])
}

/// A vintage program's level: "Level 3 · 20 s a move".
pub fn vintage_level(lang: Language, n: u8, pace: femtochess_core::preferences::Pace) -> String {
    let pace = vintage_pace(lang, pace);
    lang.format(
        "vintage-level",
        &[("level", n.into()), ("pace", pace.as_str().into())],
    )
}

/// How long a vintage program's level thinks: "30 s a move", "40 moves in 2 h".
pub fn vintage_pace(lang: Language, pace: femtochess_core::preferences::Pace) -> String {
    use femtochess_core::preferences::Pace;
    match pace {
        Pace::Depth(depth) => lang.format("cadence-depth", &[("depth", depth.into())]),
        Pace::Move(s) if s < 60 || s % 60 != 0 => {
            lang.format("vintage-pace-seconds-a-move", &[("seconds", s.into())])
        }
        Pace::Move(s) => lang.format(
            "vintage-pace-minutes-a-move",
            &[("minutes", (s / 60).into())],
        ),
        Pace::Game(m) => lang.format("vintage-pace-minutes-a-game", &[("minutes", m.into())]),
        Pace::Moves(moves, minutes) if minutes % 60 == 0 => lang.format(
            "vintage-pace-moves-in-hours",
            &[
                ("moves", Arg::Count(moves.into())),
                ("hours", (minutes / 60).into()),
            ],
        ),
        Pace::Moves(moves, minutes) => lang.format(
            "vintage-pace-moves-in-minutes",
            &[
                ("moves", Arg::Count(moves.into())),
                ("minutes", minutes.into()),
            ],
        ),
    }
}

/// The vintage opponent's programs, by their name in the preferences: what the New game screen
/// and the picker show, never translated.
pub fn vintage_name(set: &str) -> &'static str {
    let program = femtochess_core::vintage::program(set);
    program.map_or("Turochamp 1948", |program| program.name)
}

/// What a vintage program is, under its name. Asked of the language's own file (which has every
/// message: the tests see to it), so that the English bundle is not parsed besides.
pub fn vintage_about(lang: Language, set: &str) -> String {
    let id = format!("vintage-about-{set}");
    if lang.has(&id) {
        lang.text(&id)
    } else {
        lang.text("vintage-about-turochamp")
    }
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
        "clock-mode-game",
        "clock-mode-tournament",
        "clock-mode-move",
        "clock-mode-depth",
        "clock-mode-nodes",
    ]
    .map(|id| lang.text(id))
}

/// A clock in a line, as its preferences write it ("15+10", "40/90/30+30", "5s"), but for its
/// words: "depth 12", "nodes 5000".
pub fn cadence(lang: Language, cadence: &femtochess_core::clock::Cadence) -> String {
    use femtochess_core::clock::Cadence;
    match *cadence {
        Cadence::Depth(depth) => lang.format("cadence-depth", &[("depth", depth.into())]),
        Cadence::Nodes(nodes) => lang.format("cadence-nodes", &[("nodes", nodes.into())]),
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
        return lang.format("custom-sudden", &[("minutes", minutes.into())]);
    }
    lang.format(
        "custom-game",
        &[("minutes", minutes.into()), ("increment", increment.into())],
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
    let id = if increment == 0 {
        "custom-tournament"
    } else {
        "custom-tournament-increment"
    };
    lang.format(
        id,
        &[
            ("moves", Arg::Count(moves.into())),
            ("minutes", minutes.into()),
            ("then", then.into()),
            ("increment", increment.into()),
        ],
    )
}

/// A time a move the opponent never overruns.
pub fn custom_exact(lang: Language, seconds: u32) -> String {
    lang.format("custom-exact", &[("seconds", seconds.into())])
}

/// Or keeps to on average.
pub fn custom_average(lang: Language, seconds: u32) -> String {
    lang.format("custom-average", &[("seconds", seconds.into())])
}

pub fn custom_depth(lang: Language, depth: u32) -> String {
    lang.format("custom-depth", &[("depth", Arg::Count(depth.into()))])
}

pub fn custom_nodes(lang: Language, nodes: u32) -> String {
    lang.format("custom-nodes", &[("nodes", Arg::Count(nodes.into()))])
}

/// The button that keeps it and chooses it: "Use 25+10".
pub fn custom_use(lang: Language, clock: &str) -> String {
    lang.format("custom-use", &[("clock", clock.into())])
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
    lang.format("on-card", &[("count", Arg::Count(programs as u64))])
}

/// A maker's line: "41 programs · 22 on the card".
pub fn maker_programs(lang: Language, programs: usize, on_card: usize) -> String {
    format!(
        "{} · {}",
        lang.format("maker-programs", &[("count", Arg::Count(programs as u64))]),
        lang.format(
            "maker-programs-on-card",
            &[("count", Arg::Count(on_card as u64))]
        )
    )
}

/// The heading of a maker's programs without their ROM: "Not on the card · 19".
pub fn not_on_card(lang: Language, programs: usize) -> String {
    lang.format("not-on-card", &[("count", Arg::Count(programs as u64))])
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
    lang.format("you-played", &[("move", move_number.into())])
}

/// The opponent's last move: "Maia 1500 played · move 12".
pub fn played(lang: Language, who: &str, move_number: u32) -> String {
    lang.format(
        "played",
        &[("who", who.into()), ("move", move_number.into())],
    )
}

pub fn plays(lang: Language, who: &str) -> String {
    lang.format("plays", &[("who", who.into())])
}

pub fn thinking(lang: Language, who: &str) -> String {
    lang.format("thinking", &[("who", who.into())])
}

/// The computer the engine runs on does not answer: the game waits.
pub fn engine_lost(lang: Language, who: &str) -> String {
    lang.format("engine-lost", &[("who", who.into())])
}

pub fn note(lang: Language, note: Note) -> String {
    match note {
        Note::NewGame => new_game(lang),
        Note::TakenBack(n) => lang.format("note-taken-back", &[("count", Arg::Count(n as u64))]),
        Note::OtherMoveAccepted => lang.text("note-other-move-accepted"),
        Note::BoardFixed => lang.text("note-board-fixed"),
        Note::BoardBack => lang.text("note-board-back"),
        Note::GameResumed => lang.text("note-game-resumed"),
    }
}

pub fn game_end(lang: Language, end: GameEnd, human: Color) -> String {
    let outcome = match end.winner() {
        None => "outcome-draw",
        Some(winner) if winner == human => "outcome-you-win",
        Some(_) => "outcome-you-lose",
    };
    let reason = match end {
        GameEnd::Checkmate { .. } => "game-end-checkmate",
        GameEnd::Stalemate => "game-end-stalemate",
        GameEnd::InsufficientMaterial => "game-end-insufficient-material",
        GameEnd::Timeout { .. } => "game-end-timeout",
        GameEnd::Resignation { .. } => "game-end-resignation",
        GameEnd::Draw => return lang.text("game-end-draw"),
        GameEnd::Abandoned { .. } => "game-end-abandoned",
        GameEnd::Aborted => return lang.text("game-end-aborted"),
    };
    format!("{} · {}", lang.text(reason), lang.text(outcome))
}

/// A piece's name: "Knight".
fn piece(lang: Language, role: Role) -> String {
    lang.text(match role {
        Role::Pawn => "piece-pawn",
        Role::Knight => "piece-knight",
        Role::Bishop => "piece-bishop",
        Role::Rook => "piece-rook",
        Role::Queen => "piece-queen",
        Role::King => "piece-king",
    })
}

/// The move as said aloud: "Knight f6", "d takes e5", "Castles kingside", ", check".
pub fn spoken(lang: Language, before: &Chess, m: Move) -> String {
    let mut text = match m {
        Move::Castle { .. } => match m.castling_side() {
            Some(CastlingSide::KingSide) => lang.text("spoken-castles-kingside"),
            _ => lang.text("spoken-castles-queenside"),
        },
        _ => {
            let to = m.to().to_string();
            let square = ("square", Arg::Text(&to));
            match (m.role(), m.is_capture(), m.from()) {
                (Role::Pawn, true, Some(from)) => {
                    let file = from.file().to_string();
                    lang.format(
                        "spoken-pawn-takes",
                        &[("file", file.as_str().into()), square],
                    )
                }
                (Role::Pawn, false, _) => to.clone(),
                (role, capture, _) => {
                    let piece = piece(lang, role);
                    let id = if capture {
                        "spoken-piece-takes"
                    } else {
                        "spoken-piece-moves"
                    };
                    lang.format(id, &[("piece", piece.as_str().into()), square])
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
        text.push_str(&lang.format("spoken-promotes", &[("piece", key.into())]));
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        text.push_str(&lang.text("spoken-checkmate"));
    } else if after.is_check() {
        text.push_str(&lang.text("spoken-check"));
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
    let id = if kinds.contains(K::EMPTY_BOARD) {
        "position-empty-board"
    } else if kinds.contains(K::MISSING_KING) {
        "position-missing-king"
    } else if kinds.contains(K::TOO_MANY_KINGS) {
        "position-too-many-kings"
    } else if kinds.contains(K::PAWNS_ON_BACKRANK) {
        "position-pawns-on-backrank"
    } else if kinds.contains(K::OPPOSITE_CHECK) {
        "position-opposite-check"
    } else if kinds.contains(K::IMPOSSIBLE_CHECK) {
        "position-impossible-check"
    } else if kinds.contains(K::TOO_MUCH_MATERIAL) {
        "position-too-much-material"
    } else {
        "position-illegal"
    };
    lang.text(id)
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
    lang.format("hint-move", &[("move", san.into())])
}

/// Gaia's search, after its name: "depth 22".
pub fn depth_value(lang: Language, depth: u32) -> String {
    lang.format("depth-value", &[("depth", depth.into())])
}

/// "12 345 games".
pub fn games(lang: Language, games: u64) -> String {
    lang.format("games", &[("count", Arg::Count(games))])
}

/// A share, in percent and rounded: "38%".
pub fn percent(lang: Language, percent: f32) -> String {
    lang.format(
        "percent",
        &[("percent", Arg::Decimal(f64::from(percent), 0))],
    )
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
    lang.format("signed-in-as", &[("user", user.into())])
}

/// "Lichess AI level 3".
pub fn ai_name(lang: Language, level: u8) -> String {
    lang.format("lichess-ai-level", &[("level", level.into())])
}

/// The AI on the game screens, where room is short: "AI level 3".
pub fn ai_short(lang: Language, level: u8) -> String {
    lang.format("ai-level", &[("level", level.into())])
}

/// Lichess's name for a clock's speed, from its estimated length (base + 40 increments).
pub fn speed(lang: Language, tc: femtochess_core::clock::TimeControl) -> String {
    lang.text(match tc.base.as_secs() + 40 * tc.increment.as_secs() {
        0..29 => "speed-ultra-bullet",
        29..179 => "speed-bullet",
        179..479 => "speed-blitz",
        479..1499 => "speed-rapid",
        _ => "speed-classical",
    })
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
    lang.format("your-clock", &[("clock", clock.into())])
}

/// Why Lichess failed: signing in, a request.
pub fn failure(lang: Language, why: &crate::Failure) -> String {
    why.text(lang)
}

/// The board's sign-in page, for a computer: "PC: 192.168.1.20:8645/K7QX2M".
pub fn or_open(lang: Language, address: &str) -> String {
    let short = address.trim_start_matches("http://").trim_end_matches('/');
    lang.format("or-open", &[("address", short.into())])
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
    lang.format(
        "rating-lichess",
        &[("pool", pool.into()), ("elo", elo.into())],
    )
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
    lang.format("rating-from-lichess", &[("pool", pool.into())])
}

/// "9 games · still settling".
pub fn rating_settling(lang: Language, games: u32) -> String {
    lang.format("rating-settling", &[("games", games.into())])
}

pub fn rating_games(lang: Language, games: u32) -> String {
    lang.format("rating-games", &[("games", games.into())])
}

/// Under a rating set by hand: what the games say.
pub fn rating_beside(lang: Language, elo: &str) -> String {
    lang.format("rating-beside", &[("elo", elo.into())])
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
    lang.format("not-counted", &[("why", why.into())])
}

/// A choice kept that the device cannot use now: "Study PC · No Wi-Fi on this device".
pub fn kept_unused(lang: Language, choice: &str, why: &str) -> String {
    lang.format(
        "kept-unused",
        &[("choice", choice.into()), ("why", why.into())],
    )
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
    lang.text(match mode {
        Mode::Normal => "mode-normal",
        Mode::PgnReplay => "mode-pgn-replay",
        Mode::Analysis => "mode-analysis",
        Mode::Kibitz => "mode-kibitz",
        Mode::Observe => "mode-observe",
        Mode::Ponder => "mode-ponder",
        Mode::Training => "mode-training",
        Mode::Remote => "mode-remote",
        Mode::Brain => "mode-brain",
    })
}

/// A mode that does not exist yet.
pub fn mode_unavailable(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    lang.format("mode-unavailable", &[("mode", mode.as_str().into())])
}

/// A mode that needs Gaia, without its network on the card.
pub fn needs_gaia(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    lang.format("mode-needs-gaia", &[("mode", mode.as_str().into())])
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
    lang.text(match level {
        TutorLevel::Off => "tutor-level-off",
        TutorLevel::Mistakes => "tutor-level-mistakes",
        TutorLevel::Players => "tutor-level-players",
    })
}

/// What a level does, under its name on the tutor's page.
pub fn tutor_about(lang: Language, level: femtochess_core::preferences::TutorLevel) -> String {
    use femtochess_core::preferences::TutorLevel;
    lang.text(match level {
        TutorLevel::Off => "tutor-about-off",
        TutorLevel::Mistakes => "tutor-about-mistakes",
        TutorLevel::Players => "tutor-about-players",
    })
}

/// A bad mark's name: "Blunder", "Mistake", "Dubious move"; the good ones have none.
pub fn tutor_mark(lang: Language, mark: crate::tutor::Mark) -> String {
    use crate::tutor::Mark;
    match mark {
        Mark::Blunder => lang.text("tutor-blunder"),
        Mark::Mistake => lang.text("tutor-mistake"),
        Mark::Dubious => lang.text("tutor-dubious"),
        Mark::Brilliant | Mark::Good | Mark::Interesting => String::new(),
    }
}

/// Why a move is bad: "loses a piece".
pub fn tutor_reason(lang: Language, reason: crate::tutor::Reason) -> String {
    use crate::tutor::Reason;
    lang.text(match reason {
        Reason::AllowsMate => "tutor-allows-mate",
        Reason::MissesMate => "tutor-misses-mate",
        Reason::LosesQueen => "tutor-loses-queen",
        Reason::LosesRook => "tutor-loses-rook",
        Reason::LosesExchange => "tutor-loses-exchange",
        Reason::LosesPiece => "tutor-loses-piece",
        Reason::LosesPawn => "tutor-loses-pawn",
        Reason::LosesAdvantage => "tutor-loses-advantage",
        Reason::BetterMove => "tutor-better-move",
    })
}

/// The opponent's answer to fear: "Threat …♞xe5".
pub fn tutor_threat(lang: Language, m: &str) -> String {
    lang.format("tutor-threat", &[("move", m.into())])
}

/// The better move: "Better ♗b5".
pub fn tutor_better(lang: Language, m: &str) -> String {
    lang.format("tutor-better", &[("move", m.into())])
}

/// What players of a rating play: "6% of players at 1500 play it" (`percent` as [`percent`]
/// writes it, `rating` a rating or a band).
pub fn tutor_players(lang: Language, percent: &str, rating: &str) -> String {
    lang.format(
        "tutor-players-share",
        &[("percent", percent.into()), ("rating", rating.into())],
    )
}

/// The better move in the saved game's comments: "Better: Bb5 (+0.4)".
pub fn tutor_pgn_better(lang: Language, m: &str, eval: &str) -> String {
    lang.format(
        "tutor-pgn-better",
        &[("move", m.into()), ("eval", eval.into())],
    )
}

/// What the tutor lacks, after its level on the settings' row: "no verdict against Maia".
pub fn tutor_row_missing(lang: Language, why: Option<crate::tutor::Missing>) -> String {
    use crate::tutor::Missing;
    lang.text(match why {
        Some(Missing::Gaia) => "tutor-row-no-gaia",
        Some(Missing::Room) => "tutor-row-no-room",
        None => "tutor-row-tree-only",
    })
}

/// The same, once in a game's news.
pub fn tutor_missing_notice(lang: Language, why: Option<crate::tutor::Missing>) -> String {
    use crate::tutor::Missing;
    lang.text(match why {
        Some(Missing::Gaia) => "tutor-notice-no-gaia",
        Some(Missing::Room) => "tutor-notice-no-room",
        None => "tutor-notice-tree-only",
    })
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
    lang.format("pairing-code", &[("code", code.as_str().into())])
}

/// Under the code: "Accept it on Study PC", then [`tap_to_cancel`] on a line of its own.
pub fn accept_on(lang: Language, computer: &str) -> String {
    lang.format("accept-on", &[("computer", computer.into())])
}

/// Why a pairing failed: "Not paired: refused on the computer".
pub fn not_paired(lang: Language, why: &crate::NotPaired) -> String {
    use crate::NotPaired;
    let why = match why {
        NotPaired::Cancelled => lang.text("pairing-cancelled"),
        NotPaired::NotInTime => lang.text("pairing-not-in-time"),
        NotPaired::Refused => lang.text("pairing-refused"),
        NotPaired::NotFound => lang.text("pairing-not-found"),
        NotPaired::NotABridge => lang.text("pairing-not-a-bridge"),
        NotPaired::OldBridge => lang.text("pairing-old-bridge"),
        NotPaired::OldBoard => lang.text("pairing-old-board"),
        NotPaired::Failed(why) => why.clone(),
    };
    lang.format("not-paired", &[("why", why.as_str().into())])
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
    lang.format("wifi-failed", &[("ssid", ssid.into()), ("why", why.into())])
}

pub fn connecting_to(lang: Language, ssid: &str) -> String {
    lang.format("connecting-to", &[("ssid", ssid.into())])
}

pub fn could_not_join(lang: Language, ssid: &str, why: &str) -> String {
    lang.format(
        "could-not-join",
        &[("ssid", ssid.into()), ("why", why.into())],
    )
}

/// The board's own network, under the QR code.
pub fn own_network(lang: Language, network: &str, password: &str) -> String {
    lang.format(
        "own-network",
        &[("network", network.into()), ("password", password.into())],
    )
}

/// For a phone whose page did not open by itself.
pub fn page_address(lang: Language, address: &str) -> String {
    lang.format("page-address", &[("address", address.into())])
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
        "time-field-hour",
        "time-field-minute",
        "time-field-day",
        "time-field-month",
        "time-field-year",
    ]
    .map(|id| lang.text(id))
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
    let kind = if short { "weekday-short" } else { "weekday" };
    t.weekday().map_or(String::new(), |d| {
        lang.text(&format!("{kind}-{}", WEEKDAYS[usize::from(d) % 7]))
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
        let suffix = if t.hour < 12 { "time-am" } else { "time-pm" };
        (format!("{hour}:{:02}", t.minute), lang.text(suffix))
    } else {
        (format!("{:02}:{:02}", t.hour, t.minute), String::new())
    }
}

/// A date's variables: the day of the week, the day, the month.
fn date(
    lang: Language,
    id: &str,
    t: &femtochess_platform::DateTime,
    short: bool,
    year: bool,
) -> String {
    let weekday = weekday(lang, t, short);
    let month = if short {
        month_short(lang, t.month)
    } else {
        month(lang, t.month)
    };
    // The day as a count: a language may write the first apart ("1er", "1º").
    let mut args = vec![
        ("weekday", Arg::Text(&weekday)),
        ("day", Arg::Count(t.day.into())),
        ("month", Arg::Text(&month)),
    ];
    if year {
        args.push(("year", t.year.into()));
    }
    lang.format(id, &args)
}

/// "Wed 16 Dec".
pub fn short_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    date(lang, "date-short", t, true, false)
}

/// "Wednesday 16 December".
pub fn long_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    date(lang, "date-long", t, false, false)
}

/// "Wednesday 16 December 2026".
pub fn full_date(lang: Language, t: &femtochess_platform::DateTime) -> String {
    date(lang, "date-full", t, false, true)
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
    lang.text(match format {
        // Every language so far writes 24 hours (#98).
        TimeFormat::Auto => "time-format-auto",
        TimeFormat::H24 => "time-format-24",
        TimeFormat::H12 => "time-format-12",
    })
}

/// The clock at rest's row: "After 2 min · not in a game", "Never".
pub fn clock_at_rest_after(lang: Language, minutes: Option<u8>) -> String {
    match minutes {
        Some(m) => lang.format("clock-at-rest-after", &[("minutes", m.into())]),
        None => never(lang),
    }
}

/// A region's tab.
pub fn region(lang: Language, region: femtochess_core::zones::Region) -> String {
    use femtochess_core::zones::Region;
    lang.text(match region {
        Region::Europe => "region-europe",
        Region::Americas => "region-americas",
        Region::Asia => "region-asia",
        Region::Other => "region-other",
    })
}

/// A time zone's city, as the language names it: "Paris".
pub fn city(lang: Language, zone: &femtochess_core::zones::Zone) -> String {
    let id: String = format!("city-{}", zone.name)
        .chars()
        .map(|c| match c {
            '/' | '_' => '-',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    lang.text(&id)
}

/// The clock at rest's line: "Board ready · Maia 1500 · 15+10".
pub fn board_ready(
    lang: Language,
    opponent: &str,
    cadence: &femtochess_core::clock::Cadence,
) -> String {
    let cadence = self::cadence(lang, cadence);
    lang.format(
        "board-ready",
        &[
            ("opponent", opponent.into()),
            ("cadence", cadence.as_str().into()),
        ],
    )
}

/// What the set-up screen says of the link to the e-board.
pub fn link_status(lang: Language, status: &crate::LinkStatus) -> String {
    use crate::LinkStatus;
    match status {
        LinkStatus::Quiet => String::new(),
        LinkStatus::WaitingOnDevice { bluetooth: false } => lang.text("link-waiting-on-device"),
        LinkStatus::WaitingOnDevice { bluetooth: true } => {
            lang.text("link-waiting-on-device-or-bluetooth")
        }
        LinkStatus::WaitingOn(port) => lang.format("link-waiting-on", &[("port", port.into())]),
        LinkStatus::Connected(name) => lang.format("link-connected", &[("name", name.into())]),
        LinkStatus::Lost(why) => {
            use femtochess_core::reader::Lost;
            match why {
                Lost::Unplugged => lang.text("link-unplugged"),
                Lost::Unanswered(_) => lang.text("link-unanswered"),
                Lost::NotSupported(_) => lang.text("link-not-supported"),
                Lost::NoLink => part_absent(lang, femtochess_platform::Part::Eboard),
                Lost::Failed(why) => lang.format("link-lost", &[("why", why.into())]),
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

/// A message about the firmware's version or a release's: `id` with `$name`.
fn with_version(lang: Language, id: &str, name: &str, version: &str) -> String {
    lang.format(id, &[(name, version.into())])
}

/// The row: the firmware's version, never checked: "0.1.0 · not checked".
pub fn updates_not_checked(lang: Language, version: &str) -> String {
    with_version(lang, "updates-not-checked", "version", version)
}

pub fn updates_checking(lang: Language, version: &str) -> String {
    with_version(lang, "updates-checking", "version", version)
}

pub fn updates_up_to_date(lang: Language, version: &str) -> String {
    with_version(lang, "updates-up-to-date", "version", version)
}

/// A newer release: "0.2.0 available" (the row, Home's Settings tile).
pub fn updates_available(lang: Language, release: &str) -> String {
    with_version(lang, "updates-available", "release", release)
}

/// "Downloading 45 %": `percent` as [`percent`] writes it.
pub fn updates_downloading(lang: Language, percent: &str) -> String {
    lang.format("updates-downloading", &[("percent", percent.into())])
}

/// The row: the release's firmware downloaded, to install.
pub fn updates_ready(lang: Language, release: &str) -> String {
    with_version(lang, "updates-ready", "release", release)
}

pub fn updates_failed(lang: Language, version: &str) -> String {
    with_version(lang, "updates-failed", "version", version)
}

/// Home's news of a release found.
pub fn updates_notice(lang: Language, release: &str) -> String {
    with_version(lang, "updates-notice", "release", release)
}

/// Home's news after an update: "Updated to FemtoChess 0.2.0".
pub fn updates_updated(lang: Language, version: &str) -> String {
    with_version(lang, "updates-updated", "version", version)
}

/// The notice on Home: `copies` are the names of the damaged files kept.
pub fn files_damaged(lang: Language, copies: &str) -> String {
    lang.format("files-damaged", &[("files", copies.into())])
}

/// The page's headline: the firmware that runs.
pub fn updates_firmware(lang: Language, version: &str) -> String {
    with_version(lang, "updates-firmware", "version", version)
}

/// The page's headline: a release that changes something.
pub fn updates_release(lang: Language, release: &str) -> String {
    with_version(lang, "updates-release", "release", release)
}

pub fn updates_text_up_to_date(lang: Language, release: &str) -> String {
    with_version(lang, "updates-text-up-to-date", "release", release)
}

/// Under a release's headline: the firmware that runs, and that nothing changes before the
/// restart.
pub fn updates_text_available(lang: Language, version: &str) -> String {
    with_version(lang, "updates-text-available", "version", version)
}

/// A release that only offers items.
pub fn updates_text_offered(lang: Language, release: &str) -> String {
    with_version(lang, "updates-text-offered", "release", release)
}

pub fn updates_downloading_release(lang: Language, release: &str) -> String {
    with_version(lang, "updates-downloading-release", "release", release)
}

/// "3.1 MB of 14.2 MB".
pub fn updates_progress(lang: Language, done: &str, total: &str) -> String {
    lang.format(
        "updates-progress",
        &[("done", done.into()), ("total", total.into())],
    )
}

pub fn updates_ready_headline(lang: Language, release: &str) -> String {
    with_version(lang, "updates-ready-headline", "release", release)
}

pub fn updates_installing(lang: Language, release: &str) -> String {
    with_version(lang, "updates-installing", "release", release)
}

/// A release's firmware, on its line: "Firmware 0.2.0".
pub fn updates_firmware_row(lang: Language, version: &str) -> String {
    with_version(lang, "updates-firmware-row", "version", version)
}

/// An item's files to download, when they are several: "3 files".
pub fn updates_files(lang: Language, count: usize) -> String {
    lang.format("updates-files", &[("count", count.into())])
}

/// The card's files a release withdraws: "2 files go from the card".
pub fn updates_removed(lang: Language, count: usize) -> String {
    lang.format("updates-removed", &[("count", count.into())])
}

/// The button: "Download 14.2 MB".
pub fn updates_download(lang: Language, size: &str) -> String {
    lang.format("updates-download", &[("size", size.into())])
}

/// A size in megabytes, with `places` decimals: "13.9 MB".
pub fn megabytes(lang: Language, megabytes: f64, places: usize) -> String {
    lang.format("megabytes", &[("size", Arg::Decimal(megabytes, places))])
}

/// The releases' server answered with an error.
pub fn update_failed_server(lang: Language, status: u16) -> String {
    lang.format(
        "update-failed-server",
        &[("status", i64::from(status).into())],
    )
}

/// Too little room on the card: the sizes needed and free, as [`megabytes`] writes them.
pub fn update_failed_space(lang: Language, needed: &str, free: &str) -> String {
    lang.format(
        "update-failed-space",
        &[("needed", needed.into()), ("free", free.into())],
    )
}

/// A file not the one the release names: its name.
pub fn update_failed_file(lang: Language, file: &str) -> String {
    lang.format("update-failed-file", &[("file", file.into())])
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
    let id = if maia {
        "book-chosen-not-for-maia"
    } else {
        "book-chosen"
    };
    lang.format(id, &[("name", name.into())])
}

/// Maia's level chosen on the board: "Maia plays at 1500 Elo".
pub fn maia_level_chosen(lang: Language, elo: u32) -> String {
    lang.format("maia-level-chosen", &[("elo", elo.into())])
}

/// An engine chosen on the board.
pub fn engine_chosen(lang: Language, name: &str) -> String {
    lang.format("engine-chosen", &[("name", name.into())])
}

/// A mode chosen.
pub fn mode_chosen(lang: Language, mode: femtochess_core::commands::Mode) -> String {
    let mode = mode_name(lang, mode);
    lang.format("mode-chosen", &[("mode", mode.as_str().into())])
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
