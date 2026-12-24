//! The player's rating, estimated from their games against opponents of known strength (#137):
//! Maia at its level, the vintage programs the catalogue rates. It moves after each game
//! ([`crate::rating`]), and is kept on the card.

use shakmaty::{Chess, Color};

use crate::rating::{LOWEST, Outcome, Rating, SUREST, UNKNOWN};
use crate::session::FinishedGame;

/// Where it is kept on the card.
pub const PATH: &str = "config/rating.toml";

/// How sure Maia's level is: its rating is that of the players it learnt from.
pub const MAIA_DEVIATION: f64 = 80.0;
/// And a vintage program's in the catalogue, whatever its level and the machine's speed.
pub const VINTAGE_DEVIATION: f64 = 200.0;
/// The fewest moves of a game that counts, both sides'.
const SHORTEST: usize = 10;
/// The games kept, for the screen.
const KEPT: usize = 10;

/// Why a game does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uncounted {
    /// Someone else played.
    Guest,
    Hint,
    TakenBack,
    Switched,
    /// The opponent, a vintage machine, was hurried: it thought less than its rating supposes.
    MovedNow,
    /// It did not start from the starting position, or its first moves were not the players'.
    FromPosition,
    Short,
}

/// Why `game`, over, does not count, whoever played; `None` when it does.
pub fn uncounted(game: &FinishedGame, vintage: bool) -> Option<Uncounted> {
    let aids = game.aids;
    if game.recorded || game.game.positions()[0] != Chess::default() {
        Some(Uncounted::FromPosition)
    } else if aids.hint {
        Some(Uncounted::Hint)
    } else if aids.taken_back {
        Some(Uncounted::TakenBack)
    } else if aids.switched {
        Some(Uncounted::Switched)
    } else if vintage && aids.moved_now {
        Some(Uncounted::MovedNow)
    } else if game.game.ply_count() < SHORTEST {
        Some(Uncounted::Short)
    } else {
        None
    }
}

/// A game over, as the estimate takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Result {
    /// "Maia 1500".
    pub opponent: String,
    pub rating: u32,
    pub deviation: f64,
    /// 1 won, ½ drawn, 0 lost.
    pub score: f64,
}

/// `human`'s score in a game that `winner` won, or nobody.
pub fn score(winner: Option<Color>, human: Color) -> f64 {
    match winner {
        None => 0.5,
        Some(winner) => f64::from(winner == human),
    }
}

/// A game counted, for the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Counted {
    pub opponent: String,
    pub score: f64,
    /// The points it gave, or took.
    pub change: i32,
}

/// The player's rating by their games.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estimate {
    /// None before the first one.
    pub rating: Option<Rating>,
    pub games: u32,
    /// The last ones, the latest first.
    pub last: Vec<Counted>,
}

impl Estimate {
    /// Its value, as it is shown.
    pub fn elo(&self) -> Option<u32> {
        self.rating.map(|r| r.rating.round() as u32)
    }

    /// Too few games yet to rely on.
    pub fn provisional(&self) -> bool {
        self.rating.is_none_or(|r| r.provisional())
    }

    /// A game more. Before the first one, the player is taken to be as strong as their
    /// opponent.
    pub fn count(&mut self, result: &Result) {
        let opponent = f64::from(result.rating);
        let before = self.rating.unwrap_or_else(|| Rating::guess(opponent));
        let after = before.after(&[Outcome {
            rating: opponent,
            deviation: result.deviation,
            score: result.score,
        }]);
        self.rating = Some(after);
        self.games = self.games.saturating_add(1);
        self.last.insert(
            0,
            Counted {
                opponent: result.opponent.clone(),
                score: result.score,
                change: (after.rating.round() - before.rating.round()) as i32,
            },
        );
        self.last.truncate(KEPT);
    }

    pub fn to_toml(&self) -> String {
        let mut t = toml::Table::new();
        if let Some(r) = self.rating {
            t.insert("rating".into(), r.rating.into());
            t.insert("deviation".into(), r.deviation.into());
            t.insert("volatility".into(), r.volatility.into());
        }
        t.insert("games".into(), i64::from(self.games).into());
        let last: Vec<toml::Value> = self
            .last
            .iter()
            .map(|game| {
                let mut t = toml::Table::new();
                t.insert("opponent".into(), game.opponent.clone().into());
                t.insert("score".into(), game.score.into());
                t.insert("change".into(), i64::from(game.change).into());
                t.into()
            })
            .collect();
        t.insert("last".into(), last.into());
        t.to_string()
    }

    /// Reads [`Estimate::to_toml`]'s text; what is not one is as before the first game.
    pub fn from_toml(text: &str) -> Estimate {
        let read = || -> Option<Estimate> {
            let t: toml::Table = text.parse().ok()?;
            let number = |key: &str, low: f64, high: f64| {
                let value = t.get(key)?.as_float()?;
                (low..=high).contains(&value).then_some(value)
            };
            let rating = Rating {
                rating: number("rating", LOWEST, 4000.0)?,
                deviation: number("deviation", SUREST, UNKNOWN)?,
                volatility: number("volatility", 0.001, 1.0)?,
            };
            let last = t.get("last").and_then(toml::Value::as_array);
            let last = last
                .into_iter()
                .flatten()
                .filter_map(|game| {
                    Some(Counted {
                        opponent: game.get("opponent")?.as_str()?.to_string(),
                        score: game.get("score")?.as_float()?,
                        change: i32::try_from(game.get("change")?.as_integer()?).ok()?,
                    })
                })
                .take(KEPT)
                .collect();
            let games = t.get("games")?.as_integer()?;
            Some(Estimate {
                rating: Some(rating),
                games: u32::try_from(games).ok()?,
                last,
            })
        };
        read().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Game, GameEnd};
    use crate::session::Aids;
    use shakmaty::Position;

    fn against(rating: u32, score: f64) -> Result {
        Result {
            opponent: format!("Maia {rating}"),
            rating,
            deviation: MAIA_DEVIATION,
            score,
        }
    }

    /// From the opponent's level, large steps then smaller ones; kept and read back.
    #[test]
    fn it_settles_in_some_ten_games() {
        let mut estimate = Estimate::default();
        assert!(estimate.provisional() && estimate.elo().is_none());
        assert_eq!(Estimate::from_toml(&estimate.to_toml()), estimate);
        let games = [
            (1400, 1.0),
            (1600, 0.0),
            (1500, 1.0),
            (1600, 0.5),
            (1600, 0.0),
            (1500, 1.0),
            (1600, 0.0),
            (1500, 0.0),
            (1500, 1.0),
        ];
        for (rating, score) in games {
            estimate.count(&against(rating, score));
        }
        assert_eq!(estimate.elo(), Some(1519));
        assert!(estimate.provisional());
        let changes: Vec<i32> = estimate.last.iter().map(|g| g.change).collect();
        assert_eq!(changes[..3], [39, -44, -41]);
        assert_eq!(changes[8], 175, "the first one");
        for _ in 0..3 {
            estimate.count(&against(1500, 0.5));
        }
        assert!(!estimate.provisional());
        assert_eq!((estimate.games, estimate.last.len()), (12, KEPT));
        assert_eq!(Estimate::from_toml(&estimate.to_toml()), estimate);
        for odd in ["", "rating = 'x'", "rating = nan\ndeviation = 60.0"] {
            assert_eq!(Estimate::from_toml(odd), Estimate::default());
        }
    }

    /// A vintage program's rating, less sure, moves it less.
    #[test]
    fn a_doubtful_opponent_weighs_less() {
        let mut settled = Estimate::default();
        for i in 0..20 {
            settled.count(&against(1500, f64::from(i % 2)));
        }
        let gain = |deviation| {
            let mut after = settled.clone();
            after.count(&Result {
                deviation,
                ..against(1500, 1.0)
            });
            after.last[0].change
        };
        assert!(gain(VINTAGE_DEVIATION) < gain(MAIA_DEVIATION));
    }

    #[test]
    fn games_that_do_not_count() {
        let game = |plies: usize| {
            let mut game = Game::new();
            for _ in 0..plies {
                let m = game.current().legal_moves()[0];
                game.play(m);
            }
            FinishedGame {
                id: 1,
                game,
                human: Color::White,
                switches: Vec::new(),
                aids: Aids::default(),
                recorded: false,
                end: Some(GameEnd::Draw),
                online: false,
            }
        };
        assert_eq!(uncounted(&game(10), false), None);
        assert_eq!(uncounted(&game(9), false), Some(Uncounted::Short));
        let with = |change: fn(&mut FinishedGame), vintage| {
            let mut game = game(20);
            change(&mut game);
            uncounted(&game, vintage)
        };
        assert_eq!(with(|g| g.aids.hint = true, false), Some(Uncounted::Hint));
        assert_eq!(
            with(|g| g.aids.taken_back = true, false),
            Some(Uncounted::TakenBack)
        );
        assert_eq!(
            with(|g| g.aids.switched = true, false),
            Some(Uncounted::Switched)
        );
        // Maia plays the move it would have played.
        assert_eq!(with(|g| g.aids.moved_now = true, false), None);
        assert_eq!(
            with(|g| g.aids.moved_now = true, true),
            Some(Uncounted::MovedNow)
        );
        assert_eq!(
            with(|g| g.recorded = true, false),
            Some(Uncounted::FromPosition)
        );
        assert_eq!(score(Some(Color::Black), Color::White), 0.0);
        assert_eq!(score(None, Color::White), 0.5);
    }
}
