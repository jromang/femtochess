//! Maia-3 as an engine: it plays the move a human of the chosen Elo would play.
//!
//! As the reference UCI engine (CSSLab's `maia3-uci`) does:
//! - the network takes two ratings, the side to move's (`SelfElo`) and its opponent's
//!   (`OppoElo`), 0 to 5000 (trained on 600 to 2600); `Elo` sets both;
//! - the move is drawn from the network's probabilities at `Temperature` 1 (0 plays the most
//!   likely move, as the reference's per-model launchers do), `TopP` 1 keeping every move;
//! - the game's last eight positions go in, the oldest repeated when there are fewer, as with
//!   the reference's `--use-uci-history` (without it, only the current position).

use std::time::{Duration, Instant};

use femtochess_engines::{Engine, Limits, Score, SearchResult, StopFlag};
use shakmaty::{Chess, Color, Move, Position};

use crate::encode::{PLANES, SQUARES, encode, move_index};
use crate::model::{Model, Workspace};

/// A legal move and how likely a human at the set level is to play it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub m: Move,
    pub logit: f32,
    pub probability: f32,
}

/// The network's view of a position.
#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    /// Legal moves, most likely first.
    pub candidates: Vec<Candidate>,
    /// Outcome of a human game from here, for the side to move.
    pub win: f32,
    pub draw: f32,
    pub loss: f32,
}

/// The Maia-3 engine.
#[derive(Debug)]
pub struct Maia3 {
    model: Model,
    ws: Workspace,
    tokens: Vec<f32>,
    name: String,
    elo: u32,
    opponent_elo: u32,
    temperature: f32,
    top_p: f32,
    rng: u64,
    /// Take a human's time over a move.
    human_time: bool,
}

impl Maia3 {
    /// An engine at 1500 against 1500, sampling at temperature 1 (the human spread of moves).
    pub fn new(model: Model, seed: u64) -> Maia3 {
        let ws = model.workspace();
        let tokens = vec![0.0; SQUARES * PLANES * model.config().history];
        let mut engine = Maia3 {
            model,
            ws,
            tokens,
            name: String::new(),
            elo: 0,
            opponent_elo: 1500,
            temperature: 1.0,
            top_p: 1.0,
            rng: seed | 1,
            human_time: true,
        };
        engine.set_elo(1500);
        engine
    }

    pub fn elo(&self) -> u32 {
        self.elo
    }

    /// The level the engine plays at (its `SelfElo`; `Elo` sets the opponent's too).
    pub fn set_elo(&mut self, elo: u32) {
        self.elo = elo;
        self.name = format!("Maia {elo}");
    }

    /// The opponent's level (the network conditions on both players).
    pub fn set_opponent_elo(&mut self, elo: u32) {
        self.opponent_elo = elo;
    }

    pub fn opponent_elo(&self) -> u32 {
        self.opponent_elo
    }

    /// 0 plays the most likely move; 1 samples the human distribution.
    pub fn set_temperature(&mut self, temperature: f32) {
        self.temperature = temperature;
    }

    /// Nucleus sampling: only the most likely moves totalling `top_p` are kept (1 = all).
    pub fn set_top_p(&mut self, top_p: f32) {
        self.top_p = top_p;
    }

    /// The network's opinion of the last position of `window` (oldest first).
    pub fn evaluate(&mut self, window: &[Chess]) -> Option<Evaluation> {
        let (elo, opponent) = (self.elo, self.opponent_elo);
        self.evaluate_for(window, elo, opponent, &StopFlag::default())
    }

    /// The network's opinion of the last position of `window` for a side to move rated `elo`
    /// against `opponent` (the engine's own ratings left as they are); `None` when `stop` is
    /// raised before the network is done.
    pub fn evaluate_for(
        &mut self,
        window: &[Chess],
        elo: u32,
        opponent: u32,
        stop: &StopFlag,
    ) -> Option<Evaluation> {
        let position = window.last()?;
        encode(window, self.model.config().history, &mut self.tokens);
        let done = self.model.forward_until(
            &self.tokens,
            elo as f32,
            opponent as f32,
            &mut self.ws,
            &|| stop.is_stopped(),
        );
        if !done {
            return None;
        }
        let turn = position.turn();
        let mut candidates: Vec<Candidate> = position
            .legal_moves()
            .into_iter()
            .filter_map(|m| {
                move_index(m, turn).map(|i| Candidate {
                    m,
                    logit: self.ws.policy[i],
                    probability: 0.0,
                })
            })
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let mut probabilities: Vec<f32> = candidates.iter().map(|c| c.logit).collect();
        femtochess_nn::softmax(&mut probabilities);
        for (c, p) in candidates.iter_mut().zip(probabilities) {
            c.probability = p;
        }
        candidates.sort_by(|a, b| b.probability.total_cmp(&a.probability));
        let mut wdl = self.ws.value;
        femtochess_nn::softmax(&mut wdl);
        let [loss, draw, win] = wdl;
        Some(Evaluation {
            candidates,
            win,
            draw,
            loss,
        })
    }

    /// Picks a move by temperature and top-p, as the reference does.
    fn choose(&mut self, candidates: &[Candidate]) -> Move {
        let best = candidates[0].m;
        if self.temperature <= 0.0 {
            return best;
        }
        let mut weights: Vec<f32> = candidates
            .iter()
            .map(|c| c.logit / self.temperature)
            .collect();
        femtochess_nn::softmax(&mut weights);
        // Candidates are sorted by probability, which temperature does not reorder.
        let mut kept = 0;
        let mut total = 0.0;
        for &w in &weights {
            if kept > 0 && total + w > self.top_p {
                break;
            }
            total += w;
            kept += 1;
        }
        let mut target = self.next_unit() * total;
        for (c, &w) in candidates.iter().zip(&weights).take(kept) {
            if target < w {
                return c.m;
            }
            target -= w;
        }
        candidates[kept - 1].m
    }

    /// Whether to take a human's time over a move (the default), or to answer at once.
    pub fn set_human_time(&mut self, on: bool) {
        self.human_time = on;
    }

    /// A uniform number in [0, 1).
    fn next_unit(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// How long a human would take over this move: a share of the time left, more when the move is
/// hard to find (Maia hesitates between several), less when it is obvious or in the opening;
/// `spread` (0.5 to 1.5) varies it from move to move. Never more than a quarter of the clock.
pub fn think_time(
    position: &Chess,
    candidates: &[Candidate],
    limits: &Limits,
    spread: f64,
) -> Duration {
    let top = candidates.first().map_or(1.0, |c| f64::from(c.probability));
    // An obvious move (a recapture) about 0.1, a hard one up to 1.7.
    let mut difficulty = 0.1 + 1.6 * (1.0 - top).powf(1.5);
    if position.fullmoves().get() <= 6 {
        difficulty *= 0.4;
    }
    let (budget, ceiling) = match (limits.clock, limits.movetime) {
        (Some(clock), _) => {
            let own = match position.turn() {
                Color::White => clock.white,
                Color::Black => clock.black,
            };
            let moves = f64::from(clock.moves_to_go.unwrap_or(30).max(1));
            (
                own.as_secs_f64() / moves + 0.8 * clock.increment.as_secs_f64(),
                own / 4,
            )
        }
        (None, Some(movetime)) => (0.6 * movetime.as_secs_f64(), movetime),
        // Depth, nodes, or nothing: no clock to follow.
        (None, None) => (3.0, Duration::from_secs(20)),
    };
    Duration::from_secs_f64((budget * difficulty * spread).max(0.0)).min(ceiling)
}

/// The positions the network reads for `position`: the game's (`history`, the current one last)
/// when it leads there, else the position alone (`single`).
fn window<'a>(position: &Chess, history: &'a [Chess], single: &'a [Chess]) -> &'a [Chess] {
    let matches = history
        .last()
        .is_some_and(|last| last.board() == position.board() && last.turn() == position.turn());
    if matches { history } else { single }
}

impl Engine for Maia3 {
    fn name(&self) -> &str {
        &self.name
    }

    fn set_option(&mut self, name: &str, value: &str) {
        match name {
            // Both players at that level, as the reference's `Elo`.
            "Elo" => {
                if let Ok(elo) = value.parse() {
                    self.set_elo(elo);
                    self.set_opponent_elo(elo);
                }
            }
            "SelfElo" => {
                if let Ok(elo) = value.parse() {
                    self.set_elo(elo);
                }
            }
            "OppoElo" => {
                if let Ok(elo) = value.parse() {
                    self.set_opponent_elo(elo);
                }
            }
            "Temperature" => {
                if let Ok(t) = value.parse() {
                    self.set_temperature(t);
                }
            }
            "TopP" => {
                if let Ok(p) = value.parse() {
                    self.set_top_p(p);
                }
            }
            "HumanTime" => {
                if let Ok(on) = value.parse() {
                    self.set_human_time(on);
                }
            }
            _ => {}
        }
    }

    /// The probabilities of its network for a player rated `rating` against `opponent`: the
    /// moves players of that rating play, as the reference reads them (the game's last eight
    /// positions in).
    fn policy(
        &mut self,
        position: &Chess,
        history: &[Chess],
        rating: u32,
        opponent: u32,
        stop: &StopFlag,
    ) -> Option<Vec<(Move, f32)>> {
        let single = [position.clone()];
        let window = window(position, history, &single);
        let evaluation = self.evaluate_for(window, rating, opponent, stop)?;
        Some(
            evaluation
                .candidates
                .iter()
                .map(|c| (c.m, c.probability))
                .collect(),
        )
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let started = Instant::now();
        let single = [position.clone()];
        let window = window(position, history, &single);
        let evaluation = self.evaluate(window)?;
        let best = self.choose(&evaluation.candidates);
        if self.human_time {
            let spread = 0.5 + f64::from(self.next_unit());
            let think = think_time(position, &evaluation.candidates, limits, spread);
            // Thinking, as a human would; a stop ends it.
            while started.elapsed() < think && !limits.stop.is_stopped() {
                std::thread::sleep(
                    Duration::from_millis(10).min(think.saturating_sub(started.elapsed())),
                );
            }
        }
        Some(SearchResult {
            best,
            ponder: None,
            // Not a searched evaluation: the expected human score, as the reference reports it.
            score: Some(Score::Centipawns(
                ((evaluation.win - evaluation.loss) * 1000.0) as i32,
            )),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_engines::Clock;
    use shakmaty::CastlingMode;
    use shakmaty::fen::Fen;

    fn candidates(position: &Chess, top: f32) -> Vec<Candidate> {
        let m = position.legal_moves()[0];
        vec![Candidate {
            m,
            logit: 0.0,
            probability: top,
        }]
    }

    fn middlegame() -> Chess {
        "r1bq1rk1/pp1nbppp/2p1pn2/3p2B1/2PP4/2N1PN2/PP3PPP/R2QKB1R w KQ - 0 8"
            .parse::<Fen>()
            .expect("fen")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    fn clock(own: u64, increment: u64, moves_to_go: Option<u32>) -> Limits {
        Limits {
            clock: Some(Clock {
                white: Duration::from_secs(own),
                black: Duration::from_secs(600),
                increment: Duration::from_secs(increment),
                moves_to_go,
            }),
            ..Limits::default()
        }
    }

    #[test]
    fn thinks_as_long_as_the_move_and_the_clock_ask() {
        let position = middlegame();
        let limits = clock(900, 10, None);
        let obvious = think_time(&position, &candidates(&position, 0.95), &limits, 1.0);
        let hard = think_time(&position, &candidates(&position, 0.15), &limits, 1.0);
        // 15+10: 30 s + 8 s a move on average, a quarter of it for an obvious move.
        assert!(obvious < Duration::from_secs(6), "{obvious:?}");
        assert!(hard > Duration::from_secs(45), "{hard:?}");
        // The opening goes faster.
        let start = Chess::default();
        let opening = think_time(&start, &candidates(&start, 0.15), &limits, 1.0);
        assert!(opening < hard / 2);
        // Never more than a quarter of the clock left.
        let short = think_time(
            &position,
            &candidates(&position, 0.1),
            &clock(20, 0, None),
            1.5,
        );
        assert!(short <= Duration::from_secs(5));
        // A tournament's moves to go share the time.
        let period = think_time(
            &position,
            &candidates(&position, 0.5),
            &clock(600, 0, Some(5)),
            1.0,
        );
        assert!(period > Duration::from_secs(60), "{period:?}");
        // Per move: a share of the move's time.
        let per_move = Limits {
            movetime: Some(Duration::from_secs(10)),
            ..Limits::default()
        };
        assert!(
            think_time(&position, &candidates(&position, 0.1), &per_move, 1.5)
                <= Duration::from_secs(10)
        );
    }
}
