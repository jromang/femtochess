//! What the player leaves on the card: their games as PGN, their progress.

use femtochess_core::session::FinishedGame;
use femtochess_core::shakmaty::Color;
use femtochess_core::{estimate, pgn, puzzle, repertoire, zones};
use femtochess_platform::DateTime;
use femtochess_ui_model::HostEvent;

use crate::{App, games};

impl App {
    /// Writes a game to `games/` on the card; a resumed game overwrites its own file.
    pub(super) fn save(&mut self, finished: &FinishedGame) {
        if !self.records.writes() {
            return;
        }
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = self.clocks.utc().map(|s| zone.local(s));
        let Some(path) = self.records.game_path(finished.id, date.as_ref()) else {
            return;
        };
        // The tutor's verdict on the game's last move too (a move that ends the game is saved at
        // once), and its waiting ones given.
        self.tell(HostEvent::Saving);
        let text = self.pgn(finished);
        self.records.keep_personal(&path, &text);
        if !finished.online
            && finished.end.is_some()
            && !self.session.watching()
            && !self.session.replaying()
        {
            self.tell(HostEvent::Sharing(
                femtochess_ui_model::ShareNews::Finished(text),
            ));
        }
    }

    /// The game on the board as PGN text, with the tutor's marks and comments, as it would be
    /// saved now (for the scripted runs, which save nothing on the card).
    pub fn game_pgn(&self) -> String {
        self.pgn(&self.session.game_so_far())
    }

    /// A game as PGN text: its tags (the players, their ratings, the dates, the clock, the
    /// opening), its moves with the tutor's annotations.
    fn pgn(&self, finished: &FinishedGame) -> String {
        let tags = self.game_tags(finished);
        let mut annotations = self.ui.tutor_annotations(finished);
        self.ui.note_book_moves(finished, &mut annotations);
        self.ui.note_switches(finished, &mut annotations);
        pgn::write_annotated(&finished.game, &tags, finished.end, &annotations)
    }

    /// Analysis and personal notes stay on the device.
    pub(super) fn broadcast_pgn(&self) -> String {
        let finished = self.session.game_so_far();
        let mut tags = self.game_tags(&finished);
        tags.aids = None;
        pgn::write(&finished.game, &tags, finished.end)
    }

    fn game_tags(&self, finished: &FinishedGame) -> pgn::Tags {
        // The local date and time in the player's zone, and UTC's, when the clock knows them.
        let utc = self.clocks.utc();
        let zone = zones::named(&self.ui.preferences().time_zone);
        let date = utc.map(|s| zone.local(s));
        let utc = utc.map(DateTime::from_unix);
        // The player's rating when it is known; a guest has none.
        let (name, rating) = self.ui.signed(finished.id);
        let you = (name.to_string(), rating);
        let opponent = if finished.two_players || finished.online && !self.session.remote() {
            (self.invited_name(), None)
        } else {
            (self.roster.name().to_string(), self.roster.maia_elo())
        };
        let ((white, white_elo), (black, black_elo)) = match finished.human {
            Color::White => (you, opponent),
            Color::Black => (opponent, you),
        };
        let cadence = self.session.settings().cadence;
        let opening = self
            .ui
            .openings()
            .of_game(finished.game.positions())
            .cloned();
        let local = !finished.online && !self.session.watching() && !self.session.replaying();
        let mut tags = pgn::Tags {
            event: "FemtoChess game".into(),
            site: femtochess_ui_model::LOCAL_SITE.into(),
            date: date.map_or_else(|| games::UNKNOWN_DATE.to_string(), |d| d.pgn_date()),
            utc_date: utc.map(|d| d.pgn_date()),
            utc_time: utc.map(|d| d.pgn_time()),
            white,
            black,
            white_elo,
            black_elo,
            time_control: pgn::TimeTags::from_cadence(cadence),
            eco: opening.as_ref().map(|o| o.eco.clone()),
            opening: opening.map(|o| o.name),
            engine: (local && !finished.two_players).then_some(!finished.human),
            aids: local.then(|| {
                let used = finished.aids.to_text();
                if used.is_empty() { "none".into() } else { used }
            }),
        };
        if finished.online
            && let Some(online) = self.ui.online_tags(&self.session)
        {
            tags.event = online.event;
            tags.site = online.site;
            tags.white = online.white;
            tags.black = online.black;
            tags.white_elo = online.white_elo;
            tags.black_elo = online.black_elo;
            tags.time_control = Some(pgn::TimeTags::Shared(online.time_control));
        }
        tags
    }

    /// Keeps the player's progress in the puzzles.
    pub(super) fn save_puzzles(&mut self) {
        if let Some(progress) = self.ui.puzzle_progress() {
            let text = progress.to_toml();
            self.records.keep_personal(puzzle::PATH, &text);
        }
    }

    /// And in their openings.
    pub(super) fn save_repertoires(&mut self) {
        let text = self.ui.repertoires().to_toml();
        self.records.keep_personal(repertoire::PATH, &text);
    }

    /// And their rating by their games.
    pub(super) fn save_estimate(&mut self) {
        let text = self.ui.estimate().to_toml();
        self.records.keep_personal(estimate::PATH, &text);
    }
}
