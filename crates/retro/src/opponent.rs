//! Common engine adapter for machines that start from a cold snapshot.
use crate::follow::{Follower, Halt, Hands};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::Chess;
use std::time::Duration;

pub(crate) trait Program: Hands + Send + 'static {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
}

struct Opponent<M> {
    name: &'static str,
    fresh: M,
    level: String,
    follower: Follower<M>,
}

pub(crate) fn engine(set: &str, fresh: impl Program) -> Option<Box<dyn Engine>> {
    Some(Box::new(Opponent {
        name: crate::rom::engine_name(set)?,
        fresh,
        level: String::new(),
        follower: Follower::default(),
    }))
}

impl<M: Program> Engine for Opponent<M> {
    fn name(&self) -> &str {
        self.name
    }
    fn new_game(&mut self) {
        self.follower.clear();
    }
    fn set_option(&mut self, name: &str, value: &str) {
        if !self.follower.set_option(name, value)
            && name.eq_ignore_ascii_case("level")
            && self.level != value
        {
            value.trim().clone_into(&mut self.level);
            self.new_game();
        }
    }
    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }
    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let best = self.follower.find(
            || {
                let mut m = self.fresh.clone();
                m.start(&self.level, &stop)?;
                Ok(m)
            },
            position,
            history,
            crate::follow::longest(limits, position),
            &stop,
        )?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
