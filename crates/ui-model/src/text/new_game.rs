//! The texts of the New game screen, of its clocks and of the vintage machines' picker.

use super::{Arg, Language, message};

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

/// The Play card's line: the opponent and the clock of the next game, "Maia 1500 · 15+10".
pub fn next_game(
    lang: Language,
    opponent: &str,
    cadence: &femtochess_core::clock::Cadence,
) -> String {
    format!("{opponent} · {}", self::cadence(lang, cadence))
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
    odds_label = "odds-label";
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
pub fn custom_odds(lang: Language, odds: femtochess_core::clock::TimeOdds) -> String {
    let white = Arg::Count(odds.white_minutes);
    let black = Arg::Count(odds.black_minutes);
    let increment = Arg::Count(odds.increment_seconds);
    if let Some(period) = odds.period {
        return message!(
            lang,
            "custom-odds-stage",
            white = white,
            black = black,
            increment = increment,
            moves = Arg::Count(period.moves.into()),
            extra = Arg::Count(period.then.as_secs() / 60)
        );
    }
    message!(
        lang,
        "custom-odds",
        white = white,
        black = black,
        increment = increment
    )
}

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
    maker_labels(lang)(programs, on_card)
}

/// Most makers have no ROM on a new card. Translate that count once per view.
pub(crate) fn maker_labels(lang: Language) -> impl Fn(usize, usize) -> String {
    let empty = std::cell::OnceCell::new();
    let available =
        move |n: usize| message!(lang, "maker-programs-on-card", count = Arg::Count(n as u64));
    move |programs, on_card| {
        let total = message!(lang, "maker-programs", count = Arg::Count(programs as u64));
        let count;
        let installed = if on_card == 0 {
            empty.get_or_init(|| available(0))
        } else {
            count = available(on_card);
            &count
        };
        [total.as_str(), " · ", installed].concat()
    }
}

/// The heading of a maker's programs without their ROM: "Not on the card · 19".
pub fn not_on_card(lang: Language, programs: usize) -> String {
    message!(lang, "not-on-card", count = Arg::Count(programs as u64))
}
