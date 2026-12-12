//! Maia-3 as an engine: it plays the move a human of the chosen Elo would play.

use femtochess_engines::{Engine, Limits, Score, SearchResult};
use shakmaty::{Chess, Move, Position};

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
        };
        engine.set_elo(1500);
        engine
    }

    pub fn elo(&self) -> u32 {
        self.elo
    }

    /// The level the engine plays at.
    pub fn set_elo(&mut self, elo: u32) {
        self.elo = elo;
        self.name = format!("Maia {elo}");
    }

    /// The opponent's level (the network conditions on both players).
    pub fn set_opponent_elo(&mut self, elo: u32) {
        self.opponent_elo = elo;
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
        let position = window.last()?;
        encode(window, self.model.config().history, &mut self.tokens);
        self.model.forward(
            &self.tokens,
            self.elo as f32,
            self.opponent_elo as f32,
            &mut self.ws,
        );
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

    /// A uniform number in [0, 1).
    fn next_unit(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl Engine for Maia3 {
    fn name(&self) -> &str {
        &self.name
    }

    fn set_option(&mut self, name: &str, value: &str) {
        match name {
            "Elo" | "SelfElo" => {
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
            _ => {}
        }
    }

    fn go(
        &mut self,
        position: &Chess,
        history: &[Chess],
        _limits: &Limits,
    ) -> Option<SearchResult> {
        let matches = history
            .last()
            .is_some_and(|last| last.board() == position.board() && last.turn() == position.turn());
        let single = [position.clone()];
        let window = if matches { history } else { &single[..] };
        let evaluation = self.evaluate(window)?;
        let best = self.choose(&evaluation.candidates);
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
