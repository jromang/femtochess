//! The New game screen: the opponent and their strength, the player's side, the clock.

use femtochess_core::commands::Mode;
use femtochess_core::preferences::{
    CADENCES, ColorChoice, ELO_MAX, ELO_MIN, Opponent, Preferences, vintage_levels,
};
use femtochess_core::session::Session;
use femtochess_core::shakmaty::Color;
use femtochess_core::standing;
use femtochess_platform::Part;

use crate::command::{ClockCommand, NewGameCommand, PickerCommand};
use crate::custom::Custom;
use crate::navigation::Touch;
use crate::vintage::{Picker, VintageModule};
use crate::{Choice, Language, Ui, View, VintageRow, cadence, text, vintage};

/// The New game screen while it is open: what the game would be, and the screen over it.
#[derive(Clone, Debug)]
pub(crate) struct NewGame {
    pair: bool,
    broadcast: bool,
    /// The preferences as the game's start would leave them.
    pub(crate) draft: Preferences,
    pub(crate) over: Over,
}

/// The screens that open from New game.
#[derive(Clone, Debug)]
pub(crate) enum Over {
    Nothing,
    /// The vintage machines' picker.
    Picker(Picker),
    /// The clock, on this mode.
    Clock(usize),
    /// The player's own time control being set, over the clock.
    Custom(Custom),
}

impl NewGame {
    pub(crate) fn new(draft: Preferences) -> NewGame {
        NewGame {
            pair: false,
            broadcast: false,
            draft,
            over: Over::Nothing,
        }
    }

    /// The next of the machine's cartridges, the empty slot after the last.
    fn next_module(&mut self, modules: &[VintageModule]) {
        let draft = &mut self.draft;
        let mut options = modules.iter().filter(|m| m.host == draft.vintage);
        let mut after = options.clone();
        let next = if after.any(|m| m.selected(&draft.vintage_module)) {
            after.next()
        } else {
            options.next()
        };
        draft.vintage_module = next.map_or("none", |m| m.set).into();
    }

    /// The opponent a step weaker or stronger: the machine's level, or Maia's, `own` the player's
    /// rating.
    fn step(&mut self, own: Option<u32>, up: bool) {
        let draft = &mut self.draft;
        match draft.opponent {
            Opponent::HumanLike => standing::step(draft, own, up),
            // Gaia plays at full strength: nothing to change.
            Opponent::Strong => {}
            Opponent::Vintage if up => {
                let count = vintage_levels(&draft.vintage).len() as u8;
                draft.vintage_level = (draft.vintage_level + 1).min(count.max(1));
            }
            Opponent::Vintage => {
                draft.vintage_level = draft.vintage_level.saturating_sub(1).max(1);
            }
        }
    }
}

/// The New game screen.
#[derive(Clone, Debug, PartialEq)]
pub struct NewGameView {
    pub title: String,
    pub broadcast: Option<String>,
    pub opponents: Vec<Choice>,
    pub elo: String,
    pub elo_unit: String,
    /// Position of the Elo on the slider, 0 to 1.
    pub elo_fraction: f32,
    /// Gaia, in place of the Elo: its name and what it is; empty for the others.
    pub program: String,
    pub program_detail: String,
    /// The vintage opponent's program, in place of the Elo and of the clock (its level is its
    /// clock): a card that opens the picker.
    pub machine: Option<Box<VintageRow>>,
    /// Its level ("Level 3") and pace ("30 s a move"), changed with − and +; empty for a program
    /// without levels.
    pub program_level: String,
    pub program_pace: String,
    pub program_module: String,
    /// In place of the level: what a program without levels is, or how to add a missing ROM.
    pub program_note: String,
    /// The program's ROM is not on the card: greyed, and no game.
    pub program_missing: bool,
    pub colors: Vec<Choice>,
    pub clock_label: String,
    pub time_control: String,
    pub start: String,
    pub can_start: bool,
    /// The way to the Lichess screen.
    pub online: String,
    /// Against Maia, the player's rating when it is not Maia's level: "you 1720".
    pub player: String,
}

pub(crate) fn new_game_view(
    lang: Language,
    draft: &Preferences,
    available: &[Opponent],
    vintages: &[String],
    modules: &[VintageModule],
) -> NewGameView {
    let vintage = draft.opponent == Opponent::Vintage;
    let missing = vintage && !vintages.contains(&draft.vintage);
    let level = vintage
        .then(|| vintage::level(lang, draft))
        .flatten()
        .filter(|_| !missing);
    let opponents = [
        (Opponent::HumanLike, text::MAIA.into()),
        (Opponent::Strong, text::GAIA.into()),
        (Opponent::Vintage, text::vintage(lang)),
    ];
    let colors = [
        (ColorChoice::White, text::white(lang)),
        (ColorChoice::Random, text::random(lang)),
        (ColorChoice::Black, text::black(lang)),
    ];
    NewGameView {
        title: text::new_game_title(lang),
        broadcast: None,
        opponents: opponents
            .into_iter()
            .map(|(o, label)| Choice {
                label,
                selected: draft.opponent == o,
                enabled: available.contains(&o),
            })
            .collect(),
        elo: draft.elo.to_string(),
        elo_unit: text::elo(lang),
        elo_fraction: (draft.elo - ELO_MIN) as f32 / (ELO_MAX - ELO_MIN) as f32,
        program: if draft.opponent == Opponent::Strong {
            text::GAIA.to_string()
        } else {
            String::new()
        },
        program_detail: if draft.opponent == Opponent::Strong {
            text::gaia_about(lang)
        } else {
            String::new()
        },
        machine: vintage.then(|| Box::new(vintage::card(draft, vintages))),
        program_level: level.clone().map(|l| l.0).unwrap_or_default(),
        program_pace: level.map(|l| l.1).unwrap_or_default(),
        program_module: if vintage && !missing && modules.iter().any(|m| m.host == draft.vintage) {
            if let Some(m) = modules
                .iter()
                .find(|m| m.host == draft.vintage && m.selected(&draft.vintage_module))
            {
                text::vintage_module(lang, m.name)
            } else {
                text::vintage_no_module(lang)
            }
        } else {
            String::new()
        },
        program_note: if missing {
            text::rom_missing(lang)
        } else if vintage && vintage_levels(&draft.vintage).is_empty() {
            text::vintage_about(lang, &draft.vintage)
        } else {
            String::new()
        },
        colors: colors
            .into_iter()
            .map(|(c, label)| Choice {
                label,
                selected: draft.color == c,
                enabled: true,
            })
            .collect(),
        clock_label: cadence::summary(lang, draft.cadence).0,
        time_control: cadence::summary(lang, draft.cadence).1,
        start: text::start(lang),
        can_start: !missing,
        program_missing: missing,
        online: text::LICHESS.to_string(),
        player: String::new(),
    }
}

impl Ui {
    /// Opens New game with the last choices.
    pub(crate) fn open_new_game(&mut self, session: &Session) {
        let mut draft = self.prefs.clone();
        draft.opponent = self.plays();
        draft.elo = self.next_level();
        // Home's Play: a game against the opponent, not one that Gaia watches.
        if self.at_home(session) && draft.mode.watching() {
            draft.mode = Mode::Normal;
        }
        self.stack.new_game = Some(NewGame::new(draft));
    }

    pub(crate) fn new_game_command(&mut self, command: NewGameCommand, touch: &mut Touch<'_>) {
        let (offers, own) = match command {
            NewGameCommand::Opponent(opponent) => (self.offers(opponent), None),
            _ => (false, self.own_rating().map(|own| own.elo)),
        };
        let Some(new_game) = self.stack.new_game.as_mut() else {
            return;
        };
        let draft = &mut new_game.draft;
        match command {
            NewGameCommand::CloseNewGame => self.stack.new_game = None,
            NewGameCommand::TwoPlayers => new_game.pair = true,
            NewGameCommand::ToggleBroadcast => {
                new_game.broadcast = !new_game.broadcast;
                if new_game.broadcast && !new_game.pair {
                    draft.color = ColorChoice::White;
                }
            }
            NewGameCommand::Opponent(opponent) => {
                if offers {
                    new_game.pair = false;
                    if new_game.broadcast {
                        draft.color = ColorChoice::White;
                    }
                    draft.opponent = opponent;
                }
            }
            NewGameCommand::NextVintageModule => {
                if draft.opponent == Opponent::Vintage {
                    new_game.next_module(&self.card.vintage_modules);
                }
            }
            NewGameCommand::WebLevel(level, module) => {
                let levels = vintage_levels(&draft.vintage).len().max(1);
                if (1..=levels).contains(&usize::from(level)) {
                    draft.vintage_module = module.to_string();
                    draft.vintage_level = level;
                }
            }
            NewGameCommand::Weaker => new_game.step(own, false),
            NewGameCommand::Stronger => new_game.step(own, true),
            NewGameCommand::SetElo(elo) => standing::slide(draft, own, elo),
            NewGameCommand::Color(color) => {
                draft.color = color;
                // An engine playing White could move before the owner confirms publication.
                if !new_game.pair && color != ColorChoice::White {
                    new_game.broadcast = false;
                }
            }
            NewGameCommand::OpenVintagePicker => {
                if draft.opponent == Opponent::Vintage {
                    let picker = Picker::open(draft, &self.card.vintages);
                    new_game.over = Over::Picker(picker);
                }
            }
            NewGameCommand::OpenClock => new_game.over = Over::Clock(draft.cadence.mode()),
            NewGameCommand::ClockMode(mode) => {
                if mode < CADENCES.len() {
                    new_game.over = Over::Clock(mode);
                }
            }
            NewGameCommand::Start => {
                // Not without the program's ROM.
                let missing = !new_game.pair
                    && draft.opponent == Opponent::Vintage
                    && !self.card.vintages.contains(&draft.vintage);
                if !missing && let Some(new_game) = self.stack.new_game.take() {
                    self.start(new_game, touch);
                }
            }
        }
    }

    /// Starts the game that New game set.
    fn start(&mut self, game: NewGame, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        let mut draft = game.draft;
        // The opponent the device cannot offer now stays chosen, the human-like one playing in
        // its place.
        if draft.opponent == self.plays() && !self.offers(self.prefs.opponent) {
            draft.opponent = self.prefs.opponent;
        }
        if draft.opponent == Opponent::Vintage {
            let vintage = draft.vintage.clone();
            draft.chose_vintage(&vintage);
        }
        let human = match draft.color {
            ColorChoice::White => Color::White,
            ColorChoice::Black => Color::Black,
            ColorChoice::Random if self.random.draw() & 1 == 0 => Color::White,
            ColorChoice::Random => Color::Black,
        };
        self.sharing.stop_broadcast();
        if game.pair {
            self.close_analysis();
            session.set_cadence(draft.cadence);
            touch.applied.effects = session.pair_game(human, now);
        } else {
            session.set_cadence(draft.game_cadence());
            touch.applied.preferences_changed = draft != self.prefs;
            self.prefs = draft;
            // The mode New game started with (from Home: a game against the opponent).
            if session.mode() != self.prefs.mode {
                self.close_analysis();
                touch.applied.effects = session.set_mode(self.prefs.mode, now);
            }
            touch.applied.effects.extend(session.new_game(human, now));
        }
        self.analysing_once = false;
        // Its level is the one New game showed.
        self.rating.begun(session.game_id());
        self.lead_by_voice(session);
        self.show_game();
        if game.broadcast {
            self.offer_broadcast(
                session,
                text::NAME.into(),
                format!(
                    "{} {}",
                    text::new_game_title(self.language()),
                    session.game_id()
                ),
                0,
            );
        }
    }

    pub(crate) fn picker_command(&mut self, command: PickerCommand, touch: &mut Touch<'_>) {
        let Some(new_game) = self.stack.new_game.as_mut() else {
            return;
        };
        let (draft, installed) = (&mut new_game.draft, &self.card.vintages);
        let Over::Picker(picker) = &mut new_game.over else {
            return;
        };
        match command {
            PickerCommand::CloseVintagePicker => {
                if !picker.back() {
                    new_game.over = Over::Nothing;
                }
            }
            PickerCommand::VintageTab(tab) => picker.tab(tab, draft, installed),
            PickerCommand::VintageWeaker => picker.step(false),
            PickerCommand::VintageStronger => picker.step(true),
            PickerCommand::OpenVintageMaker(maker) => picker.open_maker(maker),
            PickerCommand::OpenVintageVersions(parent) => picker.open_versions(parent, installed),
            // Those without their ROM too: New game says how to add it.
            PickerCommand::PickVintage(i) => {
                let recent = self.prefs.vintage_recent.clone();
                if vintage::choose(draft, &mut self.prefs, i, installed) {
                    new_game.over = Over::Nothing;
                }
                touch.applied.preferences_changed = self.prefs.vintage_recent != recent;
            }
        }
    }

    pub(crate) fn clock_command(&mut self, command: ClockCommand) {
        let Some(new_game) = self.stack.new_game.as_mut() else {
            return;
        };
        let Over::Clock(mode) = new_game.over else {
            return;
        };
        match command {
            ClockCommand::CloseClock => new_game.over = Over::Nothing,
            ClockCommand::PickClock(i) => {
                if let Some(&cadence) = CADENCES.get(mode).and_then(|values| values.get(i)) {
                    new_game.draft.cadence = cadence;
                    new_game.over = Over::Nothing;
                }
            }
            ClockCommand::OpenCustom => {
                let kept = self.prefs.custom_times.get(mode).copied().flatten();
                let custom = Custom::new(mode, kept, new_game.draft.cadence);
                new_game.over = Over::Custom(custom);
            }
        }
    }

    /// New game, or the screen over it.
    pub(crate) fn new_game_screen(&self, new_game: &NewGame) -> View {
        let lang = self.language();
        let draft = &new_game.draft;
        match &new_game.over {
            Over::Custom(custom) => View::Custom(custom.view(lang)),
            Over::Clock(mode) => {
                let custom = &self.prefs.custom_times;
                View::Clock(cadence::clock_view(lang, *mode, draft.cadence, custom))
            }
            Over::Picker(picker) => {
                let installed = &self.card.vintages;
                View::Vintage(vintage::picker_view(lang, picker, draft, installed))
            }
            Over::Nothing => {
                let card = &self.card;
                let offered = self.offered();
                let mut view =
                    new_game_view(lang, draft, &offered, &card.vintages, &card.vintage_modules);
                // No way to Lichess without the network.
                if self.missing(Part::Wifi).is_some() {
                    view.online = String::new();
                } else if self.share_identity().is_some() {
                    view.broadcast = Some(lang.text(if new_game.broadcast {
                        "cast-on"
                    } else {
                        "cast-off"
                    }));
                }
                view.opponents.push(Choice {
                    label: lang.text("pair-tab"),
                    selected: new_game.pair,
                    enabled: true,
                });
                if new_game.pair {
                    for choice in view.opponents.iter_mut().take(3) {
                        choice.selected = false;
                    }
                    view.machine = None;
                    view.program = lang.text("pair-game");
                    view.program_detail = lang.text("pair-detail");
                    view.can_start = true;
                    view.program_missing = false;
                } else if draft.opponent == Opponent::HumanLike {
                    view.player = self.beside_maia(lang, draft);
                }
                View::NewGame(view)
            }
        }
    }
}

#[cfg(test)]
mod tests;
