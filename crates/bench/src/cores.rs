//! The processor cores. The 68000 family runs a small program of its own, and the 6502
//! MicroChess's. The others are inside their machines: each answers a first move from its ROM.

use std::hint::black_box;

use anyhow::{Context as _, Result};
use femtochess_core::preferences::vintage_levels;
use femtochess_engines::{Engine, Limits};
use femtochess_retro::microchess::{Level, MicroChess};
use femtochess_retro::turochamp::Turochamp;
use femtochess_retro::{machines, rom};
use m68k::{Bus, BusFault, FunctionCode, Model, Processor, Size};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position as _};

use crate::{Case, Needs, Round};

/// A machine for each of the other cores.
const MACHINES: [(&str, &str); 17] = [
    ("1802", "mm1"),
    ("6502", "fexcel"),
    ("8080", "cc1"),
    ("8086", "chesskng"),
    ("ARM2", "risc2500"),
    ("AVR", "avrmax"),
    ("F8", "boris"),
    ("H8/300", "gk2000"),
    ("H8S", "sdiamond"),
    ("HD6301", "europa"),
    ("HMCS40", "smchess"),
    ("HMCS400", "sjunior"),
    ("MCS-48", "mchess"),
    ("SPARClite", "osa_sparc"),
    ("T-11", "im01"),
    ("Z8", "miniscc"),
    ("Z80", "cc7"),
];

pub(crate) fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = [
        ("core/68000", Model::M68000),
        ("core/68020", Model::M68020),
        ("core/68030", Model::M68030),
        ("core/68040", Model::M68040),
    ]
    .into_iter()
    .map(|(name, model)| Case::new(name, Needs::Nothing, move || Ok(steps(model))))
    .collect();
    cases.push(Case::new("machine/MicroChess", Needs::Nothing, || {
        answers(|| Some(Box::new(MicroChess::new(Level::SuperBlitz))))
    }));
    cases.push(Case::new("machine/Turochamp", Needs::Nothing, || {
        answers(|| Some(Box::new(Turochamp::default())))
    }));
    cases.extend(MACHINES.iter().map(|&(core, set)| {
        Case::new(&format!("machine/{core} {set}"), Needs::Roms, move || {
            let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
            let roms = rom::load_set(&archive, set).context("an incomplete archive")?;
            answers(move || {
                let mut engine = machines::engine(&roms)?;
                if let Some(level) = vintage_levels(set).first() {
                    engine.set_option("Level", level.option);
                }
                Some(engine)
            })
        })
    }));
    cases
}

/// A new machine each round, which answers 1.Na3: few have it in their openings.
fn answers(engine: impl Fn() -> Option<Box<dyn Engine>> + 'static) -> Result<Round> {
    let start = Chess::default();
    let na3 = "b1a3".parse::<UciMove>()?.to_move(&start)?;
    let after = start.clone().play(na3)?;
    let history = [start, after.clone()];
    Ok(Box::new(move || {
        let mut engine = engine().context("no machine")?;
        let answer = engine.go(&after, &history, &Limits::default());
        black_box(answer.context("no answer")?);
        Ok(())
    }))
}

/// The steps of a round: a few thousand turns of the program's loop.
const STEPS: u32 = 200_000;

/// Where the program is, and what it writes.
const PROGRAM: u32 = 0x1000;

/// Sums, turns and writes 64 longwords, over and over.
const WORDS: [u16; 11] = [
    0x41f8, 0x3000, // lea $3000.w,a0
    0x723f, // moveq #63,d1
    0x7000, // moveq #0,d0
    0xd090, // loop: add.l (a0),d0
    0xe798, // rol.l #3,d0
    0xb380, // eor.l d1,d0
    0x20c0, // move.l d0,(a0)+
    0x51c9, 0xfff6, // dbra d1,loop
    0x60ea, // bra.s, back to lea
];

/// 64 KB of memory and nothing else. An address over it comes round again.
struct Ram(Vec<u8>);

impl Ram {
    const MASK: usize = 0xffff;

    fn new() -> Ram {
        let mut ram = Ram(vec![0; Ram::MASK + 1]);
        // The reset's vectors: the stack, then the program.
        ram.put(0, 0x8000, Size::Long);
        ram.put(4, PROGRAM, Size::Long);
        for (at, word) in (PROGRAM..).step_by(2).zip(WORDS) {
            ram.put(at, word.into(), Size::Word);
        }
        ram
    }

    fn put(&mut self, addr: u32, value: u32, size: Size) {
        for (i, byte) in (0..size.bytes()).rev().enumerate() {
            self.0[(addr as usize + i) & Ram::MASK] = (value >> (8 * byte)) as u8;
        }
    }
}

impl Bus for Ram {
    fn read(&mut self, addr: u32, size: Size, _: FunctionCode) -> Result<u32, BusFault> {
        let byte = |i: u32| u32::from(self.0[(addr + i) as usize & Ram::MASK]);
        Ok((0..size.bytes()).fold(0, |value, i| value << 8 | byte(i)))
    }

    fn write(
        &mut self,
        addr: u32,
        size: Size,
        value: u32,
        _: FunctionCode,
    ) -> Result<(), BusFault> {
        self.put(addr, value, size);
        Ok(())
    }
}

fn steps(model: Model) -> Round {
    let mut ram = Ram::new();
    let mut cpu = Processor::new(model);
    cpu.reset(&mut ram);
    Box::new(move || {
        for _ in 0..STEPS {
            black_box(cpu.step(&mut ram));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_goes_round_on_every_model() {
        for model in [Model::M68000, Model::M68020, Model::M68030, Model::M68040] {
            let mut ram = Ram::new();
            let mut cpu = Processor::new(model);
            cpu.reset(&mut ram);
            for _ in 0..1000 {
                cpu.step(&mut ram);
                let inside = PROGRAM..PROGRAM + 2 * WORDS.len() as u32;
                assert!(inside.contains(&cpu.pc()), "{model:?} at {:#x}", cpu.pc());
            }
            assert_ne!(ram.0[0x3000..0x3100], [0; 0x100], "{model:?}");
        }
    }

    #[test]
    fn the_machines_are_known() {
        for (_, set) in MACHINES {
            assert!(machines::plays(set), "{set}");
        }
    }
}
