//! The preferences' file, `config/settings.toml` on the SD card.
//!
//! It is read leniently: a wrong or missing value keeps its default and is reported, the other
//! values still apply, so that a hand edit never loses every setting.

use super::{
    AI_LEVELS, ColorChoice, ELO_MAX, ELO_MIN, FARTHEST, Opponent, PATH, Preferences, SAVED_MODES,
    SoundLevel, Speak, TimeFormat, TutorLevel, VINTAGE, VINTAGE_RECENT, VintageSpeed, mode_name,
};
use crate::clock::Cadence;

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
        let at = error.span().map_or(0, |span| span.start);
        let line = text.get(..at).map_or(0, |read| read.matches('\n').count());
        problems.push(format!("{PATH}: line {}: {}", line + 1, error.message()));
        // Emptied, not removed: the next problem's line number stays right.
        match lines.get_mut(line) {
            Some(bad) if !bad.is_empty() => *bad = "",
            _ => return toml::Table::new(),
        }
    }
}

#[cfg(test)]
mod tests;
