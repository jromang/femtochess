//! An explicit snapshot for spectators, independent of both the board and the saved game.

use std::time::Duration;

use femtochess_core::shakmaty::Square;
use femtochess_web::{
    Outcome,
    api::{Lesson, Reply, WebError},
};

use super::{App, diagram};

pub(super) struct Shared {
    pub(super) diagram: Lesson,
    expires: Duration,
    game: u64,
    ply: usize,
    revision: Option<u32>,
}

fn valid(mark: &str) -> bool {
    let square = |bytes: &[u8]| Square::from_ascii(bytes).is_ok();
    let bytes = mark.as_bytes();
    match bytes.len() {
        2 => square(bytes),
        4 => {
            let (start, end) = bytes.split_at(2);
            start != end && square(start) && square(end)
        }
        _ => false,
    }
}

impl App {
    pub(super) fn stop_diagram(&mut self) -> Reply {
        self.web.lesson = None;
        Reply::Done
    }

    pub(super) fn share_diagram(&mut self, lesson: Lesson) -> Outcome {
        self.not_online()?;
        diagram(&lesson.fen)?;
        if lesson.marks.len() > Square::ALL.len() || lesson.marks.iter().any(|mark| !valid(mark)) {
            return Err(WebError::InvalidMark);
        }
        self.web.lesson = Some(Shared {
            diagram: lesson,
            expires: self.now().saturating_add(Duration::from_secs(120)),
            game: self.session.game_id(),
            ply: self.session.game().ply_count(),
            revision: self.ui.local_players().map(|list| list.revision),
        });
        Ok(Reply::Done)
    }

    pub(super) fn expire_lesson(&mut self) {
        if let Some(shared) = &self.web.lesson
            && (self.now() >= shared.expires
                || self.session.remote()
                || self.session.browser_opponent()
                || self.session.game_id() != shared.game
                || self.session.game().ply_count() != shared.ply
                || self.ui.local_players().map(|list| list.revision) != shared.revision)
        {
            self.web.lesson = None;
        }
    }
}
