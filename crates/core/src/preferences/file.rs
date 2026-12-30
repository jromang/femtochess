//! The preferences' file, `config/settings.toml` on the SD card.
//!
//! It is read leniently ([`crate::personal`]): a wrong or missing value keeps its default and is
//! reported, the other values still apply, so that a hand edit never loses every setting.

use std::num::NonZeroU8;

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};

use super::{
    AI_LEVELS, ColorChoice, ELO_MAX, ELO_MIN, FARTHEST, Opponent, Preferences, SoundLevel, Speak,
    TimeFormat, TutorLevel, VINTAGE, VINTAGE_RECENT, VintageSpeed, VoiceCommands,
};
use crate::clock::Cadence;
use crate::commands::Mode;
use crate::personal::{Named, Problem, Record, by_name, checked};
use crate::zones;

impl Named for super::WebTheme {
    const ALL: &'static [Self] = &Self::ALL;

    fn name(self) -> &'static str {
        self.key()
    }
}

impl Named for Opponent {
    const ALL: &'static [Opponent] = &[Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];

    fn name(self) -> &'static str {
        match self {
            Opponent::HumanLike => "human-like",
            Opponent::Strong => "strong",
            Opponent::Vintage => "vintage",
        }
    }
}

impl Named for ColorChoice {
    const ALL: &'static [ColorChoice] =
        &[ColorChoice::White, ColorChoice::Black, ColorChoice::Random];

    fn name(self) -> &'static str {
        match self {
            ColorChoice::White => "white",
            ColorChoice::Black => "black",
            ColorChoice::Random => "random",
        }
    }
}

impl Named for SoundLevel {
    const ALL: &'static [SoundLevel] = &[SoundLevel::Off, SoundLevel::Essential, SoundLevel::All];

    fn name(self) -> &'static str {
        match self {
            SoundLevel::Off => "off",
            SoundLevel::Essential => "essential",
            SoundLevel::All => "all",
        }
    }
}

impl Named for Speak {
    const ALL: &'static [Speak] = &[Speak::Opponent, Speak::Both];

    fn name(self) -> &'static str {
        match self {
            Speak::Opponent => "opponent",
            Speak::Both => "both",
        }
    }
}

impl Named for VoiceCommands {
    const ALL: &'static [VoiceCommands] = &[VoiceCommands::Off, VoiceCommands::Touch];

    fn name(self) -> &'static str {
        match self {
            VoiceCommands::Off => "off",
            VoiceCommands::Touch => "touch",
        }
    }
}

impl Named for VintageSpeed {
    const ALL: &'static [VintageSpeed] =
        &[VintageSpeed::Live, VintageSpeed::Real, VintageSpeed::Fast];

    fn name(self) -> &'static str {
        VintageSpeed::name(self)
    }
}

impl Named for TutorLevel {
    const ALL: &'static [TutorLevel] = &TutorLevel::ALL;

    fn name(self) -> &'static str {
        TutorLevel::name(self)
    }
}

impl Named for TimeFormat {
    const ALL: &'static [TimeFormat] = &[TimeFormat::Auto, TimeFormat::H24, TimeFormat::H12];

    fn name(self) -> &'static str {
        TimeFormat::name(self)
    }
}

/// The modes kept: the others do not exist yet.
impl Named for Mode {
    const ALL: &'static [Mode] = &[
        Mode::Normal,
        Mode::Brain,
        Mode::Analysis,
        Mode::Kibitz,
        Mode::Observe,
        Mode::Ponder,
    ];

    fn name(self) -> &'static str {
        match self {
            Mode::Normal | Mode::PgnReplay | Mode::Training | Mode::Remote => "normal",
            Mode::Brain => "brain",
            Mode::Analysis => "analysis",
            Mode::Kibitz => "kibitz",
            Mode::Observe => "observe",
            Mode::Ponder => "ponder",
        }
    }
}

/// A time control, by its text ("15+10").
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct Time(pub(crate) Cadence);

impl TryFrom<String> for Time {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Time, &'static str> {
        Cadence::parse(&text).map(Time).ok_or("not a time control")
    }
}

impl From<Time> for String {
    fn from(time: Time) -> String {
        time.0.text()
    }
}

/// The word that stands for no book.
const NO_BOOK: &str = "none";
/// The word that stands for no voice.
const NO_VOICE: &str = "off";

/// The file, section by section.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct File {
    game: Game,
    sound: Sound,
    computer: Computer,
    online: Online,
    device: Device,
    ui: Screens,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Game {
    #[serde(with = "by_name")]
    opponent: Opponent,
    #[serde(deserialize_with = "program")]
    vintage: String,
    vintage_level: NonZeroU8,
    #[serde(deserialize_with = "module")]
    vintage_module: String,
    #[serde(with = "by_name")]
    vintage_speed: VintageSpeed,
    #[serde(deserialize_with = "programs")]
    vintage_recent: Vec<String>,
    #[serde(deserialize_with = "programs")]
    vintage_favourites: Vec<String>,
    #[serde(deserialize_with = "elo")]
    elo: u32,
    #[serde(with = "or_no")]
    maia_follows: Option<i32>,
    #[serde(with = "or_auto")]
    player_elo: Option<u32>,
    #[serde(with = "by_name")]
    color: ColorChoice,
    time: Time,
    custom_times: Vec<Time>,
    #[serde(deserialize_with = "card_name")]
    book: String,
    #[serde(deserialize_with = "book_play")]
    book_play: std::collections::BTreeMap<String, crate::books::BookPlay>,
    human_time: bool,
    #[serde(with = "by_name")]
    mode: Mode,
    #[serde(with = "by_name")]
    tutor: TutorLevel,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Sound {
    #[serde(with = "by_name")]
    level: SoundLevel,
    #[serde(deserialize_with = "card_name")]
    voice: String,
    #[serde(with = "by_name")]
    speak: Speak,
    #[serde(with = "by_name")]
    commands: VoiceCommands,
}

/// Read only when both are there.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Computer {
    id: Option<String>,
    name: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Online {
    rated: bool,
    #[serde(deserialize_with = "ai_level")]
    ai_level: u8,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Device {
    #[serde(deserialize_with = "time_zone")]
    time_zone: String,
    #[serde(with = "or_never")]
    clock_at_rest: Option<u8>,
    #[serde(with = "or_never")]
    screen_off: Option<u8>,
    #[serde(with = "battery_idle")]
    battery_idle: Option<u8>,
    steady_led_in_game: bool,
    time_in_bar: bool,
    #[serde(
        serialize_with = "by_name::serialize",
        deserialize_with = "time_format"
    )]
    time_format: TimeFormat,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Screens {
    #[serde(with = "by_name")]
    web_theme: super::WebTheme,
    #[serde(deserialize_with = "language")]
    language: String,
}

fn program<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |name: &String| VINTAGE.contains(&name.as_str()))
}

/// The programs of [`VINTAGE`] among the names, each once, in their order: a name that the
/// catalogue no longer has is left out.
fn programs<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<String>, D::Error> {
    let mut list: Vec<String> = Vec::new();
    for name in Vec::<String>::deserialize(from)? {
        if VINTAGE.contains(&name.as_str()) && !list.contains(&name) {
            list.push(name);
        }
    }
    Ok(list)
}

fn module<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |name: &String| {
        (1..=32).contains(&name.len())
            && name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
    })
}

fn elo<'de, D: Deserializer<'de>>(from: D) -> Result<u32, D::Error> {
    checked(from, |elo| (ELO_MIN..=ELO_MAX).contains(elo))
}

/// A file of a folder of the card, by its name.
fn card_name<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |name: &String| {
        !name.contains('/') && !name.contains("..")
    })
}

fn book_play<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<std::collections::BTreeMap<String, crate::books::BookPlay>, D::Error> {
    let choices = std::collections::BTreeMap::<String, crate::books::BookPlay>::deserialize(from)?;
    if choices
        .keys()
        .any(|name| name.is_empty() || name.contains(['/', '\\']) || name.contains(".."))
    {
        return Err(D::Error::custom("expected book file names"));
    }
    Ok(choices)
}

fn ai_level<'de, D: Deserializer<'de>>(from: D) -> Result<u8, D::Error> {
    checked(from, |level| AI_LEVELS.contains(level))
}

fn time_zone<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |name: &String| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_graphic() && c != '"')
    })
}

/// `24` is as good as `"24"`.
fn time_format<'de, D: Deserializer<'de>>(from: D) -> Result<TimeFormat, D::Error> {
    let name = match toml::Value::deserialize(from)? {
        toml::Value::String(name) => name,
        other => other.to_string(),
    };
    TimeFormat::named(&name).ok_or_else(|| D::Error::custom("not a format of the time"))
}

fn language<'de, D: Deserializer<'de>>(from: D) -> Result<String, D::Error> {
    checked(from, |name: &String| !name.is_empty())
}

/// A module for `#[serde(with)]`: a number that passes `$good`, or the word that stands for none.
macro_rules! or_word {
    ($name:ident, $word:literal, $number:ty, $good:expr) => {
        mod $name {
            use super::*;

            #[expect(clippy::ref_option, reason = "serde's signature")]
            pub(super) fn serialize<S: serde::Serializer>(
                number: &Option<$number>,
                to: S,
            ) -> Result<S::Ok, S::Error> {
                match number {
                    Some(number) => number.serialize(to),
                    None => to.serialize_str($word),
                }
            }

            pub(super) fn deserialize<'de, D: Deserializer<'de>>(
                from: D,
            ) -> Result<Option<$number>, D::Error> {
                match toml::Value::deserialize(from)? {
                    toml::Value::String(word) if word == $word => Ok(None),
                    number => checked(number, $good).map(Some).map_err(D::Error::custom),
                }
            }
        }
    };
}

or_word!(or_no, "no", i32, |over| (-FARTHEST..=FARTHEST)
    .contains(over));
or_word!(or_auto, "auto", u32, |elo| (ELO_MIN..=ELO_MAX)
    .contains(elo));
or_word!(or_never, "never", u8, |minutes| (1..=60).contains(minutes));
or_word!(battery_idle, "never", u8, |minutes| {
    super::super::BATTERY_IDLE_MINUTES.contains(minutes)
});

impl Record for File {}

impl Default for File {
    fn default() -> File {
        File::from(&Preferences::default())
    }
}

impl Default for Game {
    fn default() -> Game {
        File::default().game
    }
}

impl Default for Sound {
    fn default() -> Sound {
        File::default().sound
    }
}

impl Default for Online {
    fn default() -> Online {
        File::default().online
    }
}

impl Default for Device {
    fn default() -> Device {
        File::default().device
    }
}

impl Default for Screens {
    fn default() -> Screens {
        File::default().ui
    }
}

impl From<&Preferences> for File {
    fn from(prefs: &Preferences) -> File {
        let (id, name) = prefs.computer.clone().unwrap_or_default();
        File {
            game: Game {
                opponent: prefs.opponent,
                vintage: prefs.vintage.clone(),
                vintage_level: NonZeroU8::new(prefs.vintage_level).unwrap_or(NonZeroU8::MIN),
                vintage_module: prefs.vintage_module.clone(),
                vintage_speed: prefs.vintage_speed,
                vintage_recent: prefs.vintage_recent.clone(),
                vintage_favourites: prefs.vintage_favourites.clone(),
                elo: prefs.elo,
                maia_follows: prefs.maia_follows,
                player_elo: prefs.player_elo,
                color: prefs.color,
                time: Time(prefs.cadence),
                custom_times: prefs
                    .custom_times
                    .iter()
                    .flatten()
                    .copied()
                    .map(Time)
                    .collect(),
                book: prefs.book.clone().unwrap_or_else(|| NO_BOOK.into()),
                book_play: prefs.book_play.clone(),
                human_time: prefs.human_time,
                mode: prefs.mode,
                tutor: prefs.tutor,
            },
            sound: Sound {
                level: prefs.sound,
                voice: prefs.voice.clone().unwrap_or_else(|| NO_VOICE.into()),
                speak: prefs.speak,
                commands: prefs.voice_commands,
            },
            computer: Computer {
                id: Some(id),
                name: Some(name),
            },
            online: Online {
                rated: prefs.online_rated,
                ai_level: prefs.ai_level,
            },
            device: Device {
                time_zone: prefs.time_zone.clone(),
                clock_at_rest: prefs.clock_at_rest,
                screen_off: prefs.screen_off,
                battery_idle: prefs.battery_idle,
                steady_led_in_game: prefs.steady_led_in_game,
                time_in_bar: prefs.time_in_bar,
                time_format: prefs.time_format,
            },
            ui: Screens {
                web_theme: prefs.web_theme,
                language: prefs.language.clone(),
            },
        }
    }
}

impl From<File> for Preferences {
    fn from(file: File) -> Preferences {
        let File {
            game,
            sound,
            computer,
            online,
            device,
            ui,
        } = file;
        let mut custom_times = [None; 5];
        for Time(time) in game.custom_times {
            custom_times[time.mode()] = Some(time);
        }
        let mut vintage_recent = game.vintage_recent;
        vintage_recent.truncate(VINTAGE_RECENT);
        let named = |name: String, none: &str| (!name.is_empty() && name != none).then_some(name);
        Preferences {
            opponent: game.opponent,
            vintage: game.vintage,
            vintage_level: game.vintage_level.get(),
            vintage_module: game.vintage_module,
            vintage_speed: game.vintage_speed,
            vintage_recent,
            vintage_favourites: game.vintage_favourites,
            elo: game.elo,
            color: game.color,
            maia_follows: game.maia_follows,
            custom_times,
            cadence: game.time.0,
            sound: sound.level,
            voice: named(sound.voice, NO_VOICE),
            speak: sound.speak,
            voice_commands: sound.commands,
            language: ui.language,
            web_theme: ui.web_theme,
            book: named(game.book, NO_BOOK),
            book_play: game.book_play,
            human_time: game.human_time,
            online_rated: online.rated,
            ai_level: online.ai_level,
            mode: game.mode,
            player_elo: game.player_elo,
            tutor: game.tutor,
            computer: computer
                .id
                .zip(computer.name)
                .filter(|(id, _)| !id.is_empty()),
            time_zone: device.time_zone,
            clock_at_rest: device.clock_at_rest,
            screen_off: device.screen_off,
            battery_idle: device.battery_idle,
            steady_led_in_game: device.steady_led_in_game,
            time_in_bar: device.time_in_bar,
            time_format: device.time_format,
        }
    }
}

/// The file as the player reads it, each key with what it takes and without its value.
fn layout(prefs: &Preferences) -> String {
    let book_play = if prefs.book_play.is_empty() {
        ""
    } else {
        "book_play =  # per file, selection (weighted or highest), minimum (%) and optional moves (both colours)\n"
    };
    let battery = if prefs.battery_idle.is_some() || prefs.steady_led_in_game {
        "battery_idle =  # minutes idle on battery before shutdown, or \"never\"\n\
         steady_led_in_game =  # keep the charging light steady during play\n"
    } else {
        ""
    };
    let mut layout = format!(
        "\
# FemtoChess settings. A wrong value falls back to its default.

[game]
opponent =  # human-like | strong | vintage
vintage =  # turochamp | microchess | a machine's MAME set, with its ROM (rebel5, supercon, amsterd…)
vintage_level =  # its level, 1 the quickest
vintage_module =  # auto | none | compatible cartridge set (hg170, egr2…)
vintage_speed =  # live (on during your turn too, as the original) | real (real time) | fast
vintage_recent =  # the vintage programs chosen last, the latest first
vintage_favourites =  # the vintage programs starred in the picker
elo =  # {ELO_MIN} to {ELO_MAX}
maia_follows =  # Maia's elo is yours and this much more (-{FARTHEST} to {FARTHEST}); \"no\": as set
player_elo =  # yours, {ELO_MIN} to {ELO_MAX}; \"auto\": your Lichess rating, else by your games
color =  # white | black | random
time =  # 15+10 | 40/90/30+30 (moves/minutes/then minutes+s) | 10s | ~10s (on average) | depth 10 | nodes 500
custom_times =  # your own, one of each kind
book =  # a file of books/engine/, or none
{book_play}human_time =  # Maia takes a human's time over its moves
mode =  # normal | brain (Gaia thinks on your time) | analysis | kibitz | observe | ponder (Gaia watches)
tutor =  # off | mistakes (? and ?? stop the game; the saved game annotated) | players (and what players of your rating play)

[sound]
level =  # off | essential | all
voice =  # a voice of voices/ (en-al, nl-dirkjan…), or off
speak =  # opponent | both: whose moves the voice says
commands =  # touch | off: the voice commands, at a touch of the microphone

[computer]  # the engine of a computer of the network (femtochess-bridge), in Gaia's place
id =  # its bridge's id, empty: the board's own engine
name =

[online]
rated =  # Lichess games count for the ratings
ai_level =  # the Lichess AI, 1 to 8

[device]
time_zone =  # Europe/Paris, America/New_York…: the time shown and the games' dates
clock_at_rest =  # minutes without a touch or a move, out of a game, before the clock shows; \"never\"
screen_off =  # minutes idle before the screen turns off (1 to 60), or \"never\"
{battery}time_in_bar =  # the time and the date in the top bar
time_format =  # auto (as the language) | 24 | 12

[ui]
language =  # en | fr | de | nl | es | it
"
    );
    // Keep the default settings file byte-compatible with released firmware.
    if prefs.web_theme != super::WebTheme::default() {
        layout.push_str("web_theme =  # palette for connected browsers\n");
    }
    layout
}

impl Preferences {
    /// Reads the file's text. Returns the preferences and the problems found, if any.
    pub fn from_toml(text: &str) -> (Preferences, Vec<Problem>) {
        let (file, mut problems) = File::from_text(text);
        let prefs = Preferences::from(file);
        if zones::find(&prefs.time_zone).is_none() {
            // Another device may offer it: this one shows its default zone's time.
            problems.push(Problem::Unknown {
                key: "device.time_zone",
                value: prefs.time_zone.clone(),
            });
        }
        (prefs, problems)
    }

    /// The file's text, with a comment for each value.
    pub fn to_toml(&self) -> String {
        let values = File::from(self).to_table();
        let mut text = String::new();
        let mut section = None;
        for line in layout(self).lines() {
            if let Some((name, _)) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
                section = values.get(name);
            }
            let value = line
                .split_once(" =")
                .and_then(|(key, about)| Some((key, section?.get(key)?, about)));
            match value {
                Some((key, value, about)) => {
                    text.extend([key, " = ", &value.to_string(), about]);
                }
                None => text += line,
            }
            text.push('\n');
        }
        text
    }
}

#[cfg(test)]
mod tests;
