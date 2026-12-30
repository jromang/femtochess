//! The player's choices, kept in `config/settings.toml` on the SD card (`preferences/file.rs`).

pub(crate) mod file;

use std::collections::BTreeMap;
use std::time::Duration;

use crate::books::BookPlay;
use crate::clock::{Cadence, TimeControl};
use crate::commands::Mode;
use crate::vintage::{self, PROGRAMS};

/// Where the file lives on the card.
pub const PATH: &str = "config/settings.toml";
pub const ELO_MIN: u32 = 600;
pub const ELO_MAX: u32 = 2600;
/// How far from the player's rating Maia's level may follow it.
pub const FARTHEST: i32 = 200;

/// The opening book used by default, as in PicoChess: `h-varied.bin` from PicoChess's books
/// (release v4.2.0, `books.tar.gz`), whose first move is any of six with the same weight.
pub const DEFAULT_BOOK: &str = "h-varied.bin";

const fn game(minutes: u64, increment: u64) -> Cadence {
    Cadence::Game(TimeControl::fischer(minutes, increment))
}

/// The time controls offered, by mode, as PicoChess's menu offers them (`dgt/menu.py`).
pub const CADENCES: [&[Cadence]; 5] = [
    // A game: sudden death, then Fischer.
    &[
        game(1, 0),
        game(3, 0),
        game(5, 0),
        game(10, 0),
        game(15, 0),
        game(30, 0),
        game(60, 0),
        game(90, 0),
        game(1, 1),
        game(3, 2),
        game(5, 3),
        game(10, 5),
        game(15, 10),
        game(30, 15),
        game(60, 20),
        game(90, 30),
    ],
    // Moves in a time, then more time.
    &[
        Cadence::tournament(10, 10, 5, 0),
        Cadence::tournament(20, 15, 15, 0),
        Cadence::tournament(30, 40, 15, 0),
        Cadence::tournament(40, 120, 90, 0),
        Cadence::tournament(40, 60, 30, 15),
        Cadence::tournament(40, 60, 30, 30),
        Cadence::tournament(40, 90, 30, 30),
        Cadence::tournament(40, 90, 60, 15),
        Cadence::tournament(40, 90, 60, 30),
    ],
    &[
        Cadence::MoveTime(Duration::from_secs(1)),
        Cadence::MoveTime(Duration::from_secs(3)),
        Cadence::MoveTime(Duration::from_secs(5)),
        Cadence::MoveTime(Duration::from_secs(10)),
        Cadence::MoveTime(Duration::from_secs(15)),
        Cadence::MoveTime(Duration::from_secs(30)),
        Cadence::MoveTime(Duration::from_secs(60)),
        Cadence::MoveTime(Duration::from_secs(90)),
    ],
    &[
        Cadence::Depth(1),
        Cadence::Depth(2),
        Cadence::Depth(3),
        Cadence::Depth(4),
        Cadence::Depth(10),
        Cadence::Depth(15),
        Cadence::Depth(20),
        Cadence::Depth(25),
    ],
    &[
        Cadence::Nodes(1),
        Cadence::Nodes(5),
        Cadence::Nodes(10),
        Cadence::Nodes(25),
        Cadence::Nodes(50),
        Cadence::Nodes(100),
        Cadence::Nodes(250),
        Cadence::Nodes(500),
    ],
];

/// Who to play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Opponent {
    /// Maia: plays like a human of the chosen Elo.
    #[default]
    HumanLike,
    /// A strong engine (Gaia, later).
    Strong,
    /// A historical program (later).
    Vintage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorChoice {
    #[default]
    White,
    Black,
    Random,
}

/// Whose moves the voice says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Speak {
    /// The engine's or the online opponent's, as they are to be played on the board.
    #[default]
    Opponent,
    /// The player's too.
    Both,
}

/// When the microphones listen to what the player says (#104).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VoiceCommands {
    Off,
    /// At each touch of the microphone's button.
    #[default]
    Touch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum SoundLevel {
    Off,
    #[default]
    Essential,
    All,
}

/// How a vintage machine's time goes with the wall clock's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VintageSpeed {
    /// In real time, and switched on during the player's turn too, as the original: it thinks
    /// on the player's time (the machines with a permanent brain), its clock counts it.
    #[default]
    Live,
    /// Its thinking in real time, the machine switched off during the player's turn.
    Real,
    /// As fast as the board allows: "30 s a move" answers at once, as strong.
    Fast,
}

impl VintageSpeed {
    /// Its name in the file.
    pub fn name(self) -> &'static str {
        match self {
            VintageSpeed::Live => "live",
            VintageSpeed::Real => "real",
            VintageSpeed::Fast => "fast",
        }
    }

    /// The vintage engines' `RealTime` option.
    pub fn option(self) -> &'static str {
        match self {
            VintageSpeed::Live => "live",
            VintageSpeed::Real => "real",
            VintageSpeed::Fast => "off",
        }
    }

    /// The next one, as the settings' row turns them.
    #[must_use]
    pub fn next(self) -> VintageSpeed {
        match self {
            VintageSpeed::Live => VintageSpeed::Real,
            VintageSpeed::Real => VintageSpeed::Fast,
            VintageSpeed::Fast => VintageSpeed::Live,
        }
    }
}

/// The tutor's coaching level (#90), PicoChess's watcher and coach in fewer choices. Each level
/// does what the one before does; any but `Off` writes its marks and comments in the saved game,
/// which never interrupts anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TutorLevel {
    /// Off, as PicoChess's tutor is by default: no engine works for it.
    #[default]
    Off,
    /// The player's mistakes: a `?` or `??` stops the game on the tutor's screen (Take back or
    /// Keep it), said with the voice; a `?!` is only said and shown in the game's news.
    Mistakes,
    /// And after each of the player's moves, in the game's news, how many players of their
    /// rating play it.
    Players,
}

impl TutorLevel {
    /// Every level, in the order of its page.
    pub const ALL: [TutorLevel; 3] = [TutorLevel::Off, TutorLevel::Mistakes, TutorLevel::Players];

    /// Its name in the file.
    pub fn name(self) -> &'static str {
        match self {
            TutorLevel::Off => "off",
            TutorLevel::Mistakes => "mistakes",
            TutorLevel::Players => "players",
        }
    }
}

/// The colour scheme for all browsers paired with this device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WebTheme {
    #[default]
    Green,
    Slate,
    Walnut,
}

impl WebTheme {
    pub const ALL: [Self; 3] = [Self::Green, Self::Slate, Self::Walnut];

    pub fn key(self) -> &'static str {
        match self {
            Self::Green => "green",
            Self::Slate => "slate",
            Self::Walnut => "walnut",
        }
    }
}

/// How the time is written: 24-hour or 12-hour, by default as the language writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TimeFormat {
    /// As the language: 24-hour for every language so far (#98).
    #[default]
    Auto,
    H24,
    H12,
}

impl TimeFormat {
    /// Its name in the file.
    pub fn name(self) -> &'static str {
        match self {
            TimeFormat::Auto => "auto",
            TimeFormat::H24 => "24",
            TimeFormat::H12 => "12",
        }
    }

    /// The next one, as the settings' row turns them.
    #[must_use]
    pub fn next(self) -> TimeFormat {
        match self {
            TimeFormat::Auto => TimeFormat::H24,
            TimeFormat::H24 => TimeFormat::H12,
            TimeFormat::H12 => TimeFormat::Auto,
        }
    }

    /// Whether the time is written on 12 hours (with AM and PM), in `language`.
    pub fn twelve_hour(self, language: &str) -> bool {
        match self {
            TimeFormat::H12 => true,
            TimeFormat::H24 => false,
            // Every language so far writes 24 hours.
            TimeFormat::Auto => {
                let _ = language;
                false
            }
        }
    }
}

/// The clock at rest's delays the settings' row offers, in minutes; then never.
pub const CLOCK_AT_REST: [u8; 3] = [1, 2, 5];
const BATTERY_IDLE_MINUTES: [u8; 3] = [15, 30, 60];

/// The player's choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub opponent: Opponent,
    /// The historical program the vintage opponent is: one of [`VINTAGE`].
    pub vintage: String,
    /// Its level: 1 is the first of [`vintage_levels`].
    pub vintage_level: u8,
    /// Optional cartridge archive, "none", or "auto" for the historical HG defaults.
    pub vintage_module: String,
    /// Its machine's time against the wall clock's.
    pub vintage_speed: VintageSpeed,
    /// The vintage programs chosen last, the latest first: at most [`VINTAGE_RECENT`].
    pub vintage_recent: Vec<String>,
    /// The vintage programs starred in the picker, in the order they were.
    pub vintage_favourites: Vec<String>,
    pub elo: u32,
    pub color: ColorChoice,
    /// Maia's level follows the player's rating, this much over it or under; none when it is
    /// as set.
    pub maia_follows: Option<i32>,
    /// The player's own time controls, one a mode ([`Cadence::mode`]).
    pub custom_times: [Option<Cadence>; 5],
    /// The time control of games against the engine.
    pub cadence: Cadence,
    pub sound: SoundLevel,
    /// The voice that says the moves: a voice pack on the card ("nl-dirkjan"), or none. A
    /// language and a gender ("en-m": English, a man's), as voices were named once, stands for
    /// the card's first such pack, whose name the device then keeps.
    pub voice: Option<String>,
    pub speak: Speak,
    pub voice_commands: VoiceCommands,
    /// The screens' language: "en", "fr", "de", "nl", "es" or "it" (another is read as English).
    pub language: String,
    pub web_theme: WebTheme,
    /// Opening book for the engines other than Maia (which plays its own openings): a file of
    /// `books/engine/` on the card, or none.
    pub book: Option<String>,
    /// Only books with non-default choices need an entry.
    pub book_play: BTreeMap<String, BookPlay>,
    /// Maia takes a human's time over its moves, from the clock (else it answers at once).
    pub human_time: bool,
    /// Lichess games count for the ratings (casual by default).
    pub online_rated: bool,
    /// The Lichess AI's level, 1 to 8.
    pub ai_level: u8,
    /// Against the engine (brain: Gaia thinks on the player's time too), or Gaia watching
    /// (analysis, kibitz, observe, ponder).
    pub mode: Mode,
    /// The player's own rating, set by hand; none: their Lichess rating, else by
    /// their games.
    pub player_elo: Option<u32>,
    /// The tutor's coaching level.
    pub tutor: TutorLevel,
    /// The computer of the network whose engine plays and analyses in Gaia's place: its
    /// bridge's id and its name; none, the board's own.
    pub computer: Option<(String, String)>,
    /// The time zone of the time shown and of the games' dates: an IANA name ("Europe/Paris"),
    /// kept as read; one the device does not offer shows the default zone's time.
    pub time_zone: String,
    /// The minutes without a touch or a piece moved, out of a game, before the clock at rest
    /// shows; none: never.
    pub clock_at_rest: Option<u8>,
    /// Minutes of inactivity before turning off the backlight, or none to leave it on.
    pub screen_off: Option<u8>,
    /// Minutes idle on battery before shutdown. None keeps the idle clock running.
    pub battery_idle: Option<u8>,
    pub steady_led_in_game: bool,
    /// The time and the date in the top bar.
    pub time_in_bar: bool,
    pub time_format: TimeFormat,
}

/// The quick pairings offered on Lichess: rapid and classical, which the Board API allows.
pub const ONLINE_TIMES: [TimeControl; 5] = [
    TimeControl::fischer(10, 0),
    TimeControl::fischer(10, 5),
    TimeControl::fischer(15, 10),
    TimeControl::fischer(30, 0),
    TimeControl::fischer(30, 20),
];

/// The historical programs of the vintage opponent, by name in the settings: those the firmware
/// holds, then the machines whose ROMs the user puts on the card, by their MAME set. In the order
/// of [`PROGRAMS`].
pub const VINTAGE: [&str; PROGRAMS.len()] = {
    let mut sets = [""; PROGRAMS.len()];
    let mut i = 0;
    while i < sets.len() {
        sets[i] = PROGRAMS[i].set;
        i += 1;
    }
    sets
};

/// How long a vintage program's level thinks, on the original machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// Fixed search depth in plies.
    Depth(u32),
    /// Seconds a move.
    Move(u32),
    /// A whole game in these minutes.
    Game(u32),
    /// These moves in these minutes.
    Moves(u32, u32),
}

impl Pace {
    /// The clocks of a game at this pace, as the original machine keeps them: a time for the
    /// game, a number of moves in a time (the next period as long, for the rest of the game),
    /// or a time a move that each move starts from and that never flags.
    pub fn cadence(self) -> Cadence {
        let minutes = |m: u32| Duration::from_secs(u64::from(m) * 60);
        match self {
            Pace::Move(seconds) => Cadence::MoveTime(Duration::from_secs(u64::from(seconds))),
            Pace::Depth(depth) => Cadence::Depth(depth),
            Pace::Game(m) => Cadence::Game(TimeControl {
                base: minutes(m),
                increment: Duration::ZERO,
            }),
            Pace::Moves(moves, m) => Cadence::Tournament {
                moves,
                base: minutes(m),
                then: minutes(m),
                increment: Duration::ZERO,
            },
        }
    }
}

/// A level of a vintage program: the engine's `Level` option, and its pace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VintageLevel {
    pub option: &'static str,
    pub pace: Pace,
}

/// A vintage program's levels, as its menu offers them, quickest first; none for Turochamp.
pub fn vintage_levels(program: &str) -> &'static [VintageLevel] {
    vintage::program(program).map_or(&[], |program| program.levels)
}

/// The level a vintage program starts at (1 is its first): MicroChess as loaded, its strongest;
/// the machines at a few seconds a move.
pub fn default_vintage_level(program: &str) -> u8 {
    vintage::program(program).map_or(1, |program| program.first_level)
}

/// The Lichess AI's levels.
pub const AI_LEVELS: std::ops::RangeInclusive<u8> = 1..=8;

/// How many of the vintage programs chosen last the picker keeps.
pub const VINTAGE_RECENT: usize = 6;

impl Default for Preferences {
    fn default() -> Preferences {
        Preferences {
            opponent: Opponent::HumanLike,
            vintage: VINTAGE[0].to_string(),
            vintage_level: 1,
            vintage_module: "auto".into(),
            vintage_speed: VintageSpeed::Live,
            maia_follows: None,
            custom_times: [None; 5],
            vintage_recent: Vec::new(),
            vintage_favourites: Vec::new(),
            elo: 1500,
            color: ColorChoice::White,
            cadence: game(15, 10),
            sound: SoundLevel::Essential,
            voice: Some("en-m".to_string()),
            speak: Speak::Opponent,
            voice_commands: VoiceCommands::Touch,
            language: "en".to_string(),
            web_theme: WebTheme::default(),
            book: Some(DEFAULT_BOOK.to_string()),
            book_play: BTreeMap::new(),
            human_time: true,
            online_rated: false,
            ai_level: 3,
            mode: Mode::Normal,
            player_elo: None,
            tutor: TutorLevel::Off,
            computer: None,
            time_zone: crate::zones::DEFAULT.to_string(),
            clock_at_rest: Some(2),
            screen_off: Some(10),
            battery_idle: None,
            steady_led_in_game: false,
            time_in_bar: true,
            time_format: TimeFormat::Auto,
        }
    }
}

impl Preferences {
    pub fn play_from_book(&self) -> BookPlay {
        self.book
            .as_ref()
            .and_then(|file| self.book_play.get(file))
            .copied()
            .unwrap_or_default()
    }

    pub fn configure_book(&mut self, play: BookPlay) {
        if let Some(file) = &self.book {
            if play.is_default() {
                self.book_play.remove(file);
            } else {
                self.book_play.insert(file.clone(), play);
            }
        }
    }

    /// The clocks of the game these preferences start: a vintage program's those of its level,
    /// as on the original machine; otherwise the chosen cadence.
    pub fn game_cadence(&self) -> Cadence {
        let levels = vintage_levels(&self.vintage);
        match (self.opponent, levels.is_empty()) {
            (Opponent::Vintage, false) => {
                let n = usize::from(self.vintage_level.clamp(1, levels.len() as u8)) - 1;
                levels[n].pace.cadence()
            }
            _ => self.cadence,
        }
    }

    /// The clock at rest's next delay, as the settings' row turns them: 1, 2, 5 minutes, never.
    pub fn next_clock_at_rest(&mut self) {
        self.clock_at_rest = match self.clock_at_rest {
            None => Some(CLOCK_AT_REST[0]),
            Some(minutes) => CLOCK_AT_REST.iter().copied().find(|&m| m > minutes),
        };
    }

    /// The screen-off row cycles through the delays in minutes, then never.
    pub fn next_screen_off(&mut self) {
        let current = self.screen_off.unwrap_or_default();
        self.screen_off = [1, 2, 5, 10, 15, 30, 60].into_iter().find(|&m| m > current);
    }

    pub fn next_battery_idle(&mut self) {
        self.battery_idle = BATTERY_IDLE_MINUTES
            .into_iter()
            .find(|&delay| self.battery_idle.is_none_or(|current| delay > current));
    }

    /// The vintage program `name` was chosen: first of the recent ones.
    pub fn chose_vintage(&mut self, name: &str) {
        self.vintage_recent.retain(|n| n != name);
        self.vintage_recent.insert(0, name.to_string());
        self.vintage_recent.truncate(VINTAGE_RECENT);
    }

    /// Stars the vintage program `name`, or takes its star away.
    pub fn toggle_favourite(&mut self, name: &str) {
        match self.vintage_favourites.iter().position(|n| n == name) {
            Some(at) => {
                self.vintage_favourites.remove(at);
            }
            None => self.vintage_favourites.push(name.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_vintage_programs_chosen_last_and_the_stars() {
        let mut prefs = Preferences::default();
        for name in [
            "mm4", "rebel5", "mm5", "supercon", "amsterd", "roma16", "dallas16",
        ] {
            prefs.chose_vintage(name);
        }
        assert_eq!(
            prefs.vintage_recent,
            ["dallas16", "roma16", "amsterd", "supercon", "mm5", "rebel5"]
        );
        prefs.chose_vintage("mm5");
        assert_eq!(
            prefs.vintage_recent,
            ["mm5", "dallas16", "roma16", "amsterd", "supercon", "rebel5"]
        );
        prefs.toggle_favourite("mm4");
        prefs.toggle_favourite("rebel5");
        assert_eq!(prefs.vintage_favourites, ["mm4", "rebel5"]);
        prefs.toggle_favourite("mm4");
        assert_eq!(prefs.vintage_favourites, ["rebel5"]);
    }

    /// The settings' rows turn the clock at rest's delays and the time's formats in turn.
    #[test]
    fn turns_the_clock_at_rest_and_the_format() {
        let mut prefs = Preferences::default();
        let mut seen = Vec::new();
        for _ in 0..4 {
            prefs.next_clock_at_rest();
            seen.push(prefs.clock_at_rest);
        }
        assert_eq!(seen, [Some(5), None, Some(1), Some(2)]);
        prefs.clock_at_rest = Some(10);
        prefs.next_clock_at_rest();
        assert_eq!(prefs.clock_at_rest, None);
        let formats = [TimeFormat::H24, TimeFormat::H12, TimeFormat::Auto];
        let mut format = TimeFormat::Auto;
        for next in formats {
            format = format.next();
            assert_eq!(format, next);
        }
        assert!(!TimeFormat::Auto.twelve_hour("en"));
        assert!(TimeFormat::H12.twelve_hour("en"));
    }
}
