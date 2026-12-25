//! Conic Computer Chess 7013 (1981), also known as Korchnoi.
//!
//! The memory map and clock follow MAME's chess/conic_cchess3.cpp (hap,
//! BSD-3-Clause). The two ROMs run unchanged on the 6502A. The OKI MSM5840's
//! internal ROM is missing. We model its side of the protocol inferred from
//! the 6502's port accesses, without emulating the panel, sound or OKI timers.
//! Only level 1 is used. It returns a final move without a timed interrupt.

use std::sync::Arc;
use std::time::Duration;

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{CastlingSide, Chess, Move, Position, Role, Square};

use crate::cpu::m65::{Bus, Cpu, M6502, State};
use crate::follow::{self, Clocked, Follower, Halt, Hands, Shown};

const CLOCK: u64 = 2_000_000;
const HANDSHAKE: u64 = CLOCK / 10;
// Allow the 6502 to leave the interrupt handler before requesting another
// transfer. This is a model of turnaround time, not a measured OKI clock.
const TURNAROUND: u64 = 500;

#[derive(Clone, Debug)]
struct Board {
    rom: Arc<[u8; 8192]>,
    ram: Box<[u8]>,
    input: u8,
    irq: bool,
    latch: u8,
    writes: u8,
    output: Option<u8>,
}

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        match address & 0x3fff {
            0..=0x3ff => self.ram[usize::from(address & 0x3ff)],
            0x1000 => {
                // An IRQ reads one active-low nibble. A transmitted byte
                // is pulsed, cleared, then read back. Ignore lone strobes.
                if self.irq {
                    self.irq = false;
                } else {
                    if self.writes == 2 {
                        self.output = Some(self.latch);
                    }
                    self.writes = 0;
                }
                !self.input
            }
            0x2000..=0x3fff => self.rom[usize::from(address & 0x1fff)],
            _ => 0xff,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & 0x3fff {
            0..=0x3ff => self.ram[usize::from(address & 0x3ff)] = value,
            0x1000 => {
                if self.writes == 0 {
                    self.latch = value;
                }
                self.writes = self.writes.saturating_add(1);
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
struct Machine {
    cpu: Cpu<M6502>,
    board: Board,
}

impl Machine {
    fn boot(rom: Arc<[u8; 8192]>, stop: &dyn Fn() -> bool) -> Result<Self, Halt> {
        let mut machine = Self {
            cpu: Cpu::new(),
            board: Board {
                rom,
                ram: vec![0; 1024].into_boxed_slice(),
                input: 0,
                irq: false,
                latch: 0,
                writes: 0,
                output: None,
            },
        };
        machine.cpu.reset(&mut machine.board);
        if machine.receive(HANDSHAKE, stop)? != 0 {
            return Err(Halt::Crashed);
        }
        machine.advance(5000, stop)?;
        Ok(machine)
    }

    fn advance(&mut self, cycles: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles().saturating_add(cycles);
        while self.cpu.cycles() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let slice = (self.cpu.cycles() + 2048).min(end);
            while self.cpu.cycles() < slice {
                self.cpu.step(&mut self.board);
                if self.board.output.is_some() {
                    return Ok(());
                }
            }
            if self.cpu.state() != State::Running {
                return Err(Halt::Crashed);
            }
        }
        Ok(())
    }

    fn receive(&mut self, deadline: u64, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        if self.board.output.is_none() {
            self.advance(deadline.saturating_sub(self.cpu.cycles()), stop)?;
        }
        self.board.output.take().ok_or(Halt::Crashed)
    }

    fn send(&mut self, nibble: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance(TURNAROUND, stop)?;
        if self.board.output.is_some() || self.board.irq {
            return Err(Halt::Crashed);
        }
        self.board.input = nibble;
        self.board.irq = true;
        self.cpu.hold_irq();
        Ok(())
    }

    fn exchange(&mut self, nibble: u8, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        self.send(nibble, stop)?;
        self.receive(self.cpu.cycles() + HANDSHAKE, stop)
    }

    fn expect(&mut self, nibble: u8, echo: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.exchange(nibble, stop)? != echo {
            return Err(Halt::Crashed);
        }
        Ok(())
    }

    // The program echoes two bits at a time on D7 and D6. Request the
    // low pair and acknowledge each nibble except the last (end marker).
    fn command(&mut self, cmd: u8, data: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.expect(15, 0, stop)?;
        for (i, n) in std::iter::once(cmd).chain(data.iter().copied()).enumerate() {
            self.expect(n, (n & 12) << 4, stop)?;
            if i < data.len() {
                self.expect(4, (n & 3) << 6, stop)?;
                self.expect(5, 0, stop)?;
            }
        }
        self.expect(7, 0xaa, stop)?;
        self.send(0, stop)
    }

    fn pair(&mut self, request: u8, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        let bits = self.exchange(request, stop)? >> 6;
        self.expect(bits, 0x55, stop)?;
        Ok(bits)
    }

    // Each report contains the board (64 nibbles), status, and a move
    // including the captured piece or the rook. Acknowledge the entire
    // report, including provisional moves.
    fn report(&mut self, deadline: u64, stop: &dyn Fn() -> bool) -> Result<[u8; 82], Halt> {
        if self.receive(deadline, stop)? != 0xff {
            return Err(Halt::Crashed);
        }
        let mut report = [0; 82];
        for (i, n) in report.iter_mut().enumerate() {
            let high = self.pair(if i == 0 { 8 } else { 10 }, stop)?;
            *n = high << 2 | self.pair(9, stop)?;
        }
        self.expect(11, 0xaa, stop)?;
        self.send(0, stop)?;
        Ok(report)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.advance((seconds * CLOCK as f64) as u64, stop)
    }
    fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / CLOCK as f64
    }
}

// Four squares, two nibbles each, then side/level and a terminator.
fn move_packet(position: &Chess, m: Move) -> Option<[u8; 10]> {
    if m.promotion().is_some_and(|p| p != Role::Queen) {
        return None;
    }
    let from = m.from()?;
    let to = follow::target(position, m);
    let mut squares = [Some(from), Some(to), None, None];
    match m {
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            squares[2] = Some(rook);
            squares[3] = Some(Square::from_coords(side.rook_to_file(), king.rank()));
        }
        Move::EnPassant { .. } => {
            // The input protocol visits the captured pawn before the empty destination.
            squares[1] = Some(Square::from_coords(to.file(), from.rank()));
            squares[2] = Some(to);
        }
        _ if m.is_capture() => squares[2] = Some(to),
        _ => {}
    }
    let mut data = [15; 10];
    for (pair, square) in data.as_chunks_mut::<2>().0.iter_mut().zip(squares) {
        if let Some(square) = square {
            let n = u8::from(square);
            pair.copy_from_slice(&[n >> 4, n & 15]);
        }
    }
    data[8] = if position.turn().is_white() { 1 } else { 9 };
    data[9] = 0;
    Some(data)
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.command(3, &move_packet(position, m).ok_or(Halt::Crashed)?, stop)
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Load the starting board with the player on the black side.
        let position = Chess::default();
        let mut data = [15; 74];
        for square in Square::ALL {
            data[usize::from(square)] = position.board().piece_at(square).map_or(0, |p| {
                u8::from(p.role) | if p.color.is_black() { 8 } else { 0 }
            });
        }
        data[72..].copy_from_slice(&[9, 0]);
        self.command(12, &data, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let deadline = self
            .cpu
            .cycles()
            .saturating_add((longest * CLOCK as f64) as u64);
        while self.cpu.cycles() < deadline {
            let data = self.report(deadline, stop).ok()?;
            if self.cpu.cycles() > deadline {
                return None;
            }
            if data[65] == 1 {
                let square = |i: usize| {
                    let n = data[i] << 4 | data[i + 1];
                    (n < 64).then(|| Square::new(u32::from(n)))
                };
                let m = follow::move_from_to(position, square(66)?, square(68)?, None)?;
                return Some(Shown {
                    m,
                    at: self.seconds(),
                });
            }
        }
        None
    }
}

/// Conic 7013 with its two 4 KiB program images in socket order.
#[derive(Clone, Debug)]
pub struct Korchnoi {
    rom: Arc<[u8; 8192]>,
    follower: Follower<Machine>,
}

impl Korchnoi {
    pub fn new(set: &[u8]) -> Self {
        Self {
            rom: crate::r65c02::image(&[(0, set)]),
            follower: Follower::default(),
        }
    }

    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.follower.find(
            || Machine::boot(self.rom.clone(), stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Korchnoi {
    fn name(&self) -> &'static str {
        "Computer Chess 7013 (Conic) 1981"
    }
    fn set_option(&mut self, name: &str, value: &str) {
        self.follower.set_option(name, value);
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
        let best = self.find_within(
            position,
            history,
            follow::longest(limits, position),
            &|| limits.stop.is_stopped(),
        )?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
