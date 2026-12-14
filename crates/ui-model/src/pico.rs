//! The "Pico" front-end: PicoChess's interface, for those who know it. A large line of text, as
//! on the e-board maker's 3000 clock, five buttons `< − = + >` and a lever (`dgt/display.py`).
//!
//! During a game: `<` shows the last move, `−` the score, `=` has the engine move now (or stops
//! and starts the player's clock), `+` shows the hint, `>` opens the menu, and the lever switches
//! sides. In the menu: `−` and `+` go through the entries, `>` opens or chooses one, `<` goes back
//! up, and the lever leaves. The menu is PicoChess's: Mode, Position, Time, Book, Engine, System.
//!
//! No logic here: the keys become the session's and the screens' own commands.

use std::time::Duration;

use femtochess_core::clock::Cadence;
use femtochess_core::commands::{BoardCommand, MODES, Mode};
use femtochess_core::movedetect::Correction;
use femtochess_core::preferences::{
    CADENCES, ELO_MAX, ELO_MIN, Frontend, Opponent, SoundLevel, vintage_levels,
};
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::{Color, Position};

use crate::{Applied, Command, Power, Preferences, Ui, cadence, figure, figurine, text};

/// A key of the Pico front-end: the five buttons from left to right, then the lever.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PicoKey {
    Back,
    Minus,
    Middle,
    Plus,
    Forward,
    Lever,
}

/// The Pico screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PicoView {
    /// The small line on top: the opponent and the time control, the menu's path, or why the
    /// clocks stopped.
    pub top: String,
    /// The large line: a move, a menu entry, a short message.
    pub main: String,
    /// `main` is the engine's move, to play on the board.
    pub accent: bool,
    /// The board is wrong.
    pub alert: bool,
    pub detail: PicoDetail,
    /// The five buttons, from left to right.
    pub keys: Vec<PicoKeyView>,
    /// What the lever does.
    pub lever: String,
    /// The menu is open: `>` chooses.
    pub menu: bool,
}

/// The line under the large one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PicoDetail {
    None,
    /// White's clock and Black's, as the 3000 shows them, and the one that runs.
    Clocks {
        white: String,
        black: String,
        running: Option<Color>,
    },
    /// The entry's place among few: a dot each.
    Dots {
        count: usize,
        at: usize,
    },
    Text(String),
}

/// A button: its sign and what it does now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PicoKeyView {
    pub symbol: &'static str,
    pub label: String,
    pub enabled: bool,
}

/// The menu opened: the lists gone through, each with the entry shown.
#[derive(Clone, Debug, Default)]
pub(crate) struct PicoMenu {
    stack: Vec<(Node, usize)>,
}

/// A list of the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    Top,
    Mode,
    Position,
    Time,
    /// The values of one of [`TIME_KINDS`].
    TimeKind(usize),
    Book,
    Engine,
    /// The levels of the engine at this place of [`Ui::board_engines`].
    Level(usize),
    System,
    Sound,
    Voice,
    Power,
}

/// What an entry chosen at the end of the menu sets.
#[derive(Clone, Debug, PartialEq)]
enum Setting {
    Mode(Mode),
    /// A game from the position on the board, this side to move.
    Turn(Color),
    Time(Cadence),
    Book(Option<String>),
    /// An engine of [`Ui::board_engines`], at one of its levels.
    Engine(usize, Option<usize>),
    Sound(SoundLevel),
    Voice(Option<String>),
    Touch,
    Power(Power),
}

struct Item {
    label: String,
    next: Next,
}

enum Next {
    Open(Node),
    Set(Setting),
}

fn open(label: &str, node: Node) -> Item {
    Item {
        label: label.to_string(),
        next: Next::Open(node),
    }
}

fn set(label: impl Into<String>, setting: Setting) -> Item {
    Item {
        label: label.into(),
        next: Next::Set(setting),
    }
}

/// PicoChess's kinds of time control, as its Time menu lists them.
const TIME_KINDS: [&str; 6] = [
    text::PICO_MOVE_TIME,
    text::PICO_GAME_TIME,
    text::PICO_FISCHER,
    text::PICO_TOURNAMENT,
    text::PICO_DEPTH,
    text::PICO_NODES,
];

/// The values of a kind of time control: PicoChess's lists ([`CADENCES`]), the game ones split
/// between those without increment and Fischer's.
fn time_values(kind: usize) -> Vec<Cadence> {
    let game = |fischer: bool| {
        CADENCES[0]
            .iter()
            .copied()
            .filter(move |c| matches!(c, Cadence::Game(tc) if tc.increment.is_zero() != fischer))
    };
    match kind {
        0 => CADENCES[2].to_vec(),
        1 => game(false).collect(),
        2 => game(true).collect(),
        3 => CADENCES[1].to_vec(),
        4 => CADENCES[3].to_vec(),
        _ => CADENCES[4].to_vec(),
    }
}

fn time_kind(cadence: Cadence) -> usize {
    match cadence {
        Cadence::MoveTime(_) => 0,
        Cadence::Game(tc) if tc.increment.is_zero() => 1,
        Cadence::Game(_) => 2,
        Cadence::Tournament { .. } => 3,
        Cadence::Depth(_) => 4,
        Cadence::Nodes(_) => 5,
    }
}

/// A time control, short: "10 s", "5 min", "15+10", "40/90+30", "depth 10".
fn time_label(cadence: Cadence) -> String {
    match cadence {
        Cadence::MoveTime(time) => format!("{} s", time.as_secs()),
        Cadence::Game(tc) if tc.increment.is_zero() => format!("{} min", tc.base.as_secs() / 60),
        Cadence::Depth(depth) => format!("{} {depth}", text::DEPTH.to_lowercase()),
        Cadence::Nodes(nodes) => format!("{nodes} {}", text::NODES.to_lowercase()),
        other => cadence::summary(other).1,
    }
}

/// An engine's name, short: no year for the historical programs.
fn engine_label(opponent: Opponent, vintage: Option<&str>) -> String {
    match (opponent, vintage) {
        (Opponent::HumanLike, _) => text::MAIA.to_string(),
        (Opponent::Strong, _) => text::GAIA.0.to_string(),
        (Opponent::Vintage, Some(name)) => {
            let full = text::vintage(name).0;
            full.rsplit_once(' ')
                .filter(|(_, year)| year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()))
                .map_or(full, |(name, _)| name)
                .to_string()
        }
        (Opponent::Vintage, None) => text::VINTAGE.to_string(),
    }
}

/// Maia's levels: 600 to 2600 by 100.
fn maia_levels() -> Vec<u32> {
    (ELO_MIN..=ELO_MAX).step_by(100).collect()
}

/// The clock as the 3000 shows it: "0:12:47".
fn dgt_clock(left: Duration) -> String {
    let s = left.as_millis().div_ceil(1000);
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// "12.♘f3", "12...♞f6".
fn numbered(number: u32, mover: Color, san: &str) -> String {
    let dots = match mover {
        Color::White => ".",
        Color::Black => "...",
    };
    format!("{number}{dots}{}", figurine(san, mover))
}

impl Ui {
    /// The entries of a list of the menu.
    fn pico_items(&self, node: Node) -> Vec<Item> {
        match node {
            Node::Top => vec![
                open(text::PICO_MODE, Node::Mode),
                open(text::PICO_POSITION, Node::Position),
                open(text::PICO_TIME, Node::Time),
                open(text::PICO_BOOK, Node::Book),
                open(text::PICO_ENGINE, Node::Engine),
                open(text::PICO_SYSTEM, Node::System),
            ],
            Node::Mode => MODES
                .iter()
                .map(|&m| set(text::mode_name(m), Setting::Mode(m)))
                .collect(),
            Node::Position => vec![
                set(text::PICO_WHITE_TO_MOVE, Setting::Turn(Color::White)),
                set(text::PICO_BLACK_TO_MOVE, Setting::Turn(Color::Black)),
            ],
            Node::Time => TIME_KINDS
                .iter()
                .enumerate()
                .map(|(kind, &label)| open(label, Node::TimeKind(kind)))
                .collect(),
            Node::TimeKind(kind) => time_values(kind)
                .into_iter()
                .map(|c| set(time_label(c), Setting::Time(c)))
                .collect(),
            Node::Book => std::iter::once(set(text::NO_BOOK, Setting::Book(None)))
                .chain(
                    self.books
                        .iter()
                        .map(|b| set(b.name.clone(), Setting::Book(Some(b.file.clone())))),
                )
                .collect(),
            Node::Engine => self
                .board_engines()
                .iter()
                .enumerate()
                .map(|(i, (opponent, vintage))| {
                    let label = engine_label(*opponent, vintage.as_deref());
                    match opponent {
                        Opponent::Strong => set(label, Setting::Engine(i, None)),
                        _ => open(&label, Node::Level(i)),
                    }
                })
                .collect(),
            Node::Level(engine) => match self.board_engines().get(engine) {
                Some((Opponent::HumanLike, _)) => maia_levels()
                    .into_iter()
                    .enumerate()
                    .map(|(k, elo)| set(format!("Elo {elo}"), Setting::Engine(engine, Some(k))))
                    .collect(),
                Some((Opponent::Vintage, Some(name))) => (0..vintage_levels(name).len())
                    .map(|k| {
                        set(
                            format!("{} {}", text::PICO_LEVEL, k + 1),
                            Setting::Engine(engine, Some(k)),
                        )
                    })
                    .collect(),
                _ => vec![set(text::GAIA.0, Setting::Engine(engine, None))],
            },
            Node::System => vec![
                open(text::PICO_SOUND, Node::Sound),
                open(text::PICO_VOICE, Node::Voice),
                set(text::PICO_TOUCH, Setting::Touch),
                open(text::PICO_POWER, Node::Power),
            ],
            Node::Sound => [SoundLevel::Off, SoundLevel::Essential, SoundLevel::All]
                .into_iter()
                .map(|l| set(crate::settings::sound_name(l), Setting::Sound(l)))
                .collect(),
            Node::Voice => std::iter::once(set(text::OFF, Setting::Voice(None)))
                .chain(
                    self.voices
                        .iter()
                        .map(|v| set(v.clone(), Setting::Voice(Some(v.clone())))),
                )
                .collect(),
            Node::Power => vec![
                set(text::PICO_SHUT_DOWN, Setting::Power(Power::Off)),
                set(text::RESTART, Setting::Power(Power::Restart)),
            ],
        }
    }

    /// The entry shown first in a list: the current setting, as PicoChess does.
    fn pico_current(&self, node: Node) -> usize {
        let prefs = &self.prefs;
        let engines = self.board_engines();
        let current_engine = engines.iter().position(|(o, v)| {
            *o == prefs.opponent
                && (*o != Opponent::Vintage || v.as_deref() == Some(&prefs.vintage))
        });
        let found = match node {
            Node::Time => Some(time_kind(prefs.cadence)),
            Node::TimeKind(kind) => time_values(kind).iter().position(|&c| c == prefs.cadence),
            Node::Book => match &prefs.book {
                None => Some(0),
                Some(file) => self
                    .books
                    .iter()
                    .position(|b| &b.file == file)
                    .map(|i| i + 1),
            },
            Node::Engine => current_engine,
            Node::Level(engine) if Some(engine) == current_engine => match prefs.opponent {
                Opponent::HumanLike => maia_levels().iter().position(|&e| e == prefs.elo),
                Opponent::Vintage => Some(usize::from(prefs.vintage_level.max(1)) - 1),
                Opponent::Strong => None,
            },
            Node::Sound => Some(match prefs.sound {
                SoundLevel::Off => 0,
                SoundLevel::Essential => 1,
                SoundLevel::All => 2,
            }),
            Node::Voice => match &prefs.voice {
                None => Some(0),
                Some(v) => self.voices.iter().position(|w| w == v).map(|i| i + 1),
            },
            _ => None,
        };
        found.unwrap_or(0)
    }

    /// A key of the Pico front-end.
    pub(crate) fn pico_key(
        &mut self,
        session: &mut Session,
        key: PicoKey,
        now: Duration,
    ) -> Applied {
        let mut applied = Applied::default();
        let Some(menu) = self.pico_menu.as_mut() else {
            match key {
                PicoKey::Back => self.flash(last_move(session), now),
                PicoKey::Minus => self.flash(text::PICO_NO_SCORE.to_string(), now),
                PicoKey::Middle => match session.phase() {
                    Phase::EngineThinking => applied.effects = session.move_now(),
                    Phase::HumanToMove if session.clock().timed() && !session.remote() => {
                        let running = session.toggle_clock(now);
                        let what = if running {
                            text::PICO_CLOCK_RUNS
                        } else {
                            text::PICO_CLOCK_STOPPED
                        };
                        self.flash(what.to_string(), now);
                    }
                    _ => self.flash(text::PICO_NO_FUNCTION.to_string(), now),
                },
                // The hint comes with the analysis modes.
                PicoKey::Plus => self.flash(text::PICO_NO_MOVE.to_string(), now),
                PicoKey::Forward => {
                    self.pico_menu = Some(PicoMenu {
                        stack: vec![(Node::Top, 0)],
                    });
                }
                PicoKey::Lever => {
                    applied.effects = session.switch_sides(now);
                    if !applied.effects.is_empty() {
                        let side = match session.human() {
                            Color::White => text::YOU_PLAY_WHITE,
                            Color::Black => text::YOU_PLAY_BLACK,
                        };
                        self.flash(side.to_string(), now);
                    }
                }
            }
            return applied;
        };
        let Some(&(node, at)) = menu.stack.last() else {
            self.pico_menu = None;
            return applied;
        };
        let count = self.pico_items(node).len().max(1);
        match key {
            PicoKey::Back => {
                if let Some(menu) = self.pico_menu.as_mut() {
                    menu.stack.pop();
                    if menu.stack.is_empty() {
                        self.pico_menu = None;
                    }
                }
            }
            PicoKey::Minus | PicoKey::Plus => {
                let at = if key == PicoKey::Plus {
                    (at + 1) % count
                } else {
                    (at + count - 1) % count
                };
                if let Some(top) = self.pico_menu.as_mut().and_then(|m| m.stack.last_mut()) {
                    top.1 = at;
                }
            }
            PicoKey::Middle => self.flash(text::PICO_NO_FUNCTION.to_string(), now),
            PicoKey::Lever => self.pico_menu = None,
            PicoKey::Forward => match self.pico_items(node).into_iter().nth(at).map(|i| i.next) {
                Some(Next::Open(next)) => {
                    let first = self.pico_current(next);
                    if let Some(menu) = self.pico_menu.as_mut() {
                        menu.stack.push((next, first));
                    }
                }
                Some(Next::Set(setting)) => {
                    self.pico_menu = None;
                    applied = self.pico_setting(session, setting, now);
                }
                None => {}
            },
        }
        applied
    }

    /// A message of the Pico front-end, for a few seconds.
    fn flash(&mut self, message: String, now: Duration) {
        self.notice = Some((message, now));
    }

    /// Applies an entry chosen at the end of the menu, as the board's own commands do.
    fn pico_setting(&mut self, session: &mut Session, setting: Setting, now: Duration) -> Applied {
        let before = self.prefs.clone();
        let notice = match setting {
            Setting::Mode(mode) => {
                return self.on_board_command(session, BoardCommand::Mode(mode), now);
            }
            Setting::Time(cadence) => {
                return self.on_board_command(session, BoardCommand::Time(cadence), now);
            }
            Setting::Power(Power::Off) => {
                return self.on_board_command(session, BoardCommand::PowerOff, now);
            }
            Setting::Power(Power::Restart) => {
                return self.on_board_command(session, BoardCommand::Restart, now);
            }
            Setting::Book(Some(file)) => {
                let index = self.books.iter().position(|b| b.file == file);
                match index {
                    Some(index) => {
                        return self.on_board_command(session, BoardCommand::Book(index), now);
                    }
                    None => return Applied::default(),
                }
            }
            Setting::Book(None) => {
                self.prefs.book = None;
                text::NO_BOOK.to_string()
            }
            Setting::Engine(index, level) => {
                let Some((opponent, vintage)) = self.board_engines().into_iter().nth(index) else {
                    return Applied::default();
                };
                self.prefs.opponent = opponent;
                if let Some(vintage) = vintage {
                    if vintage != self.prefs.vintage {
                        self.prefs.vintage_level =
                            femtochess_core::preferences::default_vintage_level(&vintage);
                    }
                    self.prefs.vintage = vintage;
                }
                match (opponent, level) {
                    (Opponent::HumanLike, Some(k)) => {
                        self.prefs.elo = maia_levels().get(k).copied().unwrap_or(self.prefs.elo);
                    }
                    (Opponent::Vintage, Some(k)) => self.prefs.vintage_level = k as u8 + 1,
                    _ => {}
                }
                text::engine_chosen(&self.opponent_name(&self.prefs))
            }
            Setting::Sound(level) => {
                self.prefs.sound = level;
                format!(
                    "{}: {}",
                    text::PICO_SOUND,
                    crate::settings::sound_name(level)
                )
            }
            Setting::Voice(voice) => {
                let shown = voice.clone().unwrap_or_else(|| text::OFF.to_string());
                self.prefs.voice = voice;
                format!("{}: {shown}", text::PICO_VOICE)
            }
            Setting::Touch => {
                self.prefs.frontend = Frontend::Touch;
                String::new()
            }
            Setting::Turn(turn) => {
                let mut applied = self.apply(session, Command::OpenSetup, now);
                self.apply(session, Command::SetupTurn(turn), now);
                let started = self.apply(session, Command::StartFromSetup, now);
                applied.effects.extend(started.effects);
                if let Some(error) = self.setup.as_ref().and_then(|s| s.error.clone()) {
                    let closed = self.apply(session, Command::CloseSetup, now);
                    applied.effects.extend(closed.effects);
                    self.flash(error, now);
                }
                return applied;
            }
        };
        self.settle(session, before, notice, None, now)
    }
}

/// The last move, numbered, or that there is none.
fn last_move(session: &Session) -> String {
    let game = session.game();
    match (game.last_san(), game.last_move_number()) {
        (Some(san), Some(number)) => numbered(number, !game.current().turn(), &san.to_string()),
        _ => text::PICO_NO_MOVE.to_string(),
    }
}

/// A change to make on the board, short: "put ♞f6", "clear d5".
fn correction(c: &Correction) -> String {
    match *c {
        Correction::Put { square, piece } => {
            format!("{} {}{square}", text::PUT.to_lowercase(), figure(piece))
        }
        Correction::Clear { square } => format!("{} {square}", text::CLEAR.to_lowercase()),
    }
}

fn key(symbol: &'static str, label: &str, enabled: bool) -> PicoKeyView {
    PicoKeyView {
        symbol,
        label: label.to_string(),
        enabled,
    }
}

/// The Pico screen.
pub(crate) fn pico_view(session: &Session, ui: &Ui, opponent: &str, now: Duration) -> PicoView {
    let notice = ui.notice(now).map(str::to_string);
    if let Some(menu) = &ui.pico_menu
        && let Some(&(node, at)) = menu.stack.last()
    {
        let items = ui.pico_items(node);
        let mut path = vec![text::PICO_MENU.to_string()];
        for &(node, at) in &menu.stack[..menu.stack.len() - 1] {
            if let Some(item) = ui.pico_items(node).into_iter().nth(at) {
                path.push(item.label);
            }
        }
        let count = items.len();
        let detail = match notice {
            Some(notice) => PicoDetail::Text(notice),
            None if count <= 10 => PicoDetail::Dots { count, at },
            None => PicoDetail::Text(format!("{} / {count}", at + 1)),
        };
        return PicoView {
            top: path.join(" › "),
            main: items
                .into_iter()
                .nth(at)
                .map(|i| i.label)
                .unwrap_or_default(),
            accent: false,
            alert: false,
            detail,
            keys: vec![
                key("<", text::PICO_BACK, true),
                key("−", text::PICO_PREV, true),
                key("=", "—", false),
                key("+", text::PICO_NEXT, true),
                key(">", text::PICO_SELECT, true),
            ],
            lever: text::PICO_LEAVE_MENU.to_string(),
            menu: true,
        };
    }

    let remote = session.remote();
    let clock = session.clock();
    let clocks = PicoDetail::Clocks {
        white: dgt_clock(clock.remaining(Color::White, now)),
        black: dgt_clock(clock.remaining(Color::Black, now)),
        running: clock.running(),
    };
    let thinking = session.phase() == Phase::EngineThinking;
    let keys = vec![
        key("<", text::PICO_MOVE, true),
        key("−", text::PICO_SCORE, true),
        key(
            "=",
            if thinking {
                text::PICO_NOW
            } else {
                text::PICO_CLOCK
            },
            !remote,
        ),
        key("+", text::PICO_HINT, true),
        key(">", text::PICO_MENU_KEY, true),
    ];
    let mut view = PicoView {
        top: if session.clock_held() {
            text::PICO_CLOCK_STOPPED.to_string()
        } else {
            format!("{opponent} · {}", time_label(ui.prefs.cadence))
        },
        main: String::new(),
        accent: false,
        alert: false,
        detail: clocks,
        keys,
        lever: text::PICO_SWITCH_SIDES.to_string(),
        menu: false,
    };
    if let Some(corrections) = session.corrections() {
        view.alert = true;
        view.top = if clock.running().is_none() {
            text::PICO_CLOCK_STOPPED.to_string()
        } else {
            text::FIX_THE_BOARD.to_string()
        };
        view.main = corrections.first().map(correction).unwrap_or_default();
        view.detail = match corrections.get(1) {
            Some(next) => PicoDetail::Text(format!("{}: {}", text::PICO_THEN, correction(next))),
            None => PicoDetail::None,
        };
        return view;
    }
    match session.phase() {
        Phase::WaitingForStart => {
            view.top = text::FEMTOCHESS.to_string();
            view.main = notice.unwrap_or_else(|| text::PICO_SET_UP.to_string());
            view.detail = PicoDetail::Text(text::PICO_START_POSITION.to_string());
        }
        Phase::Over(end) => {
            view.main = notice.unwrap_or_else(|| {
                match end.winner() {
                    Some(Color::White) => "1-0",
                    Some(Color::Black) => "0-1",
                    None => "½-½",
                }
                .to_string()
            });
            view.detail = PicoDetail::Text(text::game_end(end, session.human()));
        }
        Phase::EngineMoveToPlay(m) => match notice {
            Some(notice) => view.main = notice,
            None => {
                let position = session.game().current();
                let san = femtochess_core::shakmaty::san::SanPlus::from_move(position.clone(), m);
                view.main = numbered(
                    position.fullmoves().get(),
                    position.turn(),
                    &san.to_string(),
                );
                view.accent = true;
            }
        },
        Phase::HumanToMove | Phase::EngineThinking => {
            view.main = notice.unwrap_or_else(|| {
                let shown = last_move(session);
                if session.game().ply_count() == 0 {
                    text::NEW_GAME.to_string()
                } else {
                    shown
                }
            });
        }
    }
    view
}

/// Whether the Pico screen replaces the touch screens: the game's, not the others opened.
pub(crate) fn shown(prefs: &Preferences) -> bool {
    prefs.frontend == Frontend::Pico
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{View, view};
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::clock::TimeControl;
    use femtochess_core::session::{Effect, Settings};
    use femtochess_core::shakmaty::{Board, Square};

    const T: fn(u64) -> Duration = Duration::from_millis;

    fn pico() -> (Session, Ui) {
        let mut s = Session::new(Settings::default());
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            T(0),
        );
        let prefs = Preferences {
            frontend: Frontend::Pico,
            ..Preferences::default()
        };
        (s, Ui::new(prefs, vec![Opponent::HumanLike], 1))
    }

    fn shown(s: &Session, ui: &Ui, now: Duration) -> PicoView {
        match view(s, ui, "Maia 1500", now) {
            View::Pico(p) => p,
            other => panic!("not the Pico screen: {other:?}"),
        }
    }

    fn press(s: &mut Session, ui: &mut Ui, key: PicoKey, now: Duration) -> Applied {
        ui.apply(s, Command::Pico(key), now)
    }

    #[test]
    fn the_game_line_and_its_keys() {
        let (mut s, mut ui) = pico();
        let p = shown(&s, &ui, T(10));
        assert_eq!(p.top, "Maia 1500 · 15+10");
        assert_eq!(p.main, "New game");
        assert!(
            matches!(&p.detail, PicoDetail::Clocks { white, running: Some(Color::White), .. } if white == "0:15:00")
        );
        assert_eq!(
            p.keys.iter().map(|k| k.label.as_str()).collect::<Vec<_>>(),
            ["move", "score", "clock", "hint", "menu"]
        );
        press(&mut s, &mut ui, PicoKey::Back, T(20));
        assert_eq!(shown(&s, &ui, T(30)).main, "no move");

        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), T(5000));
        assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
        let p = shown(&s, &ui, T(5010));
        assert_eq!(p.main, "1.e4");
        assert_eq!(
            p.keys[2].label, "now",
            "while the engine thinks, `=` makes it move"
        );
        let applied = press(&mut s, &mut ui, PicoKey::Middle, T(5020));
        assert!(matches!(applied.effects.as_slice(), [Effect::MoveNow]));
    }

    #[test]
    fn the_clock_stops_and_starts_again() {
        let (mut s, mut ui) = pico();
        press(&mut s, &mut ui, PicoKey::Middle, T(1000));
        let p = shown(&s, &ui, T(1010));
        assert_eq!(p.top, "Clock stopped");
        assert!(matches!(p.detail, PicoDetail::Clocks { running: None, .. }));
        press(&mut s, &mut ui, PicoKey::Middle, T(2000));
        assert_eq!(s.clock().running(), Some(Color::White));
    }

    #[test]
    fn the_lever_switches_sides() {
        let (mut s, mut ui) = pico();
        let applied = press(&mut s, &mut ui, PicoKey::Lever, T(1000));
        assert!(
            applied
                .effects
                .iter()
                .any(|e| matches!(e, Effect::Search { .. }))
        );
        assert_eq!(s.human(), Color::Black);
        assert_eq!(shown(&s, &ui, T(1010)).main, "You play Black");
    }

    /// Through the menu: `+` and `−` go round, `>` opens and chooses, `<` goes back up.
    #[test]
    fn the_menu() {
        let (mut s, mut ui) = pico();
        press(&mut s, &mut ui, PicoKey::Forward, T(100));
        let p = shown(&s, &ui, T(110));
        assert_eq!(
            (p.top.as_str(), p.main.as_str(), p.menu),
            ("Menu", "Mode", true)
        );
        assert!(matches!(p.detail, PicoDetail::Dots { count: 6, at: 0 }));
        press(&mut s, &mut ui, PicoKey::Minus, T(120));
        assert_eq!(shown(&s, &ui, T(130)).main, "System");
        press(&mut s, &mut ui, PicoKey::Plus, T(140));
        press(&mut s, &mut ui, PicoKey::Plus, T(150));
        press(&mut s, &mut ui, PicoKey::Plus, T(160));
        assert_eq!(shown(&s, &ui, T(170)).main, "Time");
        // Opens on the current kind: 15+10 is Fischer.
        press(&mut s, &mut ui, PicoKey::Forward, T(180));
        let p = shown(&s, &ui, T(190));
        assert_eq!(
            (p.top.as_str(), p.main.as_str()),
            ("Menu › Time", "Fischer")
        );
        press(&mut s, &mut ui, PicoKey::Forward, T(200));
        assert_eq!(shown(&s, &ui, T(210)).main, "15+10");
        press(&mut s, &mut ui, PicoKey::Minus, T(220));
        assert_eq!(shown(&s, &ui, T(230)).main, "10+5");
        let applied = press(&mut s, &mut ui, PicoKey::Forward, T(240));
        assert!(applied.preferences_changed);
        assert_eq!(
            ui.preferences().cadence,
            Cadence::Game(TimeControl::fischer(10, 5))
        );
        let p = shown(&s, &ui, T(250));
        assert!(!p.menu, "chosen: the menu closes");
        assert_eq!(p.main, "Clock: 10+5");
        assert_eq!(
            s.clock().remaining(Color::White, T(240)),
            Duration::from_secs(600)
        );

        // Back up, then out.
        press(&mut s, &mut ui, PicoKey::Forward, T(300));
        press(&mut s, &mut ui, PicoKey::Forward, T(310));
        press(&mut s, &mut ui, PicoKey::Back, T(320));
        press(&mut s, &mut ui, PicoKey::Back, T(330));
        assert!(!shown(&s, &ui, T(340)).menu);
    }

    /// Engine › Maia opens on its Elo; choosing one sets it.
    #[test]
    fn maias_level_from_the_menu() {
        let (mut s, mut ui) = pico();
        press(&mut s, &mut ui, PicoKey::Forward, T(100));
        for _ in 0..4 {
            press(&mut s, &mut ui, PicoKey::Plus, T(110));
        }
        assert_eq!(shown(&s, &ui, T(120)).main, "Engine");
        press(&mut s, &mut ui, PicoKey::Forward, T(130));
        assert_eq!(shown(&s, &ui, T(140)).main, "Maia");
        press(&mut s, &mut ui, PicoKey::Forward, T(150));
        let p = shown(&s, &ui, T(160));
        assert_eq!(p.main, "Elo 1500");
        assert!(matches!(&p.detail, PicoDetail::Text(t) if t == "10 / 21"));
        press(&mut s, &mut ui, PicoKey::Plus, T(170));
        press(&mut s, &mut ui, PicoKey::Forward, T(180));
        assert_eq!(ui.preferences().elo, 1600);
    }

    #[test]
    fn a_wrong_board_and_the_way_back_to_the_touch_screen() {
        let (mut s, mut ui) = pico();
        // A pawn two squares too far: no move.
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E6, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), T(1000));
        s.on_tick(T(5000));
        let p = shown(&s, &ui, T(5000));
        assert!(p.alert);
        assert_eq!(p.main, "put ♙e2");
        assert!(matches!(&p.detail, PicoDetail::Text(t) if t == "then: clear e6"));

        ui.apply(&mut s, Command::ToggleFrontend, T(6000));
        assert_eq!(ui.preferences().frontend, Frontend::Touch);
        assert!(!matches!(view(&s, &ui, "Maia", T(6000)), View::Pico(_)));
    }
}
