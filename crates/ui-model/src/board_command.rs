//! The settings that the player asks for on the board, with the queens (`femtochess_core`'s
//! commands), as PicoChess applies them.

use std::time::Duration;

use femtochess_core::commands::{self, BoardCommand, Mode};
use femtochess_core::preferences::{
    ELO_MAX, ELO_MIN, Opponent, Preferences, VINTAGE, default_vintage_level, vintage_levels,
};
use femtochess_core::session::{Effect, NOTE_DURATION, Phase, Session};
use femtochess_core::shakmaty::{Board, Position};

use crate::{Applied, Power, Ui, cadence, text};

impl Ui {
    /// A setting asked on the board ([`Effect::Command`]), as PicoChess applies it: for the
    /// games to come, and for the game on the board if no move has been played yet (its clock and
    /// its engine start again).
    pub fn on_board_command(
        &mut self,
        session: &mut Session,
        command: BoardCommand,
        now: Duration,
    ) -> Applied {
        let lang = self.language();
        let mut applied = Applied::default();
        let before = self.prefs.clone();
        let home = self.at_home(session);
        let mut mode_effects = Vec::new();
        let notice = match command {
            BoardCommand::Book(index) => {
                let Some(book) = self.books.get(index) else {
                    return applied;
                };
                self.prefs.book = Some(book.file.clone());
                let maia = self.plays() == Opponent::HumanLike;
                text::book_chosen(lang, &book.name, maia)
            }
            BoardCommand::Level(index) => match self.plays() {
                Opponent::HumanLike => {
                    let count = ((ELO_MAX - ELO_MIN) / 100 + 1) as usize;
                    self.prefs.elo = ELO_MIN + 100 * commands::spread(index, count) as u32;
                    // Set by hand: it no longer follows the player.
                    self.prefs.maia_follows = None;
                    text::maia_level_chosen(lang, self.prefs.elo)
                }
                Opponent::Vintage => {
                    let levels = vintage_levels(&self.prefs.vintage);
                    if levels.is_empty() {
                        return applied;
                    }
                    let level = commands::spread(index, levels.len());
                    self.prefs.vintage_level = level as u8 + 1;
                    text::vintage_level(lang, level as u8 + 1, levels[level].pace)
                }
                Opponent::Strong => text::full_strength(lang),
            },
            BoardCommand::Engine(index) => {
                let Some((opponent, vintage)) = self.board_engines().into_iter().nth(index) else {
                    return applied;
                };
                self.prefs.opponent = opponent;
                if let Some(vintage) = vintage {
                    self.prefs.chose_vintage(&vintage);
                    if vintage != self.prefs.vintage {
                        self.prefs.vintage_level = default_vintage_level(&vintage);
                        self.prefs.vintage_module = "auto".into();
                        self.prefs.vintage = vintage;
                    }
                }
                text::engine_chosen(lang, &self.opponent_name(&self.prefs))
            }
            BoardCommand::Mode(mode) => {
                let (notice, effects) = self.choose_mode(session, mode, now);
                mode_effects = effects;
                notice
            }
            BoardCommand::Time(cadence) => {
                self.prefs.cadence = cadence;
                // A vintage program keeps its level's clocks.
                session.set_cadence(self.prefs.game_cadence());
                let (name, value) = cadence::summary(lang, cadence);
                text::setting_chosen(lang, &name, &value)
            }
            BoardCommand::PowerOff => {
                applied.power = Some(Power::Off);
                text::switching_off(lang)
            }
            BoardCommand::Restart => {
                applied.power = Some(Power::Restart);
                text::restarting(lang)
            }
        };
        self.notice = Some((notice, now + NOTE_DURATION));
        applied.preferences_changed = self.prefs != before;
        let plays = |p: &Preferences| {
            (
                p.opponent,
                p.vintage.clone(),
                p.vintage_level,
                p.vintage_module.clone(),
                p.elo,
                p.cadence,
            )
        };
        let unplayed = matches!(
            session.phase(),
            Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
        ) && !session.remote()
            && !session.replaying()
            && session.game().ply_count() == 0
            && session.game().positions()[0].board() == &Board::new();
        if unplayed && plays(&self.prefs) != plays(&before) {
            session.set_cadence(self.prefs.game_cadence());
            applied.effects = session.new_game(session.human(), now);
        }
        applied.effects.splice(0..0, mode_effects);
        if home {
            self.after_board_command(session, command);
        }
        applied
    }

    /// The modes this board offers: against the engine always; with Gaia's network, Gaia
    /// thinking on the player's time (when it is the opponent) and Gaia watching.
    pub(crate) fn modes(&self) -> Vec<Mode> {
        let mut modes = vec![Mode::Normal];
        if self.offers(Opponent::Strong) {
            modes.extend([
                Mode::Brain,
                Mode::Analysis,
                Mode::Kibitz,
                Mode::Observe,
                Mode::Ponder,
            ]);
        }
        modes
    }

    /// Changes the mode, for the game on the board too: its notice and the session's effects.
    pub(crate) fn choose_mode(
        &mut self,
        session: &mut Session,
        mode: Mode,
        now: Duration,
    ) -> (String, Vec<Effect>) {
        let lang = self.language();
        if !self.modes().contains(&mode) {
            let notice = if mode.watching() {
                text::needs_gaia(lang, mode)
            } else {
                text::mode_unavailable(lang, mode)
            };
            return (notice, Vec::new());
        }
        self.prefs.mode = mode;
        self.show_analysis = false;
        // Chosen for good: no longer Home's analysis for once.
        self.analysing_once = false;
        (text::mode_chosen(lang, mode), session.set_mode(mode, now))
    }

    /// The engines the board picks from, black queen on a6 … h6: Maia, Gaia, then the historical
    /// programs this board can play, as far as each is there.
    pub(crate) fn board_engines(&self) -> Vec<(Opponent, Option<String>)> {
        let mut engines = Vec::new();
        for opponent in [Opponent::HumanLike, Opponent::Strong] {
            if self.offers(opponent) {
                engines.push((opponent, None));
            }
        }
        if self.offers(Opponent::Vintage) {
            for name in VINTAGE
                .iter()
                .filter(|v| self.vintages.iter().any(|w| w == *v))
            {
                engines.push((Opponent::Vintage, Some(name.to_string())));
            }
        }
        engines
    }
}

#[cfg(test)]
mod tests;
