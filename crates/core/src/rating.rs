//! A rating with its uncertainty: Glicko-2 (Mark Glickman, "Example of the Glicko-2 system",
//! 2022), as Lichess rates its players and its puzzles.

use std::f64::consts::PI;

use serde::Deserializer;

use crate::personal::checked;

/// Glicko-2's scale: a rating point is 1 / 173.7178 of it.
const SCALE: f64 = 173.7178;
/// How much the volatility may change (Glickman's τ).
const TAU: f64 = 0.5;
/// The deviation never falls under this: a player's strength goes on changing.
pub const SUREST: f64 = 45.0;
/// The deviation of a rating not known.
pub const UNKNOWN: f64 = 350.0;
/// Over this deviation a rating is provisional, as on Lichess.
pub const PROVISIONAL: f64 = 110.0;
/// The lowest rating.
pub const LOWEST: f64 = 400.0;

/// The highest one that a file may hold.
const HIGHEST: f64 = 4000.0;

/// A rating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    pub rating: f64,
    pub deviation: f64,
    pub volatility: f64,
}

/// A result against a rated opponent (a player, an engine, a puzzle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    pub rating: f64,
    pub deviation: f64,
    /// 1 won, ½ drawn, 0 lost.
    pub score: f64,
}

impl Rating {
    /// A first guess, not known.
    pub fn guess(rating: f64) -> Rating {
        Rating {
            rating: rating.max(LOWEST),
            deviation: UNKNOWN,
            volatility: 0.06,
        }
    }

    pub fn provisional(&self) -> bool {
        self.deviation > PROVISIONAL
    }

    /// The rating after these results, taken as one period.
    #[must_use]
    pub fn after(&self, outcomes: &[Outcome]) -> Rating {
        if outcomes.is_empty() {
            return *self;
        }
        let phi = self.deviation / SCALE;
        let (mut inverse_v, mut gain) = (0.0, 0.0);
        for o in outcomes {
            let g = 1.0 / (1.0 + 3.0 * (o.deviation / SCALE).powi(2) / (PI * PI)).sqrt();
            let expected = 1.0 / (1.0 + (-g * (self.rating - o.rating) / SCALE).exp());
            inverse_v += g * g * expected * (1.0 - expected);
            gain += g * (o.score - expected);
        }
        let v = 1.0 / inverse_v;
        let volatility = self.new_volatility(phi, v, v * gain);
        let wider = phi.hypot(volatility);
        let phi = 1.0 / (1.0 / (wider * wider) + 1.0 / v).sqrt();
        Rating {
            rating: (self.rating + SCALE * phi * phi * gain).max(LOWEST),
            deviation: (phi * SCALE).clamp(SUREST, UNKNOWN),
            volatility,
        }
    }

    /// Glickman's step 5: the Illinois algorithm.
    fn new_volatility(&self, phi: f64, v: f64, delta: f64) -> f64 {
        let a = self.volatility.powi(2).ln();
        let square = phi * phi;
        let f = |x: f64| {
            let e = x.exp();
            let sum = square + v + e;
            e * (delta * delta - sum) / (2.0 * sum * sum) - (x - a) / (TAU * TAU)
        };
        let (mut low, mut high) = (a, 0.0);
        if delta * delta > square + v {
            high = (delta * delta - square - v).ln();
        } else {
            let mut k = 1.0;
            while f(a - k * TAU) < 0.0 && k < 100.0 {
                k += 1.0;
            }
            high += a - k * TAU;
        }
        let (mut f_low, mut f_high) = (f(low), f(high));
        // It converges in a few steps; bounded all the same.
        for _ in 0..100 {
            if (high - low).abs() <= 1e-6 {
                break;
            }
            let middle = low + (low - high) * f_low / (f_high - f_low);
            let f_middle = f(middle);
            if f_middle * f_high <= 0.0 {
                (low, f_low) = (high, f_high);
            } else {
                f_low /= 2.0;
            }
            (high, f_high) = (middle, f_middle);
        }
        (low / 2.0).exp()
    }
}

/// A rating's points in a file, for `#[serde(deserialize_with)]`, as the two that follow.
pub(crate) fn points<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    checked(from, |n| (LOWEST..=HIGHEST).contains(n)).map(Some)
}

pub(crate) fn deviation<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    checked(from, |n| (SUREST..=UNKNOWN).contains(n)).map(Some)
}

pub(crate) fn volatility<'de, D: Deserializer<'de>>(from: D) -> Result<Option<f64>, D::Error> {
    checked(from, |n| (0.001..=1.0).contains(n)).map(Some)
}

/// The ratings of a file, rounded.
pub(crate) fn rounded<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u16>, D::Error> {
    checked(from, |all: &Vec<u16>| {
        all.iter()
            .all(|n| (LOWEST..=HIGHEST).contains(&f64::from(*n)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() < by, "{a}, not {b}");
    }

    /// The example of Glickman's paper.
    #[test]
    fn glickmans_example() {
        let player = Rating {
            rating: 1500.0,
            deviation: 200.0,
            volatility: 0.06,
        };
        let result = |rating, deviation, score| Outcome {
            rating,
            deviation,
            score,
        };
        let after = player.after(&[
            result(1400.0, 30.0, 1.0),
            result(1550.0, 100.0, 0.0),
            result(1700.0, 300.0, 0.0),
        ]);
        close(after.rating, 1464.06, 0.02);
        close(after.deviation, 151.52, 0.02);
        close(after.volatility, 0.05999, 0.00001);
    }

    /// One result at a time, as the puzzles are: sure after some tens, never past its floor, never
    /// under the lowest rating.
    #[test]
    fn it_settles_and_keeps_its_bounds() {
        let mut player = Rating::guess(1500.0);
        assert!(player.provisional());
        // Solves what is under 1800, fails what is over.
        for i in 0..200 {
            let rating = player.rating + if i % 2 == 0 { 60.0 } else { -60.0 };
            player = player.after(&[Outcome {
                rating,
                deviation: 80.0,
                score: f64::from(rating < 1800.0),
            }]);
        }
        close(player.rating, 1800.0, 80.0);
        assert!(!player.provisional() && player.deviation >= SUREST);
        for _ in 0..500 {
            player = player.after(&[Outcome {
                rating: 400.0,
                deviation: 80.0,
                score: 0.0,
            }]);
        }
        assert_eq!(player.rating, LOWEST);
        assert!(player.volatility.is_finite() && player.volatility < 1.0);
    }
}
