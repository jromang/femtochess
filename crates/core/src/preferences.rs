//! The player's choices, kept in `config/settings.toml` on the SD card.
//!
//! The file is read leniently: a wrong or missing value keeps its default and is reported, the
//! other values still apply, so that a hand edit never loses every setting.

use std::time::Duration;

use crate::clock::{Cadence, TimeControl};
use crate::commands::Mode;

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
    /// The screens' language: "en", "fr", "de", "nl", "es" or "it" (another is read as English).
    pub language: String,
    /// Opening book for the engines other than Maia (which plays its own openings): a file of
    /// `books/engine/` on the card, or none.
    pub book: Option<String>,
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

/// The historical programs of the vintage opponent, by name in the settings: Turing and
/// Champernowne's Turochamp (1948), Peter Jennings's MicroChess (1976), then the machines whose
/// ROMs the user puts on the card, by their MAME set: Ed Schröder's Rebel 5.0, MM IV and MM V,
/// David Kittinger's Super Constellation, the Spracklens' Par Excellence, Richard Lang's
/// Amsterdam, Dallas and Roma.
pub const VINTAGE: [&str; 494] = [
    "turochamp",
    "microchess",
    "chmate",
    "cmpchess",
    "ccmk1",
    "cmpchess2",
    "borisa",
    "boris",
    "borisdpl",
    "cncchess",
    "sc2a",
    "sc2",
    "regence",
    "chessmsta",
    "chessmst",
    "chessmstdm",
    "slc1",
    "sargon25",
    "prodigy",
    "gms30",
    "sargon35",
    "gms40",
    "arbv2",
    "mephisto",
    "mephistoa",
    "mephisto1x",
    "mephisto2",
    "mephisto2a",
    "mephisto2b",
    "mephistoe2o",
    "mephistoe2",
    "mephistoe2a",
    "mephistoj",
    "mephisto3",
    "mephisto3a",
    "mephisto3b",
    "mephisto3c",
    "mephisto3d",
    "mm1",
    "mm1a",
    "mmirage",
    "mondial",
    "bup",
    "bupa",
    "bupb",
    "bupp",
    "mm2",
    "mm2a",
    "mm2b",
    "mm2c",
    "mm2d",
    "mm2e",
    "mm2f",
    "mm2nona",
    "smondial",
    "smondialab",
    "smondialb",
    "rebel5",
    "rebel5a",
    "rebel5b",
    "mm4",
    "mm4a",
    "mm4b",
    "mm4tk",
    "montec",
    "monteca",
    "mondial2",
    "mega4",
    "mega4a",
    "europa",
    "smondial2",
    "academy",
    "academyg",
    "academyga",
    "academygb",
    "academyd",
    "academytt",
    "mm4rebel",
    "montec4",
    "polgara",
    "polgar",
    "polgar10",
    "polgar101",
    "montec4le",
    "mm5",
    "mm5a",
    "milano",
    "milanoa",
    "modena",
    "modenaa",
    "modenab",
    "nshort",
    "bup25",
    "ssensor4",
    "nmicro",
    "nmicro2",
    "savant",
    "savant2",
    "robotadv",
    "const",
    "const36",
    "const36a",
    "constq",
    "supercon",
    "constjr",
    "cexpert",
    "cfortea",
    "cfortea1",
    "cforteb",
    "cforteb1",
    "nvip",
    "nprimo",
    "accord",
    "supremo",
    "nsvipc",
    "nsvipb",
    "nsvipa",
    "nsvip",
    "mentor16",
    "beluga",
    "nsnova",
    "nsnovaa",
    "sexperta",
    "sexperta1",
    "sexperta2",
    "sexpertb",
    "sexpertc",
    "sexpertc1",
    "sexpertc2",
    "sfortea",
    "sfortea1",
    "sfortea2",
    "sforteb",
    "sfortec",
    "sfortec1",
    "diablo68",
    "diablo68a",
    "diablo68b",
    "diablo68c",
    "scorpio68",
    "enterp",
    "ch2001",
    "senterp",
    "senterpc",
    "sgalaxyb",
    "sphinx40",
    "sgalaxya",
    "sgalaxy",
    "sdtora",
    "sdtor",
    "scmder",
    "scprof",
    "y301xl",
    "y416xl",
    "y532xl",
    "ssystem3",
    "ssystem4",
    "chesstrv",
    "ccdelta1",
    "cp2000",
    "mchess",
    "exechess",
    "smchess",
    "tschess",
    "strong",
    "csss",
    "hmss",
    "fscc6",
    "cac",
    "compan3",
    "tmate",
    "scpchess",
    "scpchessa",
    "cpchess2",
    "pchess",
    "electrio",
    "mk12",
    "pmicrodx",
    "ch3008",
    "master",
    "excal",
    "excaltm",
    "boris25",
    "morphy",
    "sandy",
    "steinitz",
    "chess",
    "chess2",
    "kblitz",
    "kblitza",
    "kblitzx",
    "kblitzxa",
    "prisma",
    "gk2000a",
    "gk2100",
    "gk2000",
    "centurion",
    "cougar",
    "tatraina",
    "tatrain",
    "chessac",
    "schachak",
    "mm6",
    "sapphire",
    "sapphire2",
    "diamond",
    "diamond2",
    "sdiamond",
    "sjunior",
    "sroyal",
    "granada",
    "supra",
    "zircon2",
    "emerclp",
    "obsidian",
    "ivanto",
    "ivant",
    "igor",
    "egrandmas",
    "slegend",
    "kchala",
    "kchal",
    "regency",
    "tchess",
    "chesstrvi",
    "intchess",
    "cncchess2",
    "schess",
    "ccmk5",
    "prschess",
    "compan",
    "ccmk6",
    "conc",
    "conca",
    "sstar28k",
    "compan2",
    "expchess",
    "concgla",
    "concglap",
    "concglapa",
    "tstar432",
    "tstar432a",
    "tstar432b",
    "turbo16k",
    "t1850",
    "leonardob",
    "leonardoa",
    "leonardo",
    "turbos24k",
    "concams",
    "concams5",
    "triomphe",
    "stratos",
    "stratosa",
    "tkinga",
    "tkingb",
    "cc2150",
    "coronaa",
    "coronab",
    "galileo",
    "osa_maestroa",
    "osa_maestro",
    "osa_analyst",
    "osa_bforce",
    "osa_sparc",
    "conquist",
    "simultanoa",
    "simultano",
    "renaissa",
    "renaissaa",
    "renaissab",
    "tking",
    "corona",
    "concvicp",
    "cc1",
    "cc3",
    "cc10a",
    "cc10",
    "cc10c",
    "cc7a",
    "vcca",
    "vcc",
    "cc7",
    "avcc",
    "fscc8",
    "vsc",
    "csc",
    "csce",
    "cscet",
    "fpres",
    "fpresa",
    "fpresb",
    "fpresc",
    "fpresd",
    "fprese",
    "fscc9b",
    "fscc9c",
    "fscc9",
    "super9cc",
    "feas",
    "fpresbu",
    "feasbu",
    "feasbua",
    "fscc9ps",
    "fpresgla",
    "feasgla",
    "feasglaa",
    "feasglab",
    "fscc12a",
    "felega",
    "felega1",
    "felega2",
    "felega3",
    "miniscc",
    "classica",
    "classic",
    "gambitv",
    "feldo",
    "feasx",
    "fexcel12a",
    "fexcel12",
    "fexcela",
    "fexcel",
    "fexceld",
    "fexcelv",
    "fexcelp",
    "fexcelpa",
    "granits",
    "feag",
    "feagpriv",
    "feag2100",
    "feag2100a",
    "feleg",
    "fscc12",
    "fex68k",
    "fex68ka",
    "fex68kb",
    "fdes2000d",
    "fdes2100d",
    "fdes2100da",
    "fex68km2",
    "fex68km2a",
    "fex68km3",
    "fex68km3a",
    "fex68km3b",
    "feagv4",
    "feagv4a",
    "feagv4b",
    "feagv5",
    "feagv7",
    "feagv7a",
    "feagv7b",
    "feagv7c",
    "fdes2265",
    "fdes2265a",
    "fex68km4",
    "fex68km4a",
    "feagv10",
    "chesstera",
    "chesster",
    "kishona",
    "kishon",
    "fdes2325",
    "premiere",
    "feagv11",
    "glasgow",
    "amsterd",
    "amsterdg",
    "dallas16",
    "dallas16g",
    "roma16",
    "roma16g",
    "dallas32",
    "dallas32a",
    "roma32",
    "mondl68k",
    "alm16",
    "roma2",
    "port16",
    "port32",
    "port32a",
    "port32b",
    "port32t",
    "lyon16",
    "lyon16a",
    "lyon32",
    "lyon32t",
    "lyon32t8",
    "van16",
    "van32",
    "van32t",
    "van32t8",
    "berl32t8p",
    "berl16",
    "berl16a",
    "gen32",
    "gen32a",
    "montreal",
    "berlinp",
    "lond16",
    "lond32",
    "lond32t",
    "lond32t8",
    "gen32l",
    "berl16l",
    "berlinpl",
    "im01",
    "im01t",
    "im05",
    "debutm",
    "chesskng",
    "avrmax",
    "avrmaxg",
    "atm18mcc",
    "cc2schach",
    "risc2500",
    "risc2500a",
    "montreux",
    "tascr30",
    "tascr30a",
    "tascr30b",
    "tascr30g",
    "mrisc",
    "mrisca",
    "mrisc2",
    "miniscco",
    "cac_z8",
    "cbo_z8",
    "lc80e",
    "poly880s",
    "slc1a",
    "cncchess3",
    "tascr40",
    "tascr40a",
    "tascr40b",
    "tascr40g",
    "osa_maestroa2",
    "osa_maestrob1",
    "osa_maestrob2",
    "osa_maestrob3",
    "osa_maestroc1",
    "osa_maestroc2",
    "osa_maestroc3",
    "osa_maestrod2",
    "osa_maestrodp",
    "osa_maestrodpp",
    "osa_analystb",
    "osa_analystc1",
    "osa_analystc2",
    "osa_analystc3",
    "osa_analystd1",
    "osa_analystdp",
    "osa_analystdpp",
    "osa_sparc512a",
    "concams8",
    "milano10",
    "milanoa10",
    "nshort10",
    "nshort20",
    "coronax",
    "tkingx",
    "cncchess2x",
    "cc1x",
    "berl16_oc",
    "berl16a_oc",
    "berl16l_oc",
    "port32_oc",
    "port32a_oc",
    "port32b_oc",
    "lyon32_oc",
    "van32_oc",
    "lond32_oc",
    "gen32_oc",
    "gen32a_oc",
    "gen32l_oc",
    "feagv2",
    "feagv3",
    "ssapphire",
    "feagv6",
    "feagv6_oc",
    "feagv7a_oc",
    "feagv7c_oc",
    "feagv9",
    "feagv9_oc",
    "feagv9a",
    "feagv9a_oc",
    "feagv9b",
    "feagv9b_oc",
    "feagv9c",
    "feagv9c_oc",
    "fcc20",
    "fcc36",
    "fcc10",
    "fcc15",
];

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

const fn level(option: &'static str, pace: Pace) -> VintageLevel {
    VintageLevel { option, pace }
}

/// A vintage program's levels, as its menu offers them, quickest first; none for Turochamp.
/// The machines' are Randy's catalogue for PicoChess (RandyR99/mame_for_picochess, GPL-3.0),
/// MicroChess's its manual's.
#[expect(clippy::too_many_lines, reason = "to be split by #281 and #282")]
pub fn vintage_levels(program: &str) -> &'static [VintageLevel] {
    use Pace::{Game, Move, Moves};
    const CHESSCARD: [VintageLevel; 4] = [
        level("1", Pace::Depth(1)),
        level("2", Pace::Depth(2)),
        level("3", Pace::Depth(3)),
        level("4", Pace::Depth(4)),
    ];
    // Factory settings. Use a nominal move clock for the game UI.
    const ARM_DEFAULT: [VintageLevel; 1] = [level("default", Move(10))];
    const SAITEK_DEFAULT: [VintageLevel; 1] = [level("default", Move(30))];
    const MICROCHESS: [VintageLevel; 3] = [
        level("super blitz", Move(3)),
        level("blitz", Move(10)),
        level("normal", Move(100)),
    ];
    const REBEL5: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("7", Move(360)),
        level("8", Move(720)),
        level("6", Moves(40, 120)),
    ];
    const MM4: [VintageLevel; 10] = [
        level("le 1", Move(5)),
        level("le 2", Move(10)),
        level("le 3", Move(20)),
        level("le 4", Move(60)),
        level("le 5", Move(120)),
        level("le 7", Move(360)),
        level("bl 1", Game(5)),
        level("bl 4", Game(10)),
        level("bl 6", Game(15)),
        level("bl 7", Game(30)),
    ];
    const MM5: [VintageLevel; 10] = [
        level("le 1", Move(5)),
        level("le 2", Move(10)),
        level("le 3", Move(20)),
        level("le 4", Move(60)),
        level("le 5", Move(120)),
        level("le 8", Move(360)),
        level("bl 1", Game(5)),
        level("bl 4", Game(10)),
        level("bl 6", Game(15)),
        level("bl 7", Game(30)),
    ];
    const SUPERCON: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(180)),
        level("6", Moves(40, 90)),
        level("7", Moves(40, 120)),
    ];
    // The Excellence of 1985: its levels 1 to 7, a time a move (measured on the emulator).
    const FEXCELA: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(120)),
        level("7", Move(180)),
    ];
    // The machine's levels 6 to 11 (12 only analyses).
    const FEXCELP: [VintageLevel; 6] = [
        level("6", Move(5)),
        level("7", Move(15)),
        level("8", Move(30)),
        level("9", Move(60)),
        level("10", Move(120)),
        level("11", Moves(40, 120)),
    ];
    // The Excellence EP12's levels 2 to 8 (9 only analyses).
    const FEXCEL12: [VintageLevel; 7] = [
        level("2", Move(5)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(120)),
        level("7", Moves(40, 120)),
        level("8", Moves(40, 150)),
    ];
    // The Grand Master Series' levels (6, and 8, only analyse).
    const GMS30: [VintageLevel; 6] = [
        level("0", Move(5)),
        level("1", Move(15)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(300)),
        level("5", Move(1200)),
    ];
    const GMS40: [VintageLevel; 8] = [
        level("0", Move(5)),
        level("1", Move(15)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(120)),
        level("5", Move(180)),
        level("6", Move(240)),
        level("7", Move(360)),
    ];
    // Sargon's levels on its ARB, a time a move on average (measured on the emulator).
    const SARGON25: [VintageLevel; 5] = [
        level("0", Move(1)),
        level("1", Move(10)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(150)),
    ];
    const SARGON35: [VintageLevel; 5] = [
        level("0", Move(5)),
        level("1", Move(45)),
        level("2", Move(90)),
        level("3", Move(180)),
        level("4", Move(240)),
    ];
    const SARGON40: [VintageLevel; 5] = [
        level("0", Move(5)),
        level("1", Move(15)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(120)),
    ];
    // The Glasgow's levels 1 to 4, a time a move on average (measured on the emulator).
    const GLASGOW: [VintageLevel; 4] = [
        level("1", Move(5)),
        level("2", Move(30)),
        level("3", Move(45)),
        level("4", Move(150)),
    ];
    // Typed after LEV: digits, then ENT for a space or a colon.
    const LANG: [VintageLevel; 10] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("8 00:05:00", Move(300)),
        level("7 00:05:00", Game(5)),
        level("7 00:10:00", Game(10)),
        level("7 00:15:00", Game(15)),
        level("7 00:30:00", Game(30)),
        level("6", Moves(40, 120)),
    ];
    const ROMA: [VintageLevel; 10] = [
        level("03", Move(5)),
        level("04", Move(10)),
        level("50 00:00:30", Move(30)),
        level("50 00:01:00", Move(60)),
        level("50 00:05:00", Move(300)),
        level("32", Game(5)),
        level("34", Game(10)),
        level("35", Game(15)),
        level("37", Game(30)),
        level("52 40/01:30", Moves(40, 90)),
    ];
    const QUATTRO36: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(180)),
        level("6", Moves(40, 90)),
        level("7", Moves(40, 120)),
    ];
    const SEXPERT: [VintageLevel; 11] = [
        level("d2", Move(5)),
        level("d3", Move(10)),
        level("d5", Move(30)),
        level("d6", Move(60)),
        level("d8", Move(180)),
        level("c1", Game(3)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c5", Game(30)),
        level("a6", Moves(40, 90)),
    ];
    const CEXPERT: [VintageLevel; 9] = [
        level("1", Move(5)),
        level("10", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("12", Move(90)),
        level("5", Move(120)),
        level("13", Move(150)),
        level("6", Moves(40, 90)),
        level("7", Moves(40, 120)),
    ];
    const CFORTE: [VintageLevel; 11] = [
        level("a1", Move(5)),
        level("b8 60/00:10", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("b8 12/01:00", Move(300)),
        level("b8 99/00:03", Game(3)),
        level("b8 99/00:05", Game(5)),
        level("b8 99/00:10", Game(10)),
        level("b8 99/00:15", Game(15)),
        level("a6", Moves(40, 90)),
    ];
    const SPHINX: [VintageLevel; 10] = [
        level("a2", Move(5)),
        level("a3", Move(10)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("d1", Game(1)),
        level("d2", Game(5)),
        level("d3", Game(10)),
        level("d4", Game(15)),
        level("c1", Moves(40, 90)),
    ];
    const GALAXY103: [VintageLevel; 10] = [
        level("a2", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a6", Move(180)),
        level("a8", Move(600)),
        level("c1", Game(1)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("b1", Moves(40, 90)),
    ];
    const Y532XL: [VintageLevel; 7] = [
        level("TI 1", Move(5)),
        level("TI 2", Move(10)),
        level("TI 3", Move(15)),
        level("TI 5", Move(30)),
        level("TI 7", Move(60)),
        level("TI 8", Move(120)),
        level("TI 9", Moves(40, 120)),
    ];
    const MONDIAL: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Move(180)),
        level("7", Move(360)),
    ];
    const BUP: [VintageLevel; 9] = [
        level("bl 3", Move(5)),
        level("bl 4", Move(10)),
        level("bl 5", Move(20)),
        level("bl 6", Move(30)),
        level("pl 1", Move(60)),
        level("pl 2", Move(120)),
        level("pl 4", Move(300)),
        level("pl 5", Move(600)),
        level("pl 3", Moves(40, 120)),
    ];
    const MM2: [VintageLevel; 8] = [
        level("2", Move(5)),
        level("3", Move(10)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(120)),
        level("9", Move(600)),
        level("7", Moves(40, 120)),
        level("8", Moves(40, 150)),
    ];
    const NONA: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("7", Move(360)),
        level("8", Move(720)),
        level("6", Moves(40, 120)),
    ];
    const SMONDIAL: [VintageLevel; 10] = [
        level("c1", Move(5)),
        level("c2", Move(10)),
        level("c3", Move(30)),
        level("c4", Move(60)),
        level("c5", Move(120)),
        level("a2", Game(5)),
        level("a3", Game(10)),
        level("a4", Game(15)),
        level("a6", Game(30)),
        level("b5", Moves(40, 120)),
    ];
    const REBEL5V: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("7", Move(360)),
        level("8", Move(720)),
        level("6", Moves(40, 120)),
    ];
    const MM4V: [VintageLevel; 11] = [
        level("le 1", Move(5)),
        level("le 2", Move(10)),
        level("le 3", Move(20)),
        level("le 4", Move(60)),
        level("le 5", Move(120)),
        level("le 7", Move(360)),
        level("bl 1", Game(5)),
        level("bl 4", Game(10)),
        level("bl 6", Game(15)),
        level("bl 7", Game(30)),
        level("le 6", Moves(40, 120)),
    ];
    const MONTEC: [VintageLevel; 10] = [
        level("c1", Move(5)),
        level("c2", Move(10)),
        level("c3", Move(30)),
        level("c4", Move(60)),
        level("c5", Move(120)),
        level("a2", Game(5)),
        level("a3", Game(10)),
        level("a4", Game(15)),
        level("a6", Game(30)),
        level("b5", Moves(40, 120)),
    ];
    const MONDIAL2: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Move(180)),
        level("7", Move(360)),
    ];
    const MEGA4: [VintageLevel; 10] = [
        level("a1", Move(5)),
        level("a2", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c6", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const SMONDIAL2: [VintageLevel; 10] = [
        level("a1", Move(5)),
        level("a2", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("c1", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c6", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const POLGAR: [VintageLevel; 10] = [
        level("NORMAL 0:05", Move(5)),
        level("NORMAL 0:10", Move(10)),
        level("NORMAL 0:30", Move(30)),
        level("NORMAL 1:00", Move(60)),
        level("NORMAL 5:00", Move(300)),
        level("BLITZ 0:05 0:05", Game(5)),
        level("BLITZ 0:10 0:10", Game(10)),
        level("BLITZ 0:15 0:15", Game(15)),
        level("BLITZ 0:30 0:30", Game(30)),
        level("TOUR 40 IN 1:30", Moves(40, 90)),
    ];
    const MM4REBEL: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("8 030", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("8 300", Move(300)),
        level("8 600", Move(600)),
        level("6", Moves(40, 120)),
    ];
    const MM5V: [VintageLevel; 11] = [
        level("le 1", Move(5)),
        level("le 2", Move(10)),
        level("le 3", Move(20)),
        level("le 4", Move(60)),
        level("le 5", Move(120)),
        level("le 7", Move(360)),
        level("bl 1", Game(5)),
        level("bl 4", Game(10)),
        level("bl 6", Game(15)),
        level("bl 7", Game(30)),
        level("le 6", Moves(40, 120)),
    ];
    const MILANO: [VintageLevel; 10] = [
        level("NORMAL 0:05", Move(5)),
        level("NORMAL 0:10", Move(10)),
        level("NORMAL 0:30", Move(30)),
        level("NORMAL 1:00", Move(60)),
        level("NORMAL 5:00", Move(300)),
        level("BLITZ 0:05 0:05", Game(5)),
        level("BLITZ 0:10 0:10", Game(10)),
        level("BLITZ 0:15 0:15", Game(15)),
        level("BLITZ 0:30 0:30", Game(30)),
        level("TOUR 40 IN 1:30", Moves(40, 90)),
    ];
    const MODENA: [VintageLevel; 11] = [
        level("a2", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("a7", Move(360)),
        level("b2", Game(5)),
        level("b3", Game(10)),
        level("b4", Game(15)),
        level("b6", Game(30)),
        level("c1", Moves(40, 90)),
        level("c5", Moves(40, 120)),
    ];
    const BUP25: [VintageLevel; 9] = [
        level("bl 3", Move(5)),
        level("bl 4", Move(10)),
        level("bl 5", Move(20)),
        level("bl 6", Move(30)),
        level("pl 1", Move(60)),
        level("pl 2", Move(120)),
        level("pl 4", Move(300)),
        level("pl 5", Move(600)),
        level("pl 3", Moves(40, 120)),
    ];
    const LYON: [VintageLevel; 10] = [
        level("NORML 01", Move(5)),
        level("NORML 02", Move(10)),
        level("NORML 04", Move(30)),
        level("NORML 05", Move(60)),
        level("NORML 07", Move(120)),
        level("BLITZ 02", Game(5)),
        level("BLITZ 04", Game(10)),
        level("BLITZ 05", Game(15)),
        level("BLITZ 07", Game(30)),
        level("TURN 00", Moves(40, 120)),
    ];
    const PORTOROSE: [VintageLevel; 9] = [
        level("BLITZ 00", Game(2)),
        level("BLITZ 01", Game(3)),
        level("BLITZ 02", Game(5)),
        level("BLITZ 04", Game(10)),
        level("BLITZ 05", Game(15)),
        level("BLITZ 06", Game(20)),
        level("BLITZ 07", Game(30)),
        level("BLITZ 09", Game(60)),
        level("TURN 08", Moves(40, 120)),
    ];
    const ROMA2: [VintageLevel; 10] = [
        level("03", Move(5)),
        level("04", Move(10)),
        level("50 00:00:30", Move(30)),
        level("50 00:01:00", Move(60)),
        level("50 00:02:00", Move(120)),
        level("32", Game(5)),
        level("34", Game(10)),
        level("35", Game(15)),
        level("37", Game(30)),
        level("40", Moves(40, 120)),
    ];
    const MONTREAL: [VintageLevel; 10] = [
        level("nor2", Move(5)),
        level("nor3", Move(10)),
        level("nor5", Move(30)),
        level("nor6", Move(60)),
        level("nor7", Move(120)),
        level("bli2", Game(5)),
        level("bli4", Game(10)),
        level("bli5", Game(15)),
        level("bli7", Game(30)),
        level("tou0", Moves(40, 120)),
    ];
    const MONDL68K: [VintageLevel; 9] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("7 00:05:00", Game(5)),
        level("7 00:15:00", Game(15)),
        level("7 00:30:00", Game(30)),
        level("6", Moves(40, 120)),
    ];
    const FID68K: [VintageLevel; 11] = [
        level("a1", Move(5)),
        level("a2", Move(10)),
        level("a3", Move(15)),
        level("a4", Move(30)),
        level("a5", Move(60)),
        level("a6", Move(120)),
        level("b1", Game(5)),
        level("b2", Game(10)),
        level("b5", Game(30)),
        level("a7", Moves(40, 120)),
        level("a8", Moves(40, 150)),
    ];
    const PREMIERE: [VintageLevel; 11] = [
        level("a2", Move(5)),
        level("a3", Move(10)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a7", Move(120)),
        level("a8", Move(180)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c6", Game(30)),
        level("b1", Moves(40, 120)),
    ];
    const DIABLO: [VintageLevel; 11] = [
        level("d2", Move(5)),
        level("d3", Move(10)),
        level("d5", Move(30)),
        level("d6", Move(60)),
        level("d8", Move(180)),
        level("c1", Game(3)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c5", Game(30)),
        level("a6", Moves(40, 90)),
    ];
    const SPHINX40: [VintageLevel; 16] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(20)),
        level("5", Move(30)),
        level("6", Move(45)),
        level("7", Move(60)),
        level("8", Move(75)),
        level("9", Move(90)),
        level("10", Move(105)),
        level("11", Move(120)),
        level("12", Move(135)),
        level("13", Move(150)),
        level("14", Move(165)),
        level("15", Move(185)),
        level("16", Move(225)),
    ];
    const CHMATE: [VintageLevel; 7] = [
        level("2", Move(5)),
        level("3", Move(10)),
        level("4", Move(15)),
        level("5", Move(30)),
        level("6", Move(60)),
        level("7", Move(120)),
        level("8", Move(180)),
    ];
    const PRODIGY: [VintageLevel; 7] = [
        level("1", Move(10)),
        level("2", Move(20)),
        level("3", Move(45)),
        level("5", Move(900)),
        level("7", Moves(30, 60)),
        level("4", Moves(40, 90)),
        level("8", Moves(40, 120)),
    ];
    const STRATOS: [VintageLevel; 9] = [
        level("a3", Move(5)),
        level("b6", Move(10)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c3", Game(10)),
        level("c6", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const CC2150: [VintageLevel; 6] = [
        level("a3", Move(5)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a7", Move(120)),
        level("a8", Move(180)),
    ];
    const CORONA: [VintageLevel; 10] = [
        level("a3", Move(5)),
        level("b6", Move(10)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c6", Game(30)),
        level("g1", Moves(40, 90)),
    ];
    const SSTAR28K: [VintageLevel; 9] = [
        level("a1", Move(5)),
        level("b7", Move(10)),
        level("a2", Move(20)),
        level("a3", Move(60)),
        level("a6", Move(360)),
        level("a7", Move(600)),
        level("b6", Game(5)),
        level("b4", Game(60)),
        level("b2", Moves(40, 120)),
    ];
    const TSTAR432: [VintageLevel; 10] = [
        level("a1", Move(5)),
        level("b7", Move(10)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a7", Move(360)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c4", Game(30)),
        level("b3", Moves(40, 120)),
    ];
    const PRSCHESS: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(20)),
        level("3", Move(60)),
        level("4", Move(120)),
        level("5", Move(180)),
        level("6", Move(600)),
    ];
    const SCHESS: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(150)),
        level("6", Move(360)),
    ];
    const COMPAN: [VintageLevel; 5] = [
        level("3", Move(5)),
        level("4", Move(10)),
        level("5", Move(30)),
        level("6", Move(60)),
        level("7", Move(180)),
    ];
    const MARK5: [VintageLevel; 8] = [
        level("5", Move(5)),
        level("10", Move(10)),
        level("30", Move(30)),
        level("60", Move(60)),
        level("180", Move(180)),
        level("300", Move(300)),
        level("600", Move(600)),
        level("TOURN 40/90", Moves(40, 90)),
    ];
    const SSYSTEM3: [VintageLevel; 7] = [
        level("000005", Move(5)),
        level("000010", Move(10)),
        level("000030", Move(30)),
        level("000100", Move(60)),
        level("000300", Move(180)),
        level("000500", Move(300)),
        level("001000", Move(600)),
    ];
    const INTCHESS: [VintageLevel; 9] = [
        level("1", Move(10)),
        level("2", Move(20)),
        level("3", Move(40)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Move(180)),
        level("8", Move(300)),
        level("11", Move(600)),
        level("12", Move(1800)),
    ];
    const CONC: [VintageLevel; 7] = [
        level("T1", Move(5)),
        level("P2", Move(15)),
        level("P3", Move(60)),
        level("T3", Move(120)),
        level("T4", Move(180)),
        level("P4", Move(300)),
        level("P5", Move(1800)),
    ];
    const CONCGLA: [VintageLevel; 5] = [
        level("T1", Move(5)),
        level("T2", Move(45)),
        level("T3", Move(120)),
        level("T4", Move(180)),
        level("T5", Move(225)),
    ];
    const PLYMATE: [VintageLevel; 8] = [
        level("L2", Move(5)),
        level("L3", Move(10)),
        level("L4", Move(20)),
        level("L5", Move(30)),
        level("L6", Move(60)),
        level("L7", Move(120)),
        level("L8", Move(180)),
        level("L10", Move(600)),
    ];
    const KORCHNOI: [VintageLevel; 1] = [level("1", Move(1))];
    const CONIC: [VintageLevel; 6] = [
        level("1", Move(30)),
        level("3", Move(40)),
        level("5", Move(60)),
        level("7", Move(540)),
        level("9", Move(720)),
        level("11", Move(900)),
    ];
    const ELITE: [VintageLevel; 11] = [
        level("a1", Move(5)),
        level("a2", Move(15)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("a6", Move(180)),
        level("b2 0:05 0:05", Game(5)),
        level("b2 0:10 0:10", Game(10)),
        level("b2 0:30 0:30", Game(30)),
        level("a7", Moves(40, 150)),
        level("a8", Moves(30, 180)),
    ];
    const CSC: [VintageLevel; 11] = [
        level("1", Move(5)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(90)),
        level("5", Move(120)),
        level("F 0:05 0:05", Game(5)),
        level("F 0:10 0:10", Game(10)),
        level("F 0:30 0:30", Game(30)),
        level("6", Moves(40, 120)),
        level("7", Moves(40, 150)),
        level("8", Moves(30, 180)),
    ];
    const SUPER9: [VintageLevel; 11] = [
        level("a1", Move(5)),
        level("a2", Move(15)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("b2 0:05 0:05", Game(5)),
        level("b2 0:10 0:10", Game(10)),
        level("b2 0:30 0:30", Game(30)),
        level("a6", Moves(40, 120)),
        level("a7", Moves(40, 150)),
        level("a8", Moves(30, 180)),
    ];
    const SENSORY9: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Moves(40, 110)),
        level("7", Moves(40, 150)),
        level("8", Moves(30, 180)),
    ];
    const SENSORY12: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Moves(40, 120)),
        level("7", Moves(40, 150)),
        level("8", Moves(30, 180)),
    ];
    const EXCELD: [VintageLevel; 7] = [
        level("6", Move(5)),
        level("7", Move(15)),
        level("8", Move(30)),
        level("9", Move(60)),
        level("10", Move(120)),
        level("5", Game(5)),
        level("11", Moves(40, 120)),
    ];
    const PAREXC2: [VintageLevel; 6] = [
        level("6", Move(5)),
        level("7", Move(15)),
        level("8", Move(30)),
        level("9", Move(60)),
        level("10", Move(120)),
        level("11", Moves(40, 120)),
    ];
    const ELITEAG: [VintageLevel; 11] = [
        level("a1", Move(5)),
        level("a2", Move(15)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(120)),
        level("a6", Move(180)),
        level("b2 0:05 0:05", Game(5)),
        level("b2 0:10 0:10", Game(10)),
        level("b2 0:30 0:30", Game(30)),
        level("a7", Moves(40, 150)),
        level("a8", Moves(30, 180)),
    ];
    const SENSORY12B: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Moves(40, 120)),
        level("7", Moves(40, 150)),
        level("8", Moves(30, 180)),
    ];
    const CHESSTER: [VintageLevel; 8] = [
        level("a1", Move(5)),
        level("a2", Move(10)),
        level("a3", Move(15)),
        level("a4", Move(30)),
        level("a5", Move(60)),
        level("a6", Move(120)),
        level("a7", Moves(40, 120)),
        level("a8", Moves(40, 150)),
    ];
    const COMPAN2: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(60)),
        level("4", Move(120)),
        level("5", Move(180)),
        level("6", Move(480)),
    ];
    const TURBO16K: [VintageLevel; 9] = [
        level("2", Move(5)),
        level("F", Move(10)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(120)),
        level("8", Move(360)),
        level("E", Game(5)),
        level("B", Moves(40, 120)),
    ];
    const LEONARDO: [VintageLevel; 10] = [
        level("a3", Move(5)),
        level("b6", Move(10)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c5", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const GALILEO: [VintageLevel; 10] = [
        level("a3", Move(5)),
        level("b6", Move(10)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c5", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const CONQUIST: [VintageLevel; 8] = [
        level("4", Move(5)),
        level("F", Move(10)),
        level("5", Move(15)),
        level("6", Move(30)),
        level("7", Move(60)),
        level("8", Move(180)),
        level("E", Game(5)),
        level("B", Moves(40, 120)),
    ];
    const RENAISSANCE: [VintageLevel; 11] = [
        level("a3", Move(5)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a7", Move(120)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c5", Game(30)),
        level("c6", Game(60)),
        level("c7", Game(90)),
    ];
    const RENAISSANCE2: [VintageLevel; 9] = [
        level("a3", Move(5)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a7", Move(120)),
        level("c1", Game(5)),
        level("c3", Game(15)),
        level("c5", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const CONSTJR: [VintageLevel; 6] = [
        level("2", Move(5)),
        level("3", Move(10)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("7", Move(600)),
        level("6", Moves(40, 90)),
    ];
    const PRIMO: [VintageLevel; 11] = [
        level("10", Move(5)),
        level("11", Move(10)),
        level("13", Move(30)),
        level("14", Move(60)),
        level("16", Move(180)),
        level("17", Game(3)),
        level("18", Game(5)),
        level("19", Game(10)),
        level("20", Game(15)),
        level("21", Game(30)),
        level("5", Moves(40, 90)),
    ];
    const VIP: [VintageLevel; 11] = [
        level("FT 2", Move(5)),
        level("FT 3", Move(10)),
        level("FT 5", Move(30)),
        level("FT 6", Move(60)),
        level("FT 8", Move(180)),
        level("SD 1", Game(3)),
        level("SD 2", Game(5)),
        level("SD 3", Game(10)),
        level("SD 4", Game(15)),
        level("SD 5", Game(30)),
        level("TR 5", Moves(40, 90)),
    ];
    const ACCORD: [VintageLevel; 7] = [
        level("a1", Move(5)),
        level("a2", Move(15)),
        level("a3", Move(30)),
        level("a4", Move(60)),
        level("a5", Move(90)),
        level("a6", Move(120)),
        level("a7", Move(180)),
    ];
    const MENTOR16: [VintageLevel; 10] = [
        level("d2", Move(5)),
        level("d3", Move(10)),
        level("d5", Move(30)),
        level("d6", Move(60)),
        level("d8", Move(180)),
        level("c1", Game(5)),
        level("c2", Game(10)),
        level("c3", Game(15)),
        level("c5", Game(30)),
        level("b4", Moves(40, 90)),
    ];
    const ENTERP: [VintageLevel; 5] = [
        level("3", Move(5)),
        level("4", Move(10)),
        level("7", Move(30)),
        level("A", Move(60)),
        level("F", Move(600)),
    ];
    const SENTERP: [VintageLevel; 10] = [
        level("a2", Move(5)),
        level("a4", Move(10)),
        level("a7", Move(30)),
        level("b1", Move(60)),
        level("c1", Game(1)),
        level("c2", Game(3)),
        level("c3", Game(5)),
        level("c5", Game(10)),
        level("c6", Game(15)),
        level("b3", Moves(40, 90)),
    ];
    const SCPROF: [VintageLevel; 5] = [
        level("a4", Move(5)),
        level("a5", Move(10)),
        level("a7", Move(30)),
        level("a8", Move(60)),
        level("b2", Move(180)),
    ];
    const Y301XL: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("3", Move(10)),
        level("6", Move(30)),
        level("8", Move(60)),
        level("10", Move(90)),
        level("12", Move(240)),
        level("14", Move(600)),
    ];
    const Y416XL: [VintageLevel; 6] = [
        level("a4", Move(5)),
        level("a5", Move(10)),
        level("a7", Move(30)),
        level("a8", Move(60)),
        level("b3", Move(300)),
        level("b4", Move(600)),
    ];
    const EUROPA: [VintageLevel; 7] = [
        level("a2", Move(5)),
        level("a3", Move(15)),
        level("a4", Move(30)),
        level("a5", Move(60)),
        level("a6", Move(120)),
        level("a7", Move(180)),
        level("a8", Move(360)),
    ];
    const TRIOMPHE: [VintageLevel; 8] = [
        level("1", Move(10)),
        level("2", Move(20)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Move(180)),
        level("7", Move(240)),
        level("8", Move(360)),
    ];
    const BORIS: [VintageLevel; 8] = [
        level("000005", Move(5)),
        level("000010", Move(10)),
        level("000015", Move(15)),
        level("000030", Move(30)),
        level("000100", Move(60)),
        level("000300", Move(180)),
        level("000500", Move(300)),
        level("001000", Move(600)),
    ];
    const BORISA: [VintageLevel; 8] = [
        level("5", Move(5)),
        level("15", Move(15)),
        level("30", Move(30)),
        level("100", Move(60)),
        level("200", Move(120)),
        level("300", Move(180)),
        level("500", Move(300)),
        level("1000", Move(600)),
    ];
    const COMPUCHESS: [VintageLevel; 5] = [
        level("1", Move(5)),
        level("2", Move(14)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(7200)),
    ];
    const COMPUCHESS2: [VintageLevel; 4] = [
        level("2", Move(5)),
        level("3", Move(540)),
        level("4", Move(540)),
        level("5", Move(540)),
    ];
    const CNCCHESS: [VintageLevel; 4] = [
        level("1", Move(5)),
        level("2", Move(16)),
        level("3", Move(900)),
        level("4", Move(1500)),
    ];
    const BORISD1: [VintageLevel; 8] = [
        level("000005", Move(5)),
        level("000010", Move(10)),
        level("000015", Move(15)),
        level("000030", Move(30)),
        level("000100", Move(60)),
        level("000300", Move(180)),
        level("000500", Move(300)),
        level("001000", Move(600)),
    ];
    const TRAVELER: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(180)),
        level("6", Move(600)),
    ];
    const TRAVELERI: [VintageLevel; 5] = [
        level("2", Move(5)),
        level("3", Move(15)),
        level("4", Move(60)),
        level("5", Move(180)),
        level("6", Move(600)),
    ];
    const CP2000: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(120)),
        level("5", Move(300)),
        level("6", Move(1200)),
        level("7", Move(2400)),
    ];
    const TRYOM: [VintageLevel; 3] = [
        level("1", Move(30)),
        level("6", Move(60)),
        level("7", Move(600)),
    ];
    const MCHESS: [VintageLevel; 3] = [
        level("1", Move(5)),
        level("2", Move(30)),
        level("3", Move(300)),
    ];
    const NMICRO: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("7", Move(600)),
        level("5", Moves(40, 90)),
        level("6", Moves(40, 120)),
    ];
    const MICRO2: [VintageLevel; 7] = [
        level("2", Move(5)),
        level("3", Move(10)),
        level("4", Move(30)),
        level("7", Move(300)),
        level("8", Move(600)),
        level("5", Moves(40, 90)),
        level("6", Moves(40, 120)),
    ];
    const MEPH1: [VintageLevel; 7] = [
        level("a1", Move(5)),
        level("a2", Move(11)),
        level("a3", Move(25)),
        level("a4", Move(50)),
        level("a5", Move(110)),
        level("a6", Move(180)),
        level("a7", Move(720)),
    ];
    const MEPH2: [VintageLevel; 8] = [
        level("b8 0005", Move(5)),
        level("b8 0010", Move(10)),
        level("b8 0030", Move(30)),
        level("b8 0100", Move(60)),
        level("b8 0500", Move(300)),
        level("b8 1000", Move(600)),
        level("b5", Moves(40, 60)),
        level("b6", Moves(40, 120)),
    ];
    const MEPH3: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("7", Move(600)),
        level("6", Moves(40, 120)),
    ];
    const CLASSIC: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(120)),
        level("7", Move(180)),
    ];
    const MINISCC: [VintageLevel; 3] = [
        level("1", Move(10)),
        level("2", Move(30)),
        level("3", Move(60)),
    ];
    // Approximate seconds to the first reply to 1.a3 and 1.Na3 on the
    // 8 MHz Mini Sensory. Only Book Openings plays a timed fourth level.
    const MINISCCO: [VintageLevel; 3] = [
        level("1", Move(6)),
        level("2", Move(13)),
        level("3", Move(65)),
    ];
    const CAC_Z8: [VintageLevel; 5] = [
        level("1", Move(3)),
        level("2", Move(8)),
        level("3", Move(41)),
        level("4", Move(82)),
        level("5", Move(128)),
    ];
    const CBO_Z8: [VintageLevel; 4] = [
        level("1", Move(7)),
        level("2", Move(14)),
        level("3", Move(72)),
        level("4", Move(115)),
    ];
    const FELDO: [VintageLevel; 7] = [
        level("1", Move(6)),
        level("2", Move(15)),
        level("3", Move(25)),
        level("4", Move(40)),
        level("5", Move(60)),
        level("6", Move(90)),
        level("7", Move(120)),
    ];
    const IM01: [VintageLevel; 3] = [
        level("1", Move(10)),
        level("2", Move(60)),
        level("3", Move(300)),
    ];
    const IM01T: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(40)),
        level("5", Move(90)),
        level("6", Move(120)),
        level("7", Move(600)),
    ];
    const IM05: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(60)),
        level("5", Move(120)),
        level("6", Move(180)),
    ];
    const DEBUTM: [VintageLevel; 10] = [
        level("0", Moves(40, 3)),
        level("1", Moves(40, 5)),
        level("2", Moves(40, 10)),
        level("3", Moves(40, 15)),
        level("4", Moves(40, 30)),
        level("5", Moves(40, 45)),
        level("6", Moves(40, 60)),
        level("7", Moves(40, 90)),
        level("8", Moves(40, 120)),
        level("9", Moves(40, 150)),
    ];
    const CHESSKNG: [VintageLevel; 2] = [level("2", Move(5)), level("3", Move(10))];
    const CC1: [VintageLevel; 1] = [level("1", Move(5))];
    const CC3: [VintageLevel; 3] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
    ];
    const CC10: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(35)),
        level("4", Move(80)),
        level("5", Move(140)),
        level("10", Move(180)),
        level("9", Move(360)),
        level("8", Move(660)),
    ];
    const CC10C: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(50)),
        level("4", Move(80)),
        level("5", Move(180)),
        level("6", Move(360)),
        level("7", Move(720)),
        level("8", Move(1200)),
    ];
    const CC7: [VintageLevel; 5] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(80)),
        level("7", Move(180)),
        level("6", Move(360)),
    ];
    const VCC: [VintageLevel; 9] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(35)),
        level("4", Move(80)),
        level("5", Move(140)),
        level("6", Move(180)),
        level("7", Move(200)),
        level("8", Move(360)),
        level("9", Move(660)),
    ];
    const SCC8: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(80)),
        level("4", Move(130)),
        level("8", Move(180)),
        level("7", Move(360)),
        level("5", Move(1200)),
    ];
    const SC2: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(8)),
        level("3", Move(40)),
        level("4", Move(60)),
        level("5", Move(150)),
        level("6", Move(270)),
        level("7", Move(600)),
    ];
    const REGENCE: [VintageLevel; 7] = [
        level("2", Move(5)),
        level("3", Move(8)),
        level("4", Move(15)),
        level("5", Move(35)),
        level("6", Move(120)),
        level("7", Move(210)),
        level("8", Move(450)),
    ];
    const CHESSMST: [VintageLevel; 6] = [
        level("0", Move(5)),
        level("1", Move(12)),
        level("2", Move(23)),
        level("3", Move(70)),
        level("4", Move(180)),
        level("5", Move(315)),
    ];
    const CHESSMSTDM: [VintageLevel; 8] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(20)),
        level("4", Move(30)),
        level("5", Move(60)),
        level("6", Move(90)),
        level("7", Move(120)),
        level("8", Moves(40, 120)),
    ];
    // Approximate time to answer 1.Na3. Both programs have a level 6
    // that did not return a move in 4,500 seconds of machine time.
    const LC80E: [VintageLevel; 6] = [
        level("0", Move(2)),
        level("1", Move(36)),
        level("2", Move(50)),
        level("3", Move(300)),
        level("4", Move(455)),
        level("5", Move(2045)),
    ];
    const POLY880S: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(13)),
        level("4", Move(26)),
        level("3", Move(106)),
        level("8", Move(244)),
        level("5", Move(270)),
        level("7", Move(830)),
    ];
    const SLC1: [VintageLevel; 7] = [
        level("1", Move(5)),
        level("2", Move(15)),
        level("3", Move(80)),
        level("4", Move(130)),
        level("8", Move(180)),
        level("7", Move(360)),
        level("5", Move(1200)),
    ];
    const CH2001: [VintageLevel; 9] = [
        level("1", Move(5)),
        level("2", Move(6)),
        level("3", Move(15)),
        level("4", Move(30)),
        level("5", Move(45)),
        level("6", Move(60)),
        level("7", Move(105)),
        level("8", Move(165)),
        level("9", Move(210)),
    ];
    const SAVANT: [VintageLevel; 6] = [
        level("0", Move(5)),
        level("2", Move(10)),
        level("3", Move(60)),
        level("6", Move(900)),
        level("4", Moves(40, 90)),
        level("5", Moves(40, 120)),
    ];
    const ROBOTADV: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(60)),
        level("6", Move(600)),
        level("4", Moves(40, 90)),
        level("5", Moves(40, 120)),
    ];
    const AVRMAX: [VintageLevel; 9] = [
        level("1", Move(7)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(20)),
        level("5", Move(30)),
        level("6", Move(60)),
        level("7", Move(120)),
        level("8", Move(180)),
        level("9", Move(360)),
    ];
    const SMCHESS: [VintageLevel; 2] = [level("1", Move(5)), level("2", Move(10))];
    const TSCHESS: [VintageLevel; 4] = [
        level("1", Move(10)),
        level("2", Move(15)),
        level("3", Move(20)),
        level("4", Move(30)),
    ];
    const SC6: [VintageLevel; 5] = [
        level("1", Move(7)),
        level("2", Move(30)),
        level("3", Move(60)),
        level("4", Move(120)),
        level("5", Move(180)),
    ];
    // Challenger Advanced Chess, measured on the Mini Sensory II after 1. a3,
    // outside its book. Level 6 gave no reply in seven minutes.
    const CAC: [VintageLevel; 5] = [
        level("1", Move(4)),
        level("2", Move(12)),
        level("3", Move(39)),
        level("4", Move(80)),
        level("5", Move(125)),
    ];
    const LV_SCPCHESS: [VintageLevel; 7] = [
        level("1", Move(8)),
        level("2", Move(13)),
        level("3", Move(20)),
        level("7", Move(25)),
        level("4", Move(30)),
        level("16", Move(35)),
        level("12", Move(45)),
    ];
    const LV_SCPCHESSA: [VintageLevel; 6] = [
        level("1", Move(9)),
        level("3", Move(12)),
        level("5", Move(20)),
        level("7", Move(25)),
        level("6", Move(30)),
        level("8", Move(35)),
    ];
    const LV_CH3008: [VintageLevel; 9] = [
        level("a2", Move(5)),
        level("a4", Move(10)),
        level("a7", Move(30)),
        level("b1", Move(60)),
        level("b6", Move(300)),
        level("b7", Move(600)),
        level("c3", Game(5)),
        level("c5", Game(10)),
        level("c8", Game(30)),
    ];
    const LV_MASTER: [VintageLevel; 7] = [
        level("2", Move(5)),
        level("3", Move(8)),
        level("4", Move(35)),
        level("5", Move(60)),
        level("6", Move(105)),
        level("7", Move(180)),
        level("8", Move(450)),
    ];
    const LV_EXCAL: [VintageLevel; 7] = [
        level("0", Move(5)),
        level("2", Move(15)),
        level("3", Move(30)),
        level("7", Move(600)),
        level("4", Moves(60, 60)),
        level("5", Moves(30, 60)),
        level("6", Moves(40, 120)),
    ];
    const LV_BORIS25: [VintageLevel; 5] = [
        level("0", Move(5)),
        level("1", Move(15)),
        level("2", Move(40)),
        level("3", Move(90)),
        level("4", Moves(40, 120)),
    ];
    const LV_MORPHY: [VintageLevel; 8] = [
        level("0", Move(5)),
        level("1", Move(15)),
        level("2", Move(40)),
        level("3", Move(90)),
        level("4", Move(240)),
        level("5", Move(2400)),
        level("7", Moves(30, 60)),
        level("8", Moves(20, 60)),
    ];
    const LV_SANDY: [VintageLevel; 6] = [
        level("1", Move(15)),
        level("2", Move(40)),
        level("3", Move(90)),
        level("4", Move(240)),
        level("7", Moves(30, 60)),
        level("8", Moves(20, 60)),
    ];
    const LV_STEINITZ: [VintageLevel; 8] = [
        level("1", Moves(60, 5)),
        level("2", Moves(60, 15)),
        level("3", Moves(60, 60)),
        level("4", Moves(48, 240)),
        level("5", Moves(16, 240)),
        level("6", Move(60)),
        level("7", Moves(30, 60)),
        level("8", Moves(40, 120)),
    ];
    const LV_CHESS: [VintageLevel; 3] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
    ];
    const LV_CHESS2: [VintageLevel; 4] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(30)),
        level("4", Move(180)),
    ];
    const LV_KBLITZ: [VintageLevel; 11] = [
        level("a3", Move(5)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a7", Move(120)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c6", Game(30)),
        level("b2", Moves(40, 120)),
    ];
    const LV_PRISMA: [VintageLevel; 9] = [
        level("a3", Move(5)),
        level("a4", Move(15)),
        level("a5", Move(30)),
        level("a6", Move(60)),
        level("a8", Move(180)),
        level("c1", Game(5)),
        level("c3", Game(10)),
        level("c6", Game(30)),
        level("c7", Game(60)),
    ];
    const LV_GK2000A: [VintageLevel; 11] = [
        level("d1", Move(5)),
        level("e1", Move(10)),
        level("h1", Move(30)),
        level("b2", Move(60)),
        level("f2", Move(300)),
        level("g2", Move(600)),
        level("a4", Game(5)),
        level("b4", Game(10)),
        level("c4", Game(15)),
        level("e4", Game(30)),
        level("a3", Moves(40, 90)),
    ];
    const LV_GK2100: [VintageLevel; 11] = [
        level("a4", Move(5)),
        level("a5", Move(10)),
        level("a8", Move(30)),
        level("b2", Move(60)),
        level("b6", Move(300)),
        level("b7", Move(600)),
        level("d1", Game(5)),
        level("d2", Game(10)),
        level("d3", Game(15)),
        level("d5", Game(30)),
        level("c1", Moves(40, 90)),
    ];
    const LV_CHESSAC: [VintageLevel; 10] = [
        level("63", Move(5)),
        level("64", Move(10)),
        level("66", Move(30)),
        level("68", Move(60)),
        level("70", Move(180)),
        level("81", Game(5)),
        level("83", Game(10)),
        level("84", Game(15)),
        level("86", Game(30)),
        level("72", Moves(40, 90)),
    ];
    const LV_SAPPHIRE: [VintageLevel; 11] = [
        level("AT 2", Move(5)),
        level("AT 3", Move(10)),
        level("AT 5", Move(30)),
        level("AT 6", Move(60)),
        level("AT 8", Move(180)),
        level("SD 1", Game(3)),
        level("SD 2", Game(5)),
        level("SD 3", Game(10)),
        level("SD 4", Game(15)),
        level("SD 5", Game(30)),
        level("TR 5", Moves(40, 90)),
    ];
    const LV_DIAMOND: [VintageLevel; 11] = [
        level("b2", Move(5)),
        level("b3", Move(10)),
        level("b5", Move(30)),
        level("b6", Move(60)),
        level("b8", Move(180)),
        level("c1", Game(3)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c5", Game(30)),
        level("a5", Moves(40, 90)),
    ];
    const LV_EMERCLP: [VintageLevel; 11] = [
        level("AT 1", Move(5)),
        level("FT 5", Move(10)),
        level("FT 9", Move(30)),
        level("FT 15", Move(60)),
        level("FT 16", Move(90)),
        level("SD 1", Game(3)),
        level("SD 2", Game(5)),
        level("SD 3", Game(10)),
        level("SD 4", Game(15)),
        level("SD 7", Game(30)),
        level("TR 13", Moves(40, 90)),
    ];
    const LV_IVANTO: [VintageLevel; 8] = [
        level("16", Move(10)),
        level("23", Move(30)),
        level("28", Move(60)),
        level("70", Game(5)),
        level("1", Game(10)),
        level("76", Game(15)),
        level("85", Game(60)),
        level("89", Game(120)),
    ];
    // Measured on the Grandmaster ROM.
    const LV_EGRANDMAS: [VintageLevel; 2] = [level("6", Move(1)), level("16", Move(10))];
    const LV_SLEGEND: [VintageLevel; 10] = [
        level("40", Move(5)),
        level("45", Move(10)),
        level("53", Move(30)),
        level("58", Move(60)),
        level("66", Move(180)),
        level("67", Game(2)),
        level("70", Game(5)),
        level("75", Game(10)),
        level("76", Game(15)),
        level("92", Moves(40, 120)),
    ];
    const LV_CPCHESS2: [VintageLevel; 5] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(180)),
        level("6", Move(600)),
    ];
    const LV_PCHESS: [VintageLevel; 4] = [
        level("1", Move(10)),
        level("4", Move(15)),
        level("5", Move(20)),
        level("6", Move(25)),
    ];
    const LV_ELECTRIO: [VintageLevel; 5] = [
        level("2", Move(5)),
        level("3", Move(10)),
        level("4", Move(50)),
        level("5", Move(120)),
        level("6", Move(900)),
    ];
    const LV_MK12: [VintageLevel; 4] = [
        level("4", Move(5)),
        level("5", Move(15)),
        level("6", Move(60)),
        level("7", Move(75)),
    ];
    const LV_PMICRODX: [VintageLevel; 6] = [
        level("1", Move(5)),
        level("2", Move(10)),
        level("3", Move(15)),
        level("4", Move(60)),
        level("6", Move(120)),
        level("8", Move(180)),
    ];
    const LV_SDIAMOND: [VintageLevel; 11] = [
        level("b2", Move(5)),
        level("b3", Move(10)),
        level("b5", Move(30)),
        level("b6", Move(60)),
        level("b8", Move(180)),
        level("c1", Game(3)),
        level("c2", Game(5)),
        level("c3", Game(10)),
        level("c4", Game(15)),
        level("c5", Game(30)),
        level("a5", Moves(40, 90)),
    ];
    const LV_SJUNIOR: [VintageLevel; 4] = [
        level("c1", Move(5)),
        level("c4", Move(10)),
        level("c8", Move(15)),
        level("d8", Move(20)),
    ];
    const LV_SROYAL: [VintageLevel; 3] = [
        level("c1", Move(10)),
        level("c4", Move(30)),
        level("d8", Move(60)),
    ];
    const LV_OSA_MAESTROA: [VintageLevel; 9] = [
        level("e1", Move(5)),
        level("e2", Move(15)),
        level("e3", Move(30)),
        level("e4", Move(60)),
        level("e5", Move(120)),
        level("f3", Moves(40, 120)),
        level("g1", Game(5)),
        level("g4", Game(15)),
        level("g5", Game(30)),
    ];
    const LV_OSA_BFORCE: [VintageLevel; 1] = [level("e1", Move(5))];
    const LV_OSA_SPARC: [VintageLevel; 9] = [
        level("e1", Move(5)),
        level("e3", Move(15)),
        level("e4", Move(30)),
        level("e5", Move(60)),
        level("e6", Move(120)),
        level("f3", Moves(40, 120)),
        level("g1", Game(5)),
        level("g3", Game(15)),
        level("g5", Game(30)),
    ];
    match program {
        "microchess" => &MICROCHESS,
        "sargon25" => &SARGON25,
        "sargon35" => &SARGON35,
        "arbv2" => &SARGON40,
        "gms30" => &GMS30,
        "gms40" => &GMS40,
        "glasgow" => &GLASGOW,
        "amsterd" | "amsterdg" | "dallas16" | "dallas16g" | "dallas32" | "dallas32a" => &LANG,
        "roma16" | "roma16g" | "roma32" => &ROMA,
        "fexcela" => &FEXCELA,
        "fexcel12" | "fexcel12a" => &FEXCEL12,
        // The 1987 Excellence's levels are the Par Excellence's (measured alike), and the
        // Granit S's.
        "fexcel" | "fexcelp" | "granits" => &FEXCELP,
        // The Constellations' and Super Sensor IV's paces are taken as the Super Constellation's.
        "supercon" | "const" | "const36" | "constq" | "ssensor4" => &SUPERCON,
        "rebel5" => &REBEL5,
        "mm4" => &MM4,
        "mm5" => &MM5,
        "const36a" => &QUATTRO36,
        "sexperta" | "sexperta1" | "sexperta2" | "sexpertb" | "sexpertc" | "sexpertc1"
        | "sexpertc2" | "sfortea" | "sfortea1" | "sfortea2" | "sforteb" | "sfortec"
        | "sfortec1" => &SEXPERT,
        "cexpert" => &CEXPERT,
        "cfortea" | "cfortea1" | "cforteb" | "cforteb1" => &CFORTE,
        "sdtor" | "sdtora" | "sgalaxy" | "sgalaxya" | "scmder" => &SPHINX,
        "sgalaxyb" => &GALAXY103,
        "y532xl" => &Y532XL,
        "mondial" => &MONDIAL,
        "bup" | "bupa" | "bupb" | "bupp" => &BUP,
        "mm2" | "mm2a" | "mm2b" | "mm2c" | "mm2d" | "mm2e" | "mm2f" => &MM2,
        "mm2nona" => &NONA,
        "smondial" | "smondialab" | "smondialb" => &SMONDIAL,
        "rebel5a" | "rebel5b" => &REBEL5V,
        "mm4a" | "mm4b" | "mm4tk" => &MM4V,
        "montec" | "monteca" => &MONTEC,
        "mondial2" => &MONDIAL2,
        "mega4" | "mega4a" => &MEGA4,
        "smondial2" | "montec4" | "montec4le" => &SMONDIAL2,
        "academy" | "academyg" | "academyga" | "academygb" | "academyd" | "academytt"
        | "polgara" | "polgar" | "polgar10" | "polgar101" => &POLGAR,
        "mm4rebel" => &MM4REBEL,
        "mm5a" => &MM5V,
        "milano" | "milanoa" | "nshort" | "milano10" | "milanoa10" | "nshort10" | "nshort20" => {
            &MILANO
        }
        "modena" | "modenaa" | "modenab" => &MODENA,
        "fcc20" | "fcc36" | "fcc10" | "fcc15" => &CHESSCARD,
        "bup25" => &BUP25,
        "lyon16" | "lyon16a" | "lyon32" | "lyon32t" | "lyon32t8" | "van16" | "van32" | "van32t"
        | "van32t8" | "berl32t8p" | "berl16" | "berl16a" | "gen32" | "gen32a" | "berlinp"
        | "lond16" | "lond32" | "lond32t" | "lond32t8" | "gen32l" | "berl16l" | "berlinpl"
        | "berl16_oc" | "berl16a_oc" | "berl16l_oc" | "lyon32_oc" | "van32_oc" | "lond32_oc"
        | "gen32_oc" | "gen32a_oc" | "gen32l_oc" => &LYON,
        "alm16" | "port16" | "port32" | "port32a" | "port32b" | "port32t" | "port32_oc"
        | "port32a_oc" | "port32b_oc" => &PORTOROSE,
        "roma2" => &ROMA2,
        "montreal" => &MONTREAL,
        "mondl68k" => &MONDL68K,
        "fex68k" | "fex68ka" | "fex68kb" | "fdes2000d" | "fdes2100d" | "fdes2100da"
        | "fex68km2" | "fex68km2a" | "fex68km3" | "fex68km3a" | "fex68km3b" | "feagv4"
        | "feagv2" | "feagv3" | "feagv6" | "feagv6_oc" | "feagv7a_oc" | "feagv7c_oc" | "feagv9"
        | "feagv9_oc" | "feagv9a" | "feagv9a_oc" | "feagv9b" | "feagv9b_oc" | "feagv9c"
        | "feagv9c_oc" | "feagv4a" | "feagv4b" | "feagv5" | "feagv7" | "feagv7a" | "feagv7b"
        | "feagv7c" | "fdes2265" | "fdes2265a" | "fex68km4" | "fex68km4a" | "feagv10"
        | "fdes2325" | "feagv11" => &FID68K,
        "premiere" => &PREMIERE,
        "diablo68" | "diablo68a" | "diablo68b" | "diablo68c" | "scorpio68" => &DIABLO,
        "sphinx40" => &SPHINX40,
        "chmate" => &CHMATE,
        "prodigy" => &PRODIGY,
        "stratos" | "stratosa" | "tking" | "tkingx" | "tkinga" | "tkingb" | "simultano"
        | "simultanoa" => &STRATOS,
        "cc2150" => &CC2150,
        "corona" | "coronax" | "coronaa" | "coronab" => &CORONA,
        "sstar28k" => &SSTAR28K,
        "tstar432" | "tstar432a" | "tstar432b" => &TSTAR432,
        "prschess" => &PRSCHESS,
        "schess" => &SCHESS,
        "compan" => &COMPAN,
        "ccmk5" | "ccmk6" => &MARK5,
        "ssystem3" | "ssystem4" => &SSYSTEM3,
        "intchess" => &INTCHESS,
        "conc" | "conca" => &CONC,
        "concgla" => &CONCGLA,
        "concglap" | "concglapa" | "concams" | "concams5" | "concams8" | "concvicp" => &PLYMATE,
        "cncchess2" | "cncchess2x" => &CONIC,
        "cncchess3" => &KORCHNOI,
        "fpres" | "fpresa" | "fpresb" | "fpresc" | "fpresd" | "fprese" | "feas" | "fpresbu"
        | "feasbu" | "feasbua" | "fpresgla" | "feasgla" | "feasglaa" | "feasglab" | "feasx" => {
            &ELITE
        }
        "csc" | "csce" | "cscet" => &CSC,
        "super9cc" => &SUPER9,
        "fscc9" | "fscc9b" | "fscc9c" | "fscc9ps" => &SENSORY9,
        "fscc12a" | "felega" | "felega1" | "felega2" | "felega3" => &SENSORY12,
        "fexceld" | "fexcelv" => &EXCELD,
        "fexcelpa" => &PAREXC2,
        "feag" | "feagpriv" | "feag2100" | "feag2100a" => &ELITEAG,
        "feleg" | "fscc12" => &SENSORY12B,
        "chesstera" | "chesster" | "kishona" | "kishon" => &CHESSTER,
        "compan2" | "expchess" => &COMPAN2,
        "turbo16k" | "t1850" => &TURBO16K,
        "leonardob" | "leonardoa" | "leonardo" | "turbos24k" => &LEONARDO,
        "galileo" => &GALILEO,
        "conquist" => &CONQUIST,
        "renaissa" | "renaissab" => &RENAISSANCE,
        "renaissaa" => &RENAISSANCE2,
        "constjr" => &CONSTJR,
        "nprimo" | "supremo" | "beluga" | "nsnova" | "nsnovaa" => &PRIMO,
        "nvip" | "nsvip" | "nsvipa" | "nsvipb" | "nsvipc" => &VIP,
        "accord" => &ACCORD,
        "mentor16" => &MENTOR16,
        "enterp" => &ENTERP,
        "senterp" | "senterpc" => &SENTERP,
        "scprof" => &SCPROF,
        "y301xl" => &Y301XL,
        "y416xl" => &Y416XL,
        "europa" => &EUROPA,
        "triomphe" => &TRIOMPHE,
        "boris" | "borisdpl" => &BORIS,
        "borisa" => &BORISA,
        "cmpchess" | "ccmk1" => &COMPUCHESS,
        "cmpchess2" => &COMPUCHESS2,
        "cncchess" => &CNCCHESS,
        "ccdelta1" => &BORISD1,
        "chesstrv" => &TRAVELER,
        "chesstrvi" => &TRAVELERI,
        "cp2000" | "exechess" => &CP2000,
        "tchess" => &TRYOM,
        "mchess" => &MCHESS,
        "nmicro" => &NMICRO,
        "nmicro2" => &MICRO2,
        "mephisto" | "mephistoa" | "mephisto1x" | "mephistoj" => &MEPH1,
        "mephisto2" | "mephisto2a" | "mephisto2b" | "mephistoe2" | "mephistoe2a"
        | "mephistoe2o" | "mmirage" => &MEPH2,
        "mephisto3" | "mephisto3a" | "mephisto3b" | "mephisto3c" | "mephisto3d" | "mm1"
        | "mm1a" => &MEPH3,
        "classic" | "classica" | "gambitv" => &CLASSIC,
        "miniscc" => &MINISCC,
        "miniscco" => &MINISCCO,
        "cac_z8" => &CAC_Z8,
        "cbo_z8" => &CBO_Z8,
        "feldo" => &FELDO,
        "im01" => &IM01,
        "im01t" => &IM01T,
        "im05" => &IM05,
        "debutm" => &DEBUTM,
        "chesskng" => &CHESSKNG,
        "cc1" | "cc1x" => &CC1,
        "cc3" => &CC3,
        "cc10" | "cc10a" => &CC10,
        "cc10c" => &CC10C,
        "cc7" | "cc7a" => &CC7,
        "vcc" | "vcca" | "avcc" | "vsc" => &VCC,
        "fscc8" => &SCC8,
        "sc2" | "sc2a" => &SC2,
        "regence" => &REGENCE,
        "chessmst" | "chessmsta" => &CHESSMST,
        "chessmstdm" => &CHESSMSTDM,
        "slc1" | "slc1a" => &SLC1,
        "lc80e" => &LC80E,
        "poly880s" => &POLY880S,
        "ch2001" => &CH2001,
        "savant" | "savant2" => &SAVANT,
        "robotadv" => &ROBOTADV,
        "avrmax" | "avrmaxg" | "atm18mcc" | "cc2schach" => &AVRMAX,
        "smchess" => &SMCHESS,
        "tschess" => &TSCHESS,
        "strong" | "csss" | "hmss" => &SCHESS,
        "compan3" => &TURBO16K,
        "tmate" => &CONQUIST,
        "fscc6" => &SC6,
        "cac" => &CAC,
        "scpchess" => &LV_SCPCHESS,
        "scpchessa" => &LV_SCPCHESSA,
        "ch3008" => &LV_CH3008,
        "master" => &LV_MASTER,
        "excal" | "excaltm" => &LV_EXCAL,
        "boris25" => &LV_BORIS25,
        "morphy" => &LV_MORPHY,
        "sandy" => &LV_SANDY,
        "steinitz" => &LV_STEINITZ,
        "chess" => &LV_CHESS,
        "chess2" => &LV_CHESS2,
        "kblitz" | "kblitza" | "kblitzx" | "kblitzxa" => &LV_KBLITZ,
        "prisma" => &LV_PRISMA,
        "gk2000a" | "gk2000" => &LV_GK2000A,
        "gk2100" | "centurion" | "cougar" | "tatraina" | "tatrain" | "mm6" => &LV_GK2100,
        "chessac" | "schachak" => &LV_CHESSAC,
        "sapphire" | "sapphire2" => &LV_SAPPHIRE,
        "diamond" | "diamond2" | "zircon2" => &LV_DIAMOND,
        "emerclp" | "obsidian" => &LV_EMERCLP,
        "ivanto" | "ivant" | "igor" => &LV_IVANTO,
        "egrandmas" => &LV_EGRANDMAS,
        "slegend" | "kchala" | "kchal" | "regency" => &LV_SLEGEND,
        "cpchess2" => &LV_CPCHESS2,
        "pchess" => &LV_PCHESS,
        "electrio" => &LV_ELECTRIO,
        "mk12" => &LV_MK12,
        "pmicrodx" => &LV_PMICRODX,
        "sdiamond" | "ssapphire" => &LV_SDIAMOND,
        "sjunior" => &LV_SJUNIOR,
        "sroyal" | "granada" | "supra" => &LV_SROYAL,
        "osa_maestroa" | "osa_maestro" | "osa_maestroa2" | "osa_maestrob1" | "osa_maestrob2"
        | "osa_maestrob3" | "osa_maestroc1" | "osa_maestroc2" | "osa_maestroc3"
        | "osa_maestrod2" | "osa_maestrodp" | "osa_maestrodpp" | "osa_analystb"
        | "osa_analystc1" | "osa_analystc2" | "osa_analystc3" | "osa_analystd1" | "osa_analyst"
        | "osa_analystdp" | "osa_analystdpp" => &LV_OSA_MAESTROA,
        "osa_bforce" => &LV_OSA_BFORCE,
        "osa_sparc" | "osa_sparc512a" => &LV_OSA_SPARC,
        "risc2500" | "risc2500a" | "montreux" => &SAITEK_DEFAULT,
        "tascr30" | "tascr30a" | "tascr30b" | "tascr30g" | "tascr40" | "tascr40a" | "tascr40b"
        | "tascr40g" | "mrisc" | "mrisca" | "mrisc2" => &ARM_DEFAULT,
        _ => &[],
    }
}

/// The level a vintage program starts at (1 is its first): MicroChess as loaded, its strongest;
/// the machines at a few seconds a move.
pub fn default_vintage_level(program: &str) -> u8 {
    match program {
        "microchess" => 3,
        _ => 1,
    }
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
            language: "en".to_string(),
            book: Some(DEFAULT_BOOK.to_string()),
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
            time_in_bar: true,
            time_format: TimeFormat::Auto,
        }
    }
}

/// The modes kept in the file, by name: the others do not exist yet.
pub(crate) const SAVED_MODES: [(Mode, &str); 6] = [
    (Mode::Normal, "normal"),
    (Mode::Brain, "brain"),
    (Mode::Analysis, "analysis"),
    (Mode::Kibitz, "kibitz"),
    (Mode::Observe, "observe"),
    (Mode::Ponder, "ponder"),
];

pub(crate) fn mode_name(mode: Mode) -> &'static str {
    SAVED_MODES
        .iter()
        .find(|(m, _)| *m == mode)
        .map_or("normal", |(_, name)| name)
}

fn opponent_name(o: Opponent) -> &'static str {
    match o {
        Opponent::HumanLike => "human-like",
        Opponent::Strong => "strong",
        Opponent::Vintage => "vintage",
    }
}

fn color_name(c: ColorChoice) -> &'static str {
    match c {
        ColorChoice::White => "white",
        ColorChoice::Black => "black",
        ColorChoice::Random => "random",
    }
}

fn sound_name(s: SoundLevel) -> &'static str {
    match s {
        SoundLevel::Off => "off",
        SoundLevel::Essential => "essential",
        SoundLevel::All => "all",
    }
}

/// A list of vintage programs in the file: the programs of [`VINTAGE`] it names, each once, in
/// its order (a name the catalogue no longer has is left out); `None` if it is not a list of
/// names.
fn vintage_list(value: &toml::Value) -> Option<Vec<String>> {
    let mut list: Vec<String> = Vec::new();
    for name in value.as_array()? {
        let name = name.as_str()?;
        if VINTAGE.contains(&name) && !list.iter().any(|n| n == name) {
            list.push(name.to_string());
        }
    }
    Some(list)
}

/// A list of names as the file writes it: `["rebel5", "mm4"]`.
fn toml_list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    format!("[{}]", quoted.join(", "))
}

impl Preferences {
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

    /// Reads the file's text. Returns the preferences and the problems found, if any.
    #[expect(clippy::too_many_lines, reason = "to be split by #281 and #282")]
    pub fn from_toml(text: &str) -> (Preferences, Vec<String>) {
        let mut prefs = Preferences::default();
        let mut problems = Vec::new();
        let table = readable(text, &mut problems);
        let value = |section: &str, key: &str| table.get(section).and_then(|s| s.get(key)).cloned();
        let mut wrong = |section: &str, key: &str, v: &toml::Value| {
            problems.push(format!(
                "{PATH}: [{section}] {key} = {v} is not valid, default kept"
            ));
        };

        if let Some(v) = value("game", "opponent") {
            match v.as_str() {
                Some("human-like") => prefs.opponent = Opponent::HumanLike,
                Some("strong") => prefs.opponent = Opponent::Strong,
                Some("vintage") => prefs.opponent = Opponent::Vintage,
                _ => wrong("game", "opponent", &v),
            }
        }
        if let Some(v) = value("game", "vintage") {
            match v.as_str() {
                Some(name) if VINTAGE.contains(&name) => prefs.vintage = name.to_string(),
                _ => wrong("game", "vintage", &v),
            }
        }
        if let Some(v) = value("game", "vintage_level") {
            match v.as_integer().and_then(|n| u8::try_from(n).ok()) {
                Some(n) if n >= 1 => prefs.vintage_level = n,
                _ => wrong("game", "vintage_level", &v),
            }
        }
        if let Some(v) = value("game", "vintage_module") {
            match v.as_str() {
                Some(name)
                    if !name.is_empty()
                        && name.len() <= 32
                        && name
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_') =>
                {
                    prefs.vintage_module = name.to_string();
                }
                _ => wrong("game", "vintage_module", &v),
            }
        }
        if let Some(v) = value("game", "vintage_speed") {
            match [VintageSpeed::Live, VintageSpeed::Real, VintageSpeed::Fast]
                .into_iter()
                .find(|speed| Some(speed.name()) == v.as_str())
            {
                Some(speed) => prefs.vintage_speed = speed,
                None => wrong("game", "vintage_speed", &v),
            }
        }
        if let Some(v) = value("game", "vintage_recent") {
            match vintage_list(&v) {
                Some(mut list) => {
                    list.truncate(VINTAGE_RECENT);
                    prefs.vintage_recent = list;
                }
                None => wrong("game", "vintage_recent", &v),
            }
        }
        if let Some(v) = value("game", "vintage_favourites") {
            match vintage_list(&v) {
                Some(list) => prefs.vintage_favourites = list,
                None => wrong("game", "vintage_favourites", &v),
            }
        }
        if let Some(v) = value("game", "elo") {
            match v.as_integer().and_then(|e| u32::try_from(e).ok()) {
                Some(elo) if (ELO_MIN..=ELO_MAX).contains(&elo) => prefs.elo = elo,
                _ => wrong("game", "elo", &v),
            }
        }
        if let Some(v) = value("game", "color") {
            match v.as_str() {
                Some("white") => prefs.color = ColorChoice::White,
                Some("black") => prefs.color = ColorChoice::Black,
                Some("random") => prefs.color = ColorChoice::Random,
                _ => wrong("game", "color", &v),
            }
        }
        if let Some(v) = value("game", "time") {
            match v.as_str().and_then(Cadence::parse) {
                Some(cadence) => prefs.cadence = cadence,
                _ => wrong("game", "time", &v),
            }
        }
        if let Some(v) = value("game", "maia_follows") {
            let over = v.as_integer().and_then(|n| i32::try_from(n).ok());
            match (v.as_str(), over) {
                (Some("no"), _) => prefs.maia_follows = None,
                (_, Some(over)) if (-FARTHEST..=FARTHEST).contains(&over) => {
                    prefs.maia_follows = Some(over);
                }
                _ => wrong("game", "maia_follows", &v),
            }
        }
        if let Some(v) = value("game", "custom_times") {
            let times: Option<Vec<Cadence>> = v.as_array().and_then(|list| {
                list.iter()
                    .map(|time| time.as_str().and_then(Cadence::parse))
                    .collect()
            });
            match times {
                Some(times) => {
                    for time in times {
                        prefs.custom_times[time.mode()] = Some(time);
                    }
                }
                None => wrong("game", "custom_times", &v),
            }
        }
        if let Some(v) = value("game", "mode") {
            match SAVED_MODES
                .iter()
                .find(|(_, name)| Some(*name) == v.as_str())
            {
                Some(&(mode, _)) => prefs.mode = mode,
                None => wrong("game", "mode", &v),
            }
        }
        if let Some(v) = value("game", "player_elo") {
            match (
                v.as_str(),
                v.as_integer().and_then(|e| u32::try_from(e).ok()),
            ) {
                (Some("auto"), _) => prefs.player_elo = None,
                (_, Some(elo)) if (ELO_MIN..=ELO_MAX).contains(&elo) => {
                    prefs.player_elo = Some(elo);
                }
                _ => wrong("game", "player_elo", &v),
            }
        }
        if let Some(v) = value("game", "tutor") {
            match TutorLevel::ALL
                .into_iter()
                .find(|level| Some(level.name()) == v.as_str())
            {
                Some(level) => prefs.tutor = level,
                None => wrong("game", "tutor", &v),
            }
        }
        if let (Some(id), Some(name)) = (value("computer", "id"), value("computer", "name")) {
            match (id.as_str(), name.as_str()) {
                (Some(id), Some(name)) if !id.is_empty() => {
                    prefs.computer = Some((id.to_string(), name.to_string()));
                }
                (Some(""), _) => prefs.computer = None,
                _ => wrong("computer", "id", &id),
            }
        }
        if let Some(v) = value("game", "human_time") {
            match v.as_bool() {
                Some(on) => prefs.human_time = on,
                None => wrong("game", "human_time", &v),
            }
        }
        if let Some(v) = value("game", "book") {
            match v.as_str() {
                Some("none" | "") => prefs.book = None,
                Some(name) if !name.contains('/') && !name.contains("..") => {
                    prefs.book = Some(name.to_string());
                }
                _ => wrong("game", "book", &v),
            }
        }
        if let Some(v) = value("sound", "level") {
            match v.as_str() {
                Some("off") => prefs.sound = SoundLevel::Off,
                Some("essential") => prefs.sound = SoundLevel::Essential,
                Some("all") => prefs.sound = SoundLevel::All,
                _ => wrong("sound", "level", &v),
            }
        }
        if let Some(v) = value("online", "rated") {
            match v.as_bool() {
                Some(rated) => prefs.online_rated = rated,
                None => wrong("online", "rated", &v),
            }
        }
        if let Some(v) = value("online", "ai_level") {
            match v.as_integer().and_then(|l| u8::try_from(l).ok()) {
                Some(level) if AI_LEVELS.contains(&level) => prefs.ai_level = level,
                _ => wrong("online", "ai_level", &v),
            }
        }
        if let Some(v) = value("sound", "voice") {
            match v.as_str() {
                Some("off" | "") => prefs.voice = None,
                Some(name) if !name.contains('/') && !name.contains("..") => {
                    prefs.voice = Some(name.to_string());
                }
                _ => wrong("sound", "voice", &v),
            }
        }
        if let Some(v) = value("sound", "speak") {
            match v.as_str() {
                Some("opponent") => prefs.speak = Speak::Opponent,
                Some("both") => prefs.speak = Speak::Both,
                _ => wrong("sound", "speak", &v),
            }
        }
        // A zone another device may offer: kept, and said.
        let mut unknown_zone = None;
        if let Some(v) = value("device", "time_zone") {
            match v.as_str() {
                Some(name)
                    if !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_graphic() && c != '"') =>
                {
                    if crate::zones::find(name).is_none() {
                        unknown_zone = Some(format!(
                            "{PATH}: [device] time_zone = {v} is not a zone of this device: \
                             {}'s time is shown, the name kept",
                            crate::zones::DEFAULT
                        ));
                    }
                    prefs.time_zone = name.to_string();
                }
                _ => wrong("device", "time_zone", &v),
            }
        }
        for (key, delay) in [
            ("clock_at_rest", &mut prefs.clock_at_rest),
            ("screen_off", &mut prefs.screen_off),
        ] {
            let Some(v) = value("device", key) else {
                continue;
            };
            match (
                v.as_str(),
                v.as_integer().and_then(|m| u8::try_from(m).ok()),
            ) {
                (Some("never"), _) => *delay = None,
                (_, Some(minutes)) if (1..=60).contains(&minutes) => *delay = Some(minutes),
                _ => wrong("device", key, &v),
            }
        }
        if let Some(v) = value("device", "time_in_bar") {
            match v.as_bool() {
                Some(on) => prefs.time_in_bar = on,
                None => wrong("device", "time_in_bar", &v),
            }
        }
        if let Some(v) = value("device", "time_format") {
            let name = v
                .as_str()
                .map(str::to_string)
                .or_else(|| v.as_integer().map(|n| n.to_string()));
            match [TimeFormat::Auto, TimeFormat::H24, TimeFormat::H12]
                .into_iter()
                .find(|format| name.as_deref() == Some(format.name()))
            {
                Some(format) => prefs.time_format = format,
                None => wrong("device", "time_format", &v),
            }
        }
        if let Some(v) = value("ui", "language") {
            match v.as_str() {
                Some(lang) if !lang.is_empty() => prefs.language = lang.to_string(),
                _ => wrong("ui", "language", &v),
            }
        }
        problems.extend(unknown_zone);
        (prefs, problems)
    }

    /// The file's text, with a comment for each value.
    pub fn to_toml(&self) -> String {
        format!(
            "# FemtoChess settings. A wrong value falls back to its default.\n\
             \n\
             [game]\n\
             opponent = \"{}\"  # human-like | strong | vintage\n\
             vintage = {}  # turochamp | microchess | a machine's MAME set, with its ROM (rebel5, supercon, amsterd…)\n\
             vintage_level = {}  # its level, 1 the quickest\n\
             vintage_module = {}  # auto | none | compatible cartridge set (hg170, egr2…)\n\
             vintage_speed = \"{}\"  # live (on during your turn too, as the original) | real (real time) | fast\n\
             vintage_recent = {}  # the vintage programs chosen last, the latest first\n\
             vintage_favourites = {}  # the vintage programs starred in the picker\n\
             elo = {}  # {ELO_MIN} to {ELO_MAX}\n\
             maia_follows = {}  # Maia's elo is yours and this much more (-{FARTHEST} to {FARTHEST}); \"no\": as set\n\
             player_elo = {}  # yours, {ELO_MIN} to {ELO_MAX}; \"auto\": your Lichess rating, else by your games\n\
             color = \"{}\"  # white | black | random\n\
             time = \"{}\"  # 15+10 | 40/90/30+30 (moves/minutes/then minutes+s) | 10s | ~10s (on average) | depth 10 | nodes 500\n\
             custom_times = {}  # your own, one of each kind\n\
             book = {}  # a file of books/engine/, or none\n\
             human_time = {}  # Maia takes a human's time over its moves\n\
             mode = \"{}\"  # normal | brain (Gaia thinks on your time) | analysis | kibitz | observe | ponder (Gaia watches)\n\
             tutor = \"{}\"  # off | mistakes (? and ?? stop the game; the saved game annotated) | players (and what players of your rating play)\n\
             \n\
             [sound]\n\
             level = \"{}\"  # off | essential | all\n\
             voice = {}  # a voice of voices/ (en-al, nl-dirkjan…), or off\n\
             speak = \"{}\"  # opponent | both: whose moves the voice says\n\
             \n\
             [computer]  # the engine of a computer of the network (femtochess-bridge), in Gaia's place\n\
             id = {}  # its bridge's id, empty: the board's own engine\n\
             name = {}\n\
             \n\
             [online]\n\
             rated = {}  # Lichess games count for the ratings\n\
             ai_level = {}  # the Lichess AI, 1 to 8\n\
             \n\
             [device]\n\
             time_zone = {}  # Europe/Paris, America/New_York…: the time shown and the games' dates\n\
             clock_at_rest = {}  # minutes without a touch or a move, out of a game, before the clock shows; \"never\"\n\
             screen_off = {}  # minutes idle before the screen turns off (1 to 60), or \"never\"\n\
             time_in_bar = {}  # the time and the date in the top bar\n\
             time_format = \"{}\"  # auto (as the language) | 24 | 12\n\
             \n\
             [ui]\n\
             language = {}  # en | fr | de | nl | es | it\n",
            opponent_name(self.opponent),
            quoted(&self.vintage),
            self.vintage_level,
            quoted(&self.vintage_module),
            self.vintage_speed.name(),
            toml_list(&self.vintage_recent),
            toml_list(&self.vintage_favourites),
            self.elo,
            self.maia_follows
                .map_or("\"no\"".to_string(), |over| over.to_string()),
            self.player_elo
                .map_or("\"auto\"".to_string(), |e| e.to_string()),
            color_name(self.color),
            self.cadence.text(),
            toml_list(
                &self
                    .custom_times
                    .iter()
                    .flatten()
                    .map(Cadence::text)
                    .collect::<Vec<_>>()
            ),
            quoted(self.book.as_deref().unwrap_or("none")),
            self.human_time,
            mode_name(self.mode),
            self.tutor.name(),
            sound_name(self.sound),
            quoted(self.voice.as_deref().unwrap_or("off")),
            match self.speak {
                Speak::Opponent => "opponent",
                Speak::Both => "both",
            },
            quoted(self.computer.as_ref().map_or("", |c| &c.0)),
            quoted(self.computer.as_ref().map_or("", |c| &c.1)),
            self.online_rated,
            self.ai_level,
            quoted(&self.time_zone),
            self.clock_at_rest
                .map_or("\"never\"".to_string(), |m| m.to_string()),
            self.screen_off
                .map_or("\"never\"".to_string(), |m| m.to_string()),
            self.time_in_bar,
            self.time_format.name(),
            quoted(&self.language),
        )
    }
}

/// A TOML string, whatever it holds.
fn quoted(text: &str) -> String {
    toml::Value::from(text).to_string()
}

/// The file's values. A line that is not TOML is told in `problems` and left out, so that it does
/// not cost the player every other setting.
fn readable(text: &str, problems: &mut Vec<String>) -> toml::Table {
    let mut lines: Vec<&str> = text.lines().collect();
    loop {
        let text = lines.join("\n");
        let error = match text.parse::<toml::Table>() {
            Ok(table) => return table,
            Err(error) => error,
        };
        let at = error.span().map_or(0, |span| span.start.min(text.len()));
        let line = text.as_bytes()[..at]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        problems.push(format!("{PATH}: line {}: {}", line + 1, error.message()));
        // Emptied, not removed: the next problem's line number stays right.
        match lines.get_mut(line) {
            Some(bad) if !bad.is_empty() => *bad = "",
            _ => return toml::Table::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever a name holds, the file written is read back.
    #[test]
    fn any_text_survives_the_file() {
        for text in [
            r#"a "quoted" name"#,
            r"back\slash",
            "it's",
            "é ü 象",
            "tab\tline\nend",
            "#",
        ] {
            let prefs = Preferences {
                book: Some(text.into()),
                voice: Some(text.into()),
                computer: Some((text.into(), text.into())),
                language: text.into(),
                ..Preferences::default()
            };
            let (read, problems) = Preferences::from_toml(&prefs.to_toml());
            assert!(problems.is_empty(), "{text:?}: {problems:?}");
            assert_eq!(read, prefs, "{text:?}");
        }
        let prefs = Preferences {
            time_zone: r"Odd\Zone".into(),
            ..Preferences::default()
        };
        let (read, _) = Preferences::from_toml(&prefs.to_toml());
        assert_eq!(read.time_zone, prefs.time_zone);
    }

    /// A line that is not TOML loses its own setting, not the others.
    #[test]
    fn an_unreadable_line_costs_no_other_setting() {
        let text = Preferences {
            elo: 1900,
            language: "fr".into(),
            ..Preferences::default()
        }
        .to_toml();
        let book = text
            .lines()
            .position(|l| l.starts_with("book"))
            .expect("book");
        let mut lines: Vec<&str> = text.lines().collect();
        lines[book] = r#"book = "My "best" book.bin""#;
        let (read, problems) = Preferences::from_toml(&lines.join("\n"));
        assert_eq!((read.elo, read.language.as_str()), (1900, "fr"));
        assert_eq!(read.book, Preferences::default().book);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains(&format!("line {}", book + 1)),
            "{problems:?}"
        );
        // Not TOML at all: the defaults, and an end.
        let (read, problems) = Preferences::from_toml("\0\0[[[\n===\n\"");
        assert_eq!(read, Preferences::default());
        assert!(!problems.is_empty());
    }

    #[test]
    fn round_trips() {
        let prefs = Preferences {
            opponent: Opponent::HumanLike,
            vintage: "microchess".into(),
            vintage_level: 2,
            vintage_module: "hg170".into(),
            vintage_speed: VintageSpeed::Real,
            vintage_recent: vec!["microchess".into(), "mm4".into(), "rebel5".into()],
            vintage_favourites: vec!["sexpertc".into()],
            elo: 1100,
            color: ColorChoice::Random,
            cadence: Cadence::tournament(40, 90, 30, 30),
            maia_follows: Some(-100),
            custom_times: [
                Some(Cadence::Game(TimeControl::fischer(25, 10))),
                Some(Cadence::tournament(40, 75, 15, 30)),
                Some(Cadence::MoveAverage(Duration::from_secs(45))),
                None,
                Some(Cadence::Nodes(5000)),
            ],
            sound: SoundLevel::All,
            voice: Some("fr-f".into()),
            speak: Speak::Both,
            language: "fr".into(),
            book: Some("performance.bin".into()),
            human_time: false,
            online_rated: true,
            ai_level: 6,
            mode: Mode::Kibitz,
            player_elo: Some(1650),
            tutor: TutorLevel::Players,
            computer: Some(("b1d9e".into(), "Study PC".into())),
            time_zone: "America/Santiago".into(),
            clock_at_rest: None,
            screen_off: Some(30),
            time_in_bar: false,
            time_format: TimeFormat::H12,
        };
        let (read, problems) = Preferences::from_toml(&prefs.to_toml());
        assert_eq!(read, prefs);
        assert!(problems.is_empty());
    }

    #[test]
    fn a_wrong_value_keeps_only_its_default() {
        let text =
            "[game]\nelo = 9000\ncolor = \"black\"\ntime = \"fast\"\n[sound]\nlevel = \"loud\"\n";
        let (prefs, problems) = Preferences::from_toml(text);
        assert_eq!(prefs.elo, 1500);
        assert_eq!(prefs.color, ColorChoice::Black);
        assert_eq!(prefs.cadence, game(15, 10));
        assert_eq!(prefs.sound, SoundLevel::Essential);
        assert_eq!(problems.len(), 3);

        let (prefs, problems) = Preferences::from_toml("not toml [");
        assert_eq!(prefs, Preferences::default());
        assert_eq!(problems.len(), 1);
    }

    /// A vintage machine is live by default; a speed the file names, else the default kept and
    /// reported. The settings' row turns them in turn, each with its engines' option.
    #[test]
    fn reads_the_vintage_speed() {
        assert_eq!(Preferences::default().vintage_speed, VintageSpeed::Live);
        let (prefs, problems) = Preferences::from_toml("[game]\nvintage_speed = \"fast\"\n");
        assert_eq!(prefs.vintage_speed, VintageSpeed::Fast);
        assert!(problems.is_empty());
        let (prefs, problems) = Preferences::from_toml("[game]\nvintage_speed = \"slow\"\n");
        assert_eq!(prefs.vintage_speed, VintageSpeed::Live);
        assert_eq!(problems.len(), 1);
        let turns = [VintageSpeed::Real, VintageSpeed::Fast, VintageSpeed::Live];
        let mut speed = VintageSpeed::Live;
        for (next, option) in turns.into_iter().zip(["real", "off", "live"]) {
            speed = speed.next();
            assert_eq!((speed, speed.option()), (next, option));
        }
    }

    /// The tutor is off by default, as PicoChess's; a level the file names, else the default
    /// kept and reported.
    #[test]
    fn reads_the_tutor_level() {
        assert_eq!(Preferences::default().tutor, TutorLevel::Off);
        let (prefs, problems) = Preferences::from_toml("[game]\ntutor = \"mistakes\"\n");
        assert_eq!((prefs.tutor, problems.len()), (TutorLevel::Mistakes, 0));
        let (prefs, problems) = Preferences::from_toml("[game]\ntutor = \"coach\"\n");
        assert_eq!((prefs.tutor, problems.len()), (TutorLevel::Off, 1));
    }

    /// The vintage programs' lists keep the programs the catalogue has, each once, the recent
    /// ones six at most; a value that is not a list of names is reported.
    #[test]
    fn reads_the_vintage_lists() {
        let text = "[game]\n\
                    vintage_recent = [\"mm4\", \"nonesuch\", \"mm4\", \"rebel5\", \"mm5\", \
                    \"supercon\", \"amsterd\", \"roma16\", \"dallas16\"]\n\
                    vintage_favourites = \"mm4\"\n";
        let (prefs, problems) = Preferences::from_toml(text);
        assert_eq!(
            prefs.vintage_recent,
            ["mm4", "rebel5", "mm5", "supercon", "amsterd", "roma16"]
        );
        assert!(prefs.vintage_favourites.is_empty());
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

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

    /// The device's time: Europe/Paris, the clock at rest after 2 minutes, the time in the top bar,
    /// as the language writes it, by default; each value as read, a zone the device does not
    /// offer kept (and reported), a wrong value reported with its default kept.
    #[test]
    fn reads_the_time_settings() {
        let prefs = Preferences::default();
        assert_eq!(
            (
                prefs.time_zone.as_str(),
                prefs.clock_at_rest,
                prefs.time_in_bar,
                prefs.time_format
            ),
            ("Europe/Paris", Some(2), true, TimeFormat::Auto)
        );
        let text = "[device]\ntime_zone = \"Asia/Kolkata\"\nclock_at_rest = \"never\"\n\
                    time_in_bar = false\ntime_format = 12\n";
        let (prefs, problems) = Preferences::from_toml(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            (
                prefs.time_zone.as_str(),
                prefs.clock_at_rest,
                prefs.time_in_bar,
                prefs.time_format
            ),
            ("Asia/Kolkata", None, false, TimeFormat::H12)
        );
        assert_eq!(Preferences::from_toml(&prefs.to_toml()).0, prefs);

        // A zone another device may offer: kept as read, and said.
        let (prefs, problems) =
            Preferences::from_toml("[device]\ntime_zone = \"America/Bogota_Nuevo\"\n");
        assert_eq!(prefs.time_zone, "America/Bogota_Nuevo");
        assert_eq!(problems.len(), 1);
        assert!(
            prefs
                .to_toml()
                .contains("time_zone = \"America/Bogota_Nuevo\"")
        );

        let text = "[device]\ntime_zone = \"\"\nclock_at_rest = 0\ntime_in_bar = \"yes\"\n\
                    time_format = \"13\"\n";
        let (prefs, problems) = Preferences::from_toml(text);
        assert_eq!(problems.len(), 4, "{problems:?}");
        assert_eq!(prefs, Preferences::default());
        let (prefs, _) = Preferences::from_toml("[device]\nclock_at_rest = 10\n");
        assert_eq!(prefs.clock_at_rest, Some(10));
    }

    #[test]
    fn screen_off_delay() {
        let mut prefs = Preferences::default();
        for delay in [10, 15, 30, 60, 0, 1, 2, 5, 10] {
            assert_eq!(prefs.screen_off.unwrap_or_default(), delay);
            let (parsed, _) = Preferences::from_toml(&prefs.to_toml());
            assert_eq!(parsed.screen_off, prefs.screen_off);
            prefs.next_screen_off();
        }
        for invalid in ["0", "61", "true"] {
            let (parsed, warnings) =
                Preferences::from_toml(&format!("[device]\nscreen_off = {invalid}"));
            assert_eq!(parsed.screen_off, Some(10));
            assert!(!warnings.is_empty());
        }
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
