//! Tasc The Final ChessCard. Act as the PC/C64 host on the card's byte port.
//! The program, move validation and search all run on the card's G65SC02.

use std::sync::Arc;

use shakmaty::{Chess, Move, Position, Role, Square, uci::UciMove};

use crate::cpu::m65::{Bus, Cpu, G65sc02};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::{Program, number_in};
use crate::rom::VerifiedSet;

const HZ: f64 = 5_000_000.0;
const POLL: u32 = 10_000;
/// The search depth, 1 to 4, before a level is asked for.
pub(super) const FIRST_DEPTH: u8 = 3;

pub(super) fn depth(text: &str) -> Option<u8> {
    number_in(text, 1..=4)
}

models! {
    pub(crate) enum Model {
        /// Versions 1.0 and 2.0.
        Plain = "fcc10" | "fcc20",
        /// Versions 1.5 and 3.6, which use bit 7 of the reply to synchronise with the host.
        Sync = "fcc15" | "fcc36",
    }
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
pub(crate) struct Card {
    cpu: Cpu<G65sc02>,
    memory: Memory,
    sync: bool,
    depth: u8,
}

impl Card {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Card {
        Card {
            cpu: Cpu::new(),
            memory: Memory {
                ram: vec![0; 8192].into_boxed_slice(),
                rom: Arc::from(set.bytes()),
                input: 0,
                output: None,
            },
            sync: model == Model::Sync,
            depth: FIRST_DEPTH,
        }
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
        Ok(if self.sync { reply & 0x7f } else { reply })
    }

    fn command(&mut self, bytes: &[u8]) -> Result<(), Halt> {
        for &byte in bytes {
            self.send(byte)?;
        }
        Ok(())
    }

    // $fe reports a message number plus busy/sync bits. Read the payload
    // by descending index. Index zero acknowledges it, including interim PVs.
    // `None` when it does not come within `seconds`.
    fn wait(
        &mut self,
        wanted: u8,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<[u8; 3]>, Halt> {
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
                return Ok(Some(payload));
            }
        }
        Ok(None)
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
pub(super) fn squares(m: Move, sync: bool) -> Option<[u8; 2]> {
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

pub(super) fn reply(
    position: &Chess,
    sync: bool,
    frame: Option<[u8; 3]>,
    at: f64,
) -> Result<Shown, FollowError> {
    let [_, from, to] = frame.ok_or(FollowError::Silent)?;
    let m = position
        .legal_moves()
        .into_iter()
        .find(|&m| squares(m, sync) == Some([from, to]))
        .ok_or(FollowError::Misread)?;
    Ok(Shown { m, at })
}

impl Hands for Card {
    fn play(&mut self, _: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let [from, to] = squares(m, self.sync).ok_or(Halt::Refused)?;
        self.command(&[0x0a, to, from])?;
        match self.wait(8, 1.0, stop)? {
            None | Some([0, ..]) => Err(Halt::Refused),
            Some(_) => Ok(()),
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
    ) -> Result<Shown, FollowError> {
        if self.sync {
            self.command(&[0x0d, 0, 0, 0x80, self.depth, 0, 0])?;
        } else {
            self.command(&[0x10, 0, self.depth, 2, 0x0d])?;
        }
        let told = self.wait(7, longest, stop)?;
        reply(position, self.sync, told, self.seconds())
    }
}

impl Program for Card {
    type Model = Model;
    type Level = u8;

    /// `Level`: the search's depth, `1` to `4`.
    fn level(&self, text: &str) -> Option<u8> {
        depth(text)
    }

    fn first_level(&self) -> u8 {
        FIRST_DEPTH
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.depth = level;
        self.cpu.reset(&mut self.memory);
        self.run(0.003, stop)?;
        self.command(&[1, 0, 0x80])?; // start at $8000
        self.cycles(2000, false);
        self.command(&[0x13, 0x40])?; // no pondering between host commands
        self.command(&[0x0c])?; // new game
        self.run(0.020, stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Catalogued;

    #[test]
    fn a_silent_program_is_a_crash() {
        let set = VerifiedSet::made_of("fcc20", vec![0xea; 32768]);
        let mut card = Card::new(Model::Plain, &set);
        assert_eq!(card.begin(1, &|| false), Err(Halt::Crashed));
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
    #[ignore = "needs the ROMs"]
    fn special_moves_through_the_host_port() {
        for set in ["fcc20", "fcc36", "fcc10", "fcc15"] {
            let archive = femtochess_test_support::rom_archive(set);
            let rom = crate::rom::load_set(&archive, set).expect(set);
            let mut fresh = Card::new(Model::of_set(set).expect(set), &rom);
            fresh.begin(1, &|| false).expect(set);
            for moves in [
                "e2e4 a7a6 e4e5 d7d5 e5d6",
                "e2e4 e7e5 g1f3 b8c6 f1c4 g8f6 e1g1",
            ] {
                let mut card = fresh.clone();
                let mut position = Chess::default();
                enter(&mut card, &mut position, moves);
                assert!(
                    card.answer_within(&position, 10.0, &|| false).is_ok(),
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
