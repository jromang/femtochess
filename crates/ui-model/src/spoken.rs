//! The voice commands (#104): what the player says, at a touch of the microphone's button, and
//! what the screens make of it (mockup "Commandes vocales : toucher pour parler").
//!
//! The host has the microphones and the network: it is asked to [listen](Listening::To) for the
//! answers to a [`Question`], and tells what was understood ([`VoiceNews`]). With an e-board, the
//! voice gives orders only, and the pieces say the moves. Without one, the player's voice leads
//! the game: the moves said are played at once, on an ordinary chessboard or in their head, and
//! the opponent's need nothing more than to be told.

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::preferences::{Opponent, VoiceCommands};
use femtochess_core::session::{NOTE_DURATION, Phase, PlayedMove, Session};
use femtochess_core::shakmaty::{Chess, Color, File, Move, Position, Role, Square};
use femtochess_platform::{Part, Presence};
use femtochess_voice_commands::{
    Answer, Difference, Meaning, Order, Question, Understood, castling_name, order_name,
    piece_name, radio_word,
};

use crate::board::figurine;
use crate::command::{GameCommand, OnlineCommand, TalkCommand};
use crate::home::HomeAt;
use crate::navigation::{Asked, Touch};
use crate::settings::{RowKind, SettingsPage, SettingsRow, SettingsView};
use crate::{Action, Applied, Command, Language, Ui, format_clock, text};

/// How long a phrase understood stays in the news' place.
const SHOWN: Duration = Duration::from_secs(6);

/// What the host's microphones are to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Listening {
    /// Listen until a phrase is said, and tell which answer to this it is.
    To(Question),
    Stop,
}

/// What the host heard.
#[derive(Clone, Debug, PartialEq)]
pub enum VoiceNews {
    /// How loud the voice is, in hundredths.
    Level(u8),
    /// Nobody spoke, or the microphones do not work.
    Nothing,
    Understood(Answer),
}

/// What the device tells aloud when it is asked to.
#[derive(Clone, Debug, PartialEq)]
pub enum Aloud {
    /// This move, from this position.
    Move(Box<Chess>, Move),
    /// Where this piece stands.
    Piece(Role, Square),
}

/// The voice commands' part of the game's screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TalkView {
    /// Nothing listens here.
    #[default]
    Absent,
    /// The microphone's button alone, for the orders.
    Button,
    /// The microphone's button with what it does, for the moves too.
    Offer(String),
    Listening {
        title: String,
        /// What may be said.
        hint: String,
        /// The voice's, in hundredths.
        level: u8,
    },
    /// Which of two moves was said: each as it is told apart, and as it is written.
    Which {
        title: String,
        moves: [(String, String); 2],
    },
    /// Whether the player means it.
    Sure { title: String, hint: String },
    Missed {
        title: String,
        hint: String,
        again: String,
    },
}

/// What ends a game, asked for again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Resign,
    Draw,
}

/// What an answer is waited for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    /// A move, an order.
    Turn,
    Which([Move; 2]),
    Sure(End),
}

/// Where the talk is.
#[derive(Clone, Debug, Default, PartialEq)]
enum Talk {
    #[default]
    Quiet,
    /// An answer is waited for, the microphones listening or not (a touch answers too).
    Asking { about: About, level: Option<u8> },
    /// None of what may be said.
    Missed,
    /// This was said, and played.
    Heard { words: String, until: Duration },
}

/// The voice commands' state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Spoken {
    /// The languages whose network is on the card, by their codes.
    languages: Vec<String>,
    /// An e-board answers.
    board: bool,
    /// The game that the voice leads, by its number.
    leads: Option<u64>,
    talk: Talk,
    /// The game as it was when the talk began: it ends with any change.
    at: HomeAt,
}

impl Spoken {
    pub(crate) fn set_languages(&mut self, languages: Vec<String>) {
        self.languages = languages;
    }

    fn listens(&self) -> bool {
        matches!(self.talk, Talk::Asking { level: Some(_), .. })
    }

    /// Ends the talk: what the microphones are to do.
    fn hush(&mut self) -> Option<Listening> {
        let listened = self.listens();
        self.talk = Talk::Quiet;
        listened.then_some(Listening::Stop)
    }
}

/// A local game that the player plays now, whoever is to move. Not against someone in a browser:
/// nothing said is taken back from them.
fn playing(session: &Session) -> bool {
    !session.remote()
        && !session.browser_opponent()
        && !session.replaying()
        && !session.suspended()
        && session.interrupted_offer().is_none()
        && matches!(session.mode(), Mode::Normal | Mode::Brain)
        && matches!(
            session.phase(),
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        )
}

impl Ui {
    // ---- When it listens ----

    /// The voice commands work: the device has all they need, and the player wants them.
    fn hears(&self) -> bool {
        self.prefs.voice_commands != VoiceCommands::Off
            && self.missing(Part::Microphone).is_none()
            && self.speaks_theirs()
    }

    /// Their network of the screens' language is on the card.
    fn speaks_theirs(&self) -> bool {
        let code = self.language().code();
        self.spoken
            .languages
            .iter()
            .any(|language| language == code)
    }

    /// The moves of the game are said, not made on an e-board.
    pub fn led_by_voice(&self, session: &Session) -> bool {
        self.spoken.leads == Some(session.game_id()) && playing(session)
    }

    /// The player may say a move now: the game is theirs to lead, or would be once they do.
    fn may_say_moves(&self, session: &Session) -> bool {
        playing(session)
            && (self.led_by_voice(session) || !self.spoken.board)
            && self.puzzle().is_none()
            && self.opening_line().is_none()
    }

    /// An e-board answers, or no longer does.
    pub(crate) fn board_link(&mut self, there: bool) {
        self.spoken.board = there;
    }

    /// The e-board shows the game that the voice led: its pieces lead it from now on.
    pub(crate) fn board_leads(&mut self) {
        self.spoken.leads = None;
    }

    /// The player started a game: without an e-board, they say it.
    pub(crate) fn lead_by_voice(&mut self, session: &Session) {
        if self.hears() && !self.spoken.board {
            self.spoken.leads = Some(session.game_id());
        }
    }

    /// Time passes. A game that the voice leads needs no piece moved: the opponent's move is on
    /// the board as soon as it is chosen. The talk ends once the game is no longer as it was.
    pub(crate) fn voice_follow(&mut self, session: &mut Session, now: Duration) -> Applied {
        let mut applied = Applied::default();
        if self.led_by_voice(session)
            && (matches!(session.phase(), Phase::EngineMoveToPlay(_))
                || session.board_lost()
                || session.actual_board() != Some(session.game().current().board()))
        {
            applied.effects = session.keyboard_position(None, now);
        }
        let over = match &self.spoken.talk {
            Talk::Quiet => false,
            Talk::Heard { until, .. } => now >= *until || self.spoken.at != HomeAt::of(session),
            Talk::Asking { .. } | Talk::Missed => self.spoken.at != HomeAt::of(session),
        };
        if over {
            applied.listening = self.spoken.hush();
        }
        applied
    }

    /// A touch elsewhere ends the talk.
    pub(crate) fn end_talk(&mut self) -> Option<Listening> {
        self.spoken.hush()
    }

    // ---- What is said ----

    pub(crate) fn talk_command(&mut self, command: TalkCommand, touch: &mut Touch<'_>) {
        let before = std::mem::take(&mut self.spoken.talk);
        let listened = matches!(before, Talk::Asking { level: Some(_), .. });
        touch.applied.listening = listened.then_some(Listening::Stop);
        match (command, before) {
            (TalkCommand::Speak, _) => {
                if self.hears() && self.offers_talk(touch.session) {
                    self.ask_aloud(About::Turn, touch);
                }
            }
            (TalkCommand::StopSpeaking, _) => {}
            (TalkCommand::NotWhatISaid, _) => {
                touch.applied.effects = touch.session.unhear(touch.now);
            }
            (
                TalkCommand::PickSaid(i),
                Talk::Asking {
                    about: About::Which(moves),
                    ..
                },
            ) => {
                if let Some(&m) = moves.get(i) {
                    self.play_said(m, String::new(), touch);
                }
            }
            (
                TalkCommand::SureOfIt,
                Talk::Asking {
                    about: About::Sure(end),
                    ..
                },
            ) => {
                self.end_game(end, touch);
            }
            (TalkCommand::PickSaid(_) | TalkCommand::SureOfIt, _) => {}
        }
    }

    /// Waits for an answer, the microphones listening.
    fn ask_aloud(&mut self, about: About, touch: &mut Touch<'_>) {
        let question = self.question(about, touch.session);
        touch.applied.listening = Some(Listening::To(question));
        self.spoken.at = HomeAt::of(touch.session);
        self.spoken.talk = Talk::Asking {
            about,
            level: Some(0),
        };
    }

    fn question(&self, about: About, session: &Session) -> Question {
        let position = session.game().current();
        match about {
            About::Turn => {
                let orders = Order::ALL.into_iter().filter(|&order| order != Order::Yes);
                if session.phase() == Phase::HumanToMove && self.may_say_moves(session) {
                    Question::Turn(position.clone(), orders.collect())
                } else {
                    Question::Orders(orders.collect())
                }
            }
            About::Which(moves) => Question::Which(position.clone(), moves),
            About::Sure(_) => Question::Orders(vec![Order::Yes, Order::No, Order::Cancel]),
        }
    }

    /// What the host heard, while the microphones listen.
    pub(crate) fn on_voice(
        &mut self,
        session: &mut Session,
        news: VoiceNews,
        now: Duration,
    ) -> Applied {
        let mut touch = Touch {
            session,
            now,
            asked: Asked::Nothing,
            applied: Applied::default(),
        };
        let Talk::Asking {
            about,
            level: Some(_),
        } = self.spoken.talk
        else {
            return touch.applied;
        };
        let deaf = Talk::Asking { about, level: None };
        self.spoken.talk = match news {
            VoiceNews::Level(level) => Talk::Asking {
                about,
                level: Some(level),
            },
            // What was asked waits for a touch.
            VoiceNews::Nothing | VoiceNews::Understood(Answer::Missed) if about != About::Turn => {
                deaf
            }
            VoiceNews::Nothing => Talk::Quiet,
            VoiceNews::Understood(Answer::Missed) => Talk::Missed,
            VoiceNews::Understood(Answer::Unsure(moves)) => {
                self.ask_aloud(About::Which(moves), &mut touch);
                return touch.applied;
            }
            VoiceNews::Understood(Answer::Heard(Understood { meaning, words })) => {
                self.spoken.talk = Talk::Quiet;
                match meaning {
                    Meaning::Move(m) => self.play_said(m, words, &mut touch),
                    Meaning::Order(order) => self.obey(order, about, &mut touch),
                }
                return touch.applied;
            }
        };
        touch.applied
    }

    /// Plays the move said, at once: "no" takes it back.
    fn play_said(&mut self, m: Move, words: String, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        if !self.may_say_moves(session) {
            return;
        }
        self.spoken.leads = Some(session.game_id());
        // The game was waiting for its e-board: it goes on without.
        touch
            .applied
            .effects
            .extend(session.keyboard_position(None, now));
        let plies = session.game().ply_count();
        let played = session.keyboard_position(Some(m), now);
        touch.applied.effects.extend(played);
        if session.game().ply_count() > plies {
            self.show_game();
            self.spoken.at = HomeAt::of(session);
            self.spoken.talk = Talk::Heard {
                words,
                until: now + SHOWN,
            };
        }
    }

    fn obey(&mut self, order: Order, about: About, touch: &mut Touch<'_>) {
        match order {
            Order::Yes => {
                if let About::Sure(end) = about {
                    self.end_game(end, touch);
                }
            }
            // What was asked is over. Out of any question, the last move was not the one said.
            Order::No if about == About::Turn => {
                if self.led_by_voice(touch.session) {
                    self.take_back(touch);
                } else {
                    self.spoken.talk = Talk::Missed;
                }
            }
            Order::No | Order::Cancel => {}
            Order::Hint => {
                if self.offers(Opponent::Strong) && !touch.session.remote() {
                    self.game_command(GameCommand::Hint, touch);
                } else {
                    self.say_on_screen(text::no_gaia(self.language()), touch.now);
                }
            }
            Order::TakeBack => self.take_back(touch),
            Order::MoveNow => self.game_command(GameCommand::MoveNow, touch),
            Order::Repeat | Order::LastMove => touch.applied.aloud = last_move(touch.session),
            Order::Draw => self.ask_aloud(About::Sure(End::Draw), touch),
            Order::Resign => self.ask_aloud(About::Sure(End::Resign), touch),
            Order::TimeLeft => {
                let clock = touch.session.clock();
                if clock.timed() {
                    let left = clock.remaining(touch.session.human(), touch.now);
                    let left = text::time_left(self.language(), &format_clock(left));
                    self.say_on_screen(left, touch.now);
                }
            }
            Order::WhereIsTheQueen => self.tell_queens(touch),
        }
    }

    fn take_back(&mut self, touch: &mut Touch<'_>) {
        let effects = touch.session.unhear(touch.now);
        if effects.is_empty() {
            self.game_command(GameCommand::Undo, touch);
        } else {
            touch.applied.effects = effects;
        }
    }

    fn end_game(&mut self, end: End, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        if session.remote() {
            // Said twice already.
            touch.asked = Asked::Resign;
            let command = match end {
                End::Resign => OnlineCommand::Resign,
                End::Draw => OnlineCommand::OfferDraw,
            };
            self.online_command(command, touch);
            return;
        }
        touch.applied.effects = match end {
            End::Resign => session.resign(now),
            End::Draw => session.agree_draw(now),
        };
    }

    /// The player's queen aloud, both on the screen.
    fn tell_queens(&mut self, touch: &mut Touch<'_>) {
        let session = &*touch.session;
        let board = session.game().current().board();
        let of = |color: Color| board.by_color(color) & board.queens();
        let human = session.human();
        let written = |color: Color| {
            let squares: Vec<String> = of(color).into_iter().map(|s| s.to_string()).collect();
            if squares.is_empty() {
                "–".to_string()
            } else {
                squares.join(", ")
            }
        };
        let queens = text::queens(self.language(), &written(human), &written(!human));
        touch.applied.aloud = of(human).first().map(|s| Aloud::Piece(Role::Queen, s));
        self.say_on_screen(queens, touch.now);
    }

    fn say_on_screen(&mut self, text: String, now: Duration) {
        self.notice = Some((text, now + 2 * NOTE_DURATION));
    }

    // ---- What it shows ----

    /// The microphone has its place on the game's screen.
    fn offers_talk(&self, session: &Session) -> bool {
        self.hears() && (playing(session) || self.online_in_progress(session).is_some())
    }

    /// The voice commands' part of the game's screen.
    pub(crate) fn talk_view(&self, session: &Session) -> TalkView {
        let lang = self.language();
        let moves = session.phase() == Phase::HumanToMove && self.may_say_moves(session);
        match &self.spoken.talk {
            _ if !self.offers_talk(session) => TalkView::Absent,
            Talk::Quiet if moves => TalkView::Offer(text::touch_and_speak(lang)),
            Talk::Quiet => TalkView::Button,
            Talk::Heard { .. } => TalkView::Absent,
            Talk::Missed => TalkView::Missed {
                title: text::not_understood(lang),
                hint: if moves {
                    let example = said_example(lang, radio_word(lang, File::A), " ");
                    text::try_radio(lang, &example)
                } else {
                    said_orders(lang)
                },
                again: text::try_again(lang),
            },
            Talk::Asking { about, level } => match about {
                About::Turn => TalkView::Listening {
                    title: text::listening(lang),
                    hint: if moves {
                        let a_move = said_example(lang, "a", "");
                        text::may_say(
                            lang,
                            &a_move,
                            order_name(lang, Order::Hint),
                            order_name(lang, Order::Repeat),
                        )
                    } else {
                        said_orders(lang)
                    },
                    level: level.unwrap_or_default(),
                },
                About::Which(moves) => which_view(lang, session, *moves),
                About::Sure(end) => TalkView::Sure {
                    title: match end {
                        End::Resign => text::resign_sure(lang),
                        End::Draw => text::draw_sure(lang),
                    },
                    hint: text::yes_or_no(
                        lang,
                        order_name(lang, Order::Yes),
                        order_name(lang, Order::No),
                    ),
                },
            },
        }
    }

    /// The phrase just understood and played.
    pub(crate) fn words_heard(&self) -> Option<&str> {
        match &self.spoken.talk {
            Talk::Heard { words, .. } => Some(words),
            _ => None,
        }
    }

    /// The buttons under the talk, in the game's place.
    pub(crate) fn talk_actions(&self, session: &Session) -> Option<Vec<Action>> {
        if !self.offers_talk(session) {
            return None;
        }
        let lang = self.language();
        Some(match &self.spoken.talk {
            Talk::Quiet | Talk::Missed => return None,
            Talk::Heard { .. } => vec![Action::new(
                text::not_what_i_said(lang),
                Command::NotWhatISaid,
            )],
            Talk::Asking { about, .. } => match about {
                About::Turn => vec![Action::new(text::cancel(lang), Command::StopSpeaking)],
                About::Which(_) => {
                    vec![Action::new(text::neither_move(lang), Command::StopSpeaking)]
                }
                About::Sure(end) => vec![
                    Action::new(text::voice_no(lang), Command::StopSpeaking),
                    Action::new(
                        match end {
                            End::Resign => text::resign_yes(lang),
                            End::Draw => text::draw_yes(lang),
                        },
                        Command::SureOfIt,
                    ),
                ],
            },
        })
    }

    // ---- Settings › Voice commands ----

    /// The settings' row; none on a device without microphones.
    pub(crate) fn spoken_row(&self) -> Option<SettingsRow> {
        let lang = self.language();
        if self.capabilities.presence(Part::Microphone) == Presence::Absent {
            return None;
        }
        let why = self
            .missing(Part::Microphone)
            .or_else(|| (!self.speaks_theirs()).then(|| text::voice_commands_not_yet(lang)));
        let value = match self.prefs.voice_commands {
            VoiceCommands::Off => text::voice_commands_off(lang),
            VoiceCommands::Touch => text::touch_to_speak(lang),
        };
        let title = text::voice_commands(lang);
        Some(SettingsRow::new(title, value, Command::OpenVoiceCommands).unless(why))
    }

    pub(crate) fn spoken_page(&self) -> Option<SettingsPage> {
        let row = self.spoken_row()?;
        row.enabled.then_some(SettingsPage::VoiceCommands)
    }

    pub(crate) fn spoken_settings(&self) -> SettingsView {
        let lang = self.language();
        let mode = |label: String, about: String, mode: Option<VoiceCommands>| SettingsRow {
            kind: RowKind::Choice(mode == Some(self.prefs.voice_commands)),
            enabled: mode.is_some(),
            ..SettingsRow::new(
                label,
                about,
                Command::SetVoiceCommands(mode.unwrap_or_default()),
            )
        };
        SettingsView {
            title: text::voice_commands(lang),
            rows: vec![
                mode(
                    text::touch_to_speak(lang),
                    text::touch_to_speak_about(lang),
                    Some(VoiceCommands::Touch),
                ),
                mode(text::after_femto(lang), text::later(lang), None),
                mode(text::always_listening(lang), text::later(lang), None),
                mode(
                    text::voice_commands_off(lang),
                    text::voice_commands_off_about(lang),
                    Some(VoiceCommands::Off),
                ),
                SettingsRow {
                    kind: RowKind::Link,
                    ..SettingsRow::new(
                        text::what_to_say(lang),
                        String::new(),
                        Command::OpenWhatToSay,
                    )
                },
            ],
        }
    }

    /// What may be said, in the words that are understood.
    pub(crate) fn sayings_view(&self) -> SayingsView {
        let lang = self.language();
        let orders = |orders: &[Order]| {
            let names: Vec<&str> = orders.iter().map(|&o| order_name(lang, o)).collect();
            names.join(" · ")
        };
        let delta = radio_word(lang, File::D);
        let radio: Vec<&str> = File::ALL.iter().map(|&f| radio_word(lang, f)).collect();
        let moves = format!(
            "{} f3 · {delta} 4 · {}",
            piece_name(lang, Role::Knight),
            castling_name(lang)
        );
        SayingsView {
            title: text::what_to_say(lang),
            sayings: vec![
                (text::say_a_move(lang), moves),
                (text::say_letters(lang), radio.join(" ")),
                (
                    text::say_a_question(lang),
                    orders(&[Order::Repeat, Order::WhereIsTheQueen, Order::TimeLeft]),
                ),
                (
                    text::say_an_order(lang),
                    orders(&[
                        Order::Hint,
                        Order::TakeBack,
                        Order::Draw,
                        Order::MoveNow,
                        Order::Resign,
                    ]),
                ),
            ],
        }
    }
}

/// Settings › Voice commands › What to say: a heading, and what goes under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SayingsView {
    pub title: String,
    pub sayings: Vec<(String, String)>,
}

/// "bishop a4", "bishop Alpha 4".
fn said_example(lang: Language, file: &str, between: &str) -> String {
    format!("{} {file}{between}4", piece_name(lang, Role::Bishop))
}

fn said_orders(lang: Language) -> String {
    let name = |order| order_name(lang, order);
    text::may_say(
        lang,
        name(Order::Repeat),
        name(Order::Hint),
        name(Order::TakeBack),
    )
}

fn last_move(session: &Session) -> Option<Aloud> {
    let game = session.game();
    let m = *game.moves().last()?;
    let before = game.positions().iter().rev().nth(1)?;
    Some(Aloud::Move(Box::new(before.clone()), m))
}

/// The two moves, by what tells them apart: "Bravo 4", "Delta 4".
fn which_view(lang: Language, session: &Session, moves: [Move; 2]) -> TalkView {
    let position = session.game().current();
    let written = moves.map(|m| {
        let san = PlayedMove::new(position, m, false).san.to_string();
        figurine(&san, position.turn())
    });
    let capital = |word: &str| {
        let mut letters = word.chars();
        let first = letters.next().map(|c| c.to_uppercase().to_string());
        first.unwrap_or_default() + letters.as_str()
    };
    // In a word for the title, and with the rest of the square for the buttons.
    let [first, second] = moves;
    let to = [first.to(), second.to()];
    let apart: Option<([String; 2], [String; 2])> = match Difference::between(moves) {
        Difference::Pieces(roles) => {
            let names = roles.map(|role| capital(piece_name(lang, role)));
            Some((names.clone(), names))
        }
        Difference::Files(files) => {
            let names = files.map(|file| radio_word(lang, file).to_string());
            let mut long = names.clone();
            if to[0] != to[1] {
                for (name, to) in long.iter_mut().zip(to) {
                    *name = format!("{name} {}", to.rank());
                }
            }
            Some((names, long))
        }
        Difference::Ranks(ranks) => {
            let names = ranks.map(|rank| rank.to_string());
            let mut long = names.clone();
            if to[0] != to[1] {
                for (name, to) in long.iter_mut().zip(to) {
                    *name = format!("{} {}", radio_word(lang, to.file()), to.rank());
                }
            }
            Some((names, long))
        }
        Difference::Other => None,
    };
    let (short, long) = apart.unwrap_or_else(|| (written.clone(), written.clone()));
    let [a, b] = long;
    let [c, d] = written;
    TalkView::Which {
        title: text::which_move(lang, &short[0], &short[1]),
        moves: [(a, c), (b, d)],
    }
}

#[cfg(test)]
mod tests;
