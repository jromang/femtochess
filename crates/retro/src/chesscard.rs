//! Tasc The Final ChessCard. Act as the PC/C64 host on the card's byte port.
//! The program, move validation and search all run on the card's G65SC02.

use std::{sync::Arc, time::Duration};

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role, Square, uci::UciMove};

use crate::cpu::m65::{Bus, Cpu, G65sc02};
use crate::follow::{self, Clocked, Follower, Halt, Hands, Shown};

const HZ: f64 = 5_000_000.0;
const POLL: u32 = 10_000;

#[derive(Clone, Copy)]
pub(super) struct Model {
    name: &'static str,
    // 1.5 and 3.6 use bit 7 of the reply to synchronise with the host.
    sync: bool,
}

pub(super) fn model(set: &str) -> Option<Model> {
    let (name, sync) = match set {
        "fcc20" => ("The Final ChessCard 2.0", false),
        "fcc36" => ("The Final ChessCard 3.6", true),
        "fcc10" => ("The Final ChessCard 1.0", false),
        "fcc15" => ("The Final ChessCard 1.5", true),
        _ => return None,
    };
    Some(Model { name, sync })
}

#[derive(Clone)]
struct Memory {
    ram: Box<[u8]>,
    rom: Arc<[u8]>,
    input: u8,
    output: Option<u8>,
}

impl Bus for Memory {
    #[inline(always)]
    fn read(&mut self, a: u16) -> u8 {
        match a {
            0..=0x1fff => self.ram[a as usize],
            0x7f00..=0x7fff => self.input,
            0x8000.. => self.rom[a as usize - 0x8000],
            _ => 0xff,
        }
    }

    #[inline(always)]
    fn write(&mut self, a: u16, v: u8) {
        match a {
            0..=0x1fff => self.ram[a as usize] = v,
            0x7f00..=0x7fff => self.output = Some(v),
            _ => {}
        }
    }
}

#[derive(Clone)]
struct Card {
    cpu: Cpu<G65sc02>,
    memory: Memory,
    model: Model,
    depth: u8,
}

impl Card {
    fn boot(
        model: Model,
        rom: Arc<[u8]>,
        depth: u8,
        stop: &dyn Fn() -> bool,
    ) -> Result<Self, Halt> {
        let mut card = Card {
            cpu: Cpu::new(),
            memory: Memory {
                ram: vec![0; 8192].into_boxed_slice(),
                rom,
                input: 0,
                output: None,
            },
            model,
            depth,
        };
        card.cpu.reset(&mut card.memory);
        card.run(0.003, stop)?;
        card.command(&[1, 0, 0x80])?; // start at $8000
        card.cycles(2000, false);
        card.command(&[0x13, 0x40])?; // no pondering between host commands
        card.command(&[0x0c])?; // new game
        card.run(0.020, stop)?;
        Ok(card)
    }

    fn cycles(&mut self, count: u32, until_write: bool) {
        let mut used = 0;
        while used < count {
            used += self.cpu.step_uncounted(&mut self.memory);
            if until_write && self.memory.output.is_some() {
                break;
            }
        }
        self.cpu.idle(u64::from(used));
    }

    // One rising NMI edge per byte. Wait for a fresh latch write, then allow
    // the handler to return before the next edge, even for identical bytes.
    fn send(&mut self, byte: u8) -> Result<u8, Halt> {
        self.memory.input = byte;
        self.memory.output = None;
        self.cpu.set_nmi(true);
        self.cycles(1, false);
        self.cpu.set_nmi(false);
        self.cycles(POLL, true);
        let reply = self.memory.output.take().ok_or(Halt::Crashed)?;
        self.cycles(100, false);
        Ok(if self.model.sync { reply & 0x7f } else { reply })
    }

    fn command(&mut self, bytes: &[u8]) -> Result<(), Halt> {
        for &byte in bytes {
            self.send(byte)?;
        }
        Ok(())
    }

    // $fe reports a message number plus busy/sync bits. Read the payload
    // by descending index. Index zero acknowledges it, including interim PVs.
    fn wait(&mut self, wanted: u8, seconds: f64, stop: &dyn Fn() -> bool) -> Result<[u8; 3], Halt> {
        let end = self.seconds() + seconds;
        while self.seconds() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            self.cycles(POLL, false);
            let message = self.send(0xfe)? & 0x3f;
            if message == 0 {
                continue;
            }
            self.send(message)?;
            let mut payload = [0; 3];
            if message == wanted {
                for index in (1..=if message == 8 { 1 } else { 3 }).rev() {
                    payload[index - 1] = self.send(index as u8)?;
                }
            }
            self.send(0)?;
            if message == wanted {
                return Ok(payload);
            }
        }
        Err(Halt::Stopped)
    }
}

impl Clocked for Card {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut left = (seconds * HZ) as u64;
        while left > 0 {
            if stop() {
                return Err(Halt::Stopped);
            }
            let n = left.min(u64::from(POLL));
            self.cycles(n as u32, false);
            left -= n;
        }
        Ok(())
    }

    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / HZ
    }
}

// Ten-wide mailbox, a1 = 22. For promotions the early protocol uses the
// two high bits. The later one moves the target rank in towards the centre.
fn squares(m: Move, sync: bool) -> Option<[u8; 2]> {
    let UciMove::Normal {
        from,
        to,
        promotion,
    } = UciMove::from_standard(m)
    else {
        return None;
    };
    let code = |s: Square| 22 + 10 * s.rank() as u8 + s.file() as u8;
    let piece = match promotion {
        None | Some(Role::Queen) => 0,
        Some(Role::Rook) => 1,
        Some(Role::Bishop) => 2,
        Some(Role::Knight) => 3,
        _ => return None,
    };
    let (from, to) = (code(from), code(to));
    Some(if sync {
        [
            from,
            if to >= 92 {
                to - 10 * piece
            } else {
                to + 10 * piece
            },
        ]
    } else {
        [from | ((piece & 2) << 6), to | ((piece & 1) << 7)]
    })
}

impl Hands for Card {
    fn play(&mut self, _: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let [from, to] = squares(m, self.model.sync).ok_or(Halt::Crashed)?;
        self.command(&[0x0a, to, from])?;
        match self.wait(8, 1.0, stop)?[0] {
            0 => Err(Halt::Crashed),
            _ => Ok(()),
        }
    }

    fn go(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The host explicitly starts every search, including White's first.
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        if self.model.sync {
            self.command(&[0x0d, 0, 0, 0x80, self.depth, 0, 0]).ok()?;
        } else {
            self.command(&[0x10, 0, self.depth, 2, 0x0d]).ok()?;
        }
        let [_, from, to] = self.wait(7, longest, stop).ok()?;
        let m = position
            .legal_moves()
            .into_iter()
            .find(|&m| squares(m, self.model.sync) == Some([from, to]))?;
        Some(Shown {
            m,
            at: self.seconds(),
        })
    }
}

struct ChessCard {
    model: Model,
    rom: Arc<[u8]>,
    depth: u8,
    follower: Follower<Card>,
}

pub(super) fn engine(model: Model, rom: &[u8]) -> Option<Box<dyn Engine>> {
    if rom.len() != 32768 {
        return None;
    }
    Some(Box::new(ChessCard {
        model,
        rom: Arc::from(rom),
        depth: 3,
        follower: Follower::default(),
    }))
}

impl Engine for ChessCard {
    fn name(&self) -> &str {
        self.model.name
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if !self.follower.set_option(name, value)
            && name.eq_ignore_ascii_case("level")
            && let Ok(depth @ 1..=4) = value.trim().parse()
            && depth != self.depth
        {
            self.depth = depth;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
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
            || Card::boot(self.model, self.rom.clone(), self.depth, &stop),
            position,
            history,
            follow::longest(limits, position),
            &stop,
        )?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn rejects_missing_or_silent_programs() {
        let model = model("fcc20").expect("2.0");
        assert!(engine(model, &[0; 20]).is_none());
        assert!(matches!(
            Card::boot(model, vec![0xea; 32768].into(), 1, &|| false),
            Err(Halt::Crashed)
        ));
    }

    fn enter(card: &mut Card, position: &mut Chess, moves: &str) {
        for uci in moves.split_whitespace() {
            let m = uci
                .parse::<UciMove>()
                .expect("UCI")
                .to_move(position)
                .expect(uci);
            card.play(position, m, &|| false).expect(uci);
            position.play_unchecked(m);
        }
    }

    #[test]
    fn special_moves_through_the_host_port() {
        let Some(dir) = std::env::var_os("FEMTOCHESS_ROMS") else {
            return;
        };
        for set in ["fcc20", "fcc36", "fcc10", "fcc15"] {
            let path = Path::new(&dir).join(format!("{set}.zip"));
            if !path.exists() {
                continue;
            }
            let rom =
                crate::rom::load_set(&std::fs::read(path).expect("ROM archive"), set).expect(set);
            let fresh = Card::boot(model(set).expect(set), rom.into(), 1, &|| false).expect(set);
            for moves in [
                "e2e4 a7a6 e4e5 d7d5 e5d6",
                "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1",
            ] {
                let mut card = fresh.clone();
                let mut position = Chess::default();
                enter(&mut card, &mut position, moves);
                assert!(
                    card.answer_within(&position, 10.0, &|| false).is_some(),
                    "{set} {moves}"
                );
            }
            let mut race = fresh;
            let mut position = Chess::default();
            enter(
                &mut race,
                &mut position,
                "a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2",
            );
            for moves in [
                "b7a8q g2h1q a8b7",
                "b7a8r g2h1r a8a7",
                "b7a8b g2h1b a8b7",
                "b7a8n g2h1n a8c7",
            ] {
                enter(&mut race.clone(), &mut position.clone(), moves);
            }
            let promotion = race.answer_within(&position, 10.0, &|| false).expect(set);
            assert_eq!(UciMove::from_standard(promotion.m).to_string(), "b7a8q");
        }
    }
}
