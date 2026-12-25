//! The family engine's fast path: the 68020, 68030 and 68040 with timing off, as the machines run them.
//!
//! Every opcode word maps, through a table built when the crate is compiled (`DECODE`, read-only data), to the handler
//! of its instruction: it is decoded once for all, and dispatched by one `match`. The common instructions have
//! handlers of their own here; the others, and every illegal form, go to the general decoder (`Cpu::execute_op`).
//! Each handler does exactly what the general code does, in the same order: the same bus cycles (instruction words
//! included), the same registers, flags, clocks and exceptions.
//!
//! The accesses return `Result<_, Fault>` (a value and a flag, in two registers); the exception that stopped the
//! instruction waits in `Cpu::exc`.
//!
//! A refused access on the 68030 and 68040 puts the registers back as they were at the start of the instruction
//! (`Cpu::bus_error`). The handlers here change no register before their last access but the address registers and
//! the flags: the status register is kept at the start (`undo_sr`) and each change of an address register logged
//! (`log_a`), instead of a copy of every register before every instruction. An instruction left to the general code
//! gets the full copy (`snapshot_all`).

use crate::bus::{Bus, FunctionCode, Size};
use crate::cpu::{Cpu, Exc, SNAP_NONE, SNAP_UNDO, SR_T1};
use crate::ea;
mod ram;

/// An access or an instruction stopped by an exception, which is in `Cpu::exc`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fault;

type F<T = ()> = Result<T, Fault>;

const BYTE: u8 = 0;
const WORD: u8 = 1;
const LONG: u8 = 2;

const fn mask(s: u8) -> u32 {
    match s {
        BYTE => 0xFF,
        WORD => 0xFFFF,
        _ => 0xFFFF_FFFF,
    }
}

const fn msb(s: u8) -> u32 {
    match s {
        BYTE => 0x80,
        WORD => 0x8000,
        _ => 0x8000_0000,
    }
}

const fn size(s: u8) -> Size {
    match s {
        BYTE => Size::Byte,
        WORD => Size::Word,
        _ => Size::Long,
    }
}

const fn sext(s: u8, v: u32) -> u32 {
    match s {
        BYTE => v as u8 as i8 as i32 as u32,
        WORD => v as u16 as i16 as i32 as u32,
        _ => v,
    }
}

// ---- The handlers ----

/// The handler of an opcode word; those of an operation on three sizes go byte, word, long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum H {
    General,
    MoveB,
    MoveW,
    MoveL,
    MoveaW,
    MoveaL,
    ImmB,
    ImmW,
    ImmL,
    BitDynamic,
    BitStatic,
    Nop,
    Rte,
    Rts,
    Trap,
    Link,
    Unlk,
    MoveUsp,
    Swap,
    Ext,
    Movem,
    Pea,
    Lea,
    Jmp,
    Jsr,
    ClrB,
    ClrW,
    ClrL,
    NegB,
    NegW,
    NegL,
    NotB,
    NotW,
    NotL,
    TstB,
    TstW,
    TstL,
    Dbcc,
    Scc,
    AddqA,
    AddqB,
    AddqW,
    AddqL,
    Bcc,
    Moveq,
    OrB,
    OrW,
    OrL,
    AddaW,
    AddaL,
    AddB,
    AddW,
    AddL,
    CmpaW,
    CmpaL,
    CmpB,
    CmpW,
    CmpL,
    EorB,
    EorW,
    EorL,
    MulW,
    Exg,
    AndB,
    AndW,
    AndL,
    ShiftMem,
    ShiftB,
    ShiftW,
    ShiftL,
    MoveByteD,
    LoadByte,
    LoadBytePost,
    LoadBytePre,
    LoadByteDisp,
    LoadByteIndex,
    StoreByte,
    MoveWordD,
    LoadWord,
    LoadWordPost,
    LoadWordDisp,
    StoreWord,
    PopWordToMem,
    PushWordD,
    PushWordA,
    MoveLongA,
    LoadLongPost,
    LoadLongIndex,
    CopyLong,
    FillLong,
    MoveAddressD,
    MoveAddressA,
    AddByteD,
    AddWordD,
    AddAddressA,
    AndByteD,
    XorLongD,
    CmpLongD,
    QuickWordD,
    TestByteD,
    TestLongPost,
    ClearWord,
    ShortBranch,
    LslByteImm,
    Dbra,
}

/// The handler of every opcode word on the 68020, 68030 and 68040 (the same for the three: what differs between them
/// goes to the general code).
static DECODE: [H; 0x10000] = {
    let mut table = [H::General; 0x10000];
    let mut op = 0;
    while op < 0x10000 {
        // Bake the addressing modes of common register and memory forms
        // into the existing handlers. The two register numbers stay dynamic.
        let op16 = op as u16;
        table[op] = match (classify(op16), op16 & 0xf1f8) {
            (H::MoveB, 0x1000) => H::MoveByteD,
            (H::MoveB, 0x1010) => H::LoadByte,
            (H::MoveB, 0x1018) => H::LoadBytePost,
            (H::MoveB, 0x1020) => H::LoadBytePre,
            (H::MoveB, 0x1028) => H::LoadByteDisp,
            (H::MoveB, 0x1030) => H::LoadByteIndex,
            (H::MoveB, 0x1080) => H::StoreByte,
            (H::MoveW, 0x3000) => H::MoveWordD,
            (H::MoveW, 0x3010) => H::LoadWord,
            (H::MoveW, 0x3018) => H::LoadWordPost,
            (H::MoveW, 0x3028) => H::LoadWordDisp,
            (H::MoveW, 0x3080) => H::StoreWord,
            (H::MoveW, 0x3098) => H::PopWordToMem,
            (H::MoveW, 0x3100) => H::PushWordD,
            (H::MoveW, 0x3108) => H::PushWordA,
            (H::MoveL, 0x2008) => H::MoveLongA,
            (H::MoveL, 0x2018) => H::LoadLongPost,
            (H::MoveL, 0x2030) => H::LoadLongIndex,
            (H::MoveL, 0x20d8) => H::CopyLong,
            (H::MoveL, 0x20c0) => H::FillLong,
            (H::MoveaL, 0x2040) => H::MoveAddressD,
            (H::MoveaL, 0x2048) => H::MoveAddressA,
            (H::AddB, 0xd000) => H::AddByteD,
            (H::AddW, 0xd040) => H::AddWordD,
            (H::AddaW, 0xd0c8) => H::AddAddressA,
            (H::AndB, 0xc000) => H::AndByteD,
            (H::EorL, 0xb180) => H::XorLongD,
            (H::CmpL, 0xb080) => H::CmpLongD,
            (H::AddqW, 0x5040) => H::QuickWordD,
            (H::TstB, 0x4000) => H::TestByteD,
            (H::TstL, 0x4098) => H::TestLongPost,
            (H::ClrW, 0x4050) => H::ClearWord,
            (H::Bcc, _) if op16 & 0xFF00 != 0x6100 && op16 as u8 != 0 && op16 as u8 != 255 => {
                H::ShortBranch
            }
            (H::ShiftB, 0xe108) => H::LslByteImm,
            (H::Dbcc, _) if op16 & 0xfff8 == 0x51c8 => H::Dbra,
            (handler, _) => handler,
        };
        op += 1;
    }
    table
};

/// The handler of `op`, following the general decoder's tests in its order (`exec.rs`), with the same operand checks:
/// an illegal form goes to the general code, which takes the exception at the same point.
#[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
const fn classify(op: u16) -> H {
    let mode = ((op >> 3) & 7) as u8;
    let reg = (op & 7) as u8;
    match op >> 12 {
        0 => {
            if op & 0x0100 != 0 {
                // dynamic bit operations (MOVEP with An)
                return if mode == 1 {
                    H::General
                } else if mode == 0
                    || (op >> 6) & 3 == 0 && ea::data(mode, reg)
                    || (op >> 6) & 3 != 0 && ea::memory_alterable(mode, reg)
                {
                    H::BitDynamic
                } else {
                    H::General
                };
            }
            let sub = (op >> 9) & 7;
            if sub == 4 {
                return if mode == 0
                    || (op >> 6) & 3 == 0 && ea::data(mode, reg) && !(mode == 7 && reg == 4)
                    || (op >> 6) & 3 != 0 && ea::memory_alterable(mode, reg)
                {
                    H::BitStatic
                } else {
                    H::General
                };
            }
            // MOVES, CMP2/CHK2/CAS/CAS2, to CCR and SR, illegal operations
            if sub == 7 || op & 0xC0 == 0xC0 || mode == 7 && reg == 4 || sub == 4 {
                return H::General;
            }
            let ok = match sub {
                6 => ea::data(mode, reg),
                0 | 1 | 2 | 3 | 5 => ea::data_alterable(mode, reg),
                _ => false,
            };
            if ok {
                sized(op, [H::ImmB, H::ImmW, H::ImmL])
            } else {
                H::General
            }
        }
        1..=3 => {
            let (dmode, dreg) = (((op >> 6) & 7) as u8, ((op >> 9) & 7) as u8);
            let byte = op >> 12 == 1;
            if !ea::any(mode, reg) || mode == 1 && byte {
                return H::General;
            }
            if dmode == 1 {
                return match op >> 12 {
                    3 => H::MoveaW,
                    2 => H::MoveaL,
                    _ => H::General,
                };
            }
            if !ea::data_alterable(dmode, dreg) {
                return H::General;
            }
            match op >> 12 {
                1 => H::MoveB,
                3 => H::MoveW,
                _ => H::MoveL,
            }
        }
        4 => line4(op, mode, reg),
        5 => {
            if op & 0xC0 == 0xC0 {
                return if mode == 1 {
                    H::Dbcc
                } else if mode == 7 && reg >= 2 && reg <= 4 {
                    H::General // TRAPcc
                } else if ea::data_alterable(mode, reg) {
                    H::Scc
                } else {
                    H::General
                };
            }
            if mode == 1 {
                return if (op >> 6) & 3 == 0 {
                    H::General
                } else {
                    H::AddqA
                };
            }
            if ea::alterable(mode, reg) {
                sized(op, [H::AddqB, H::AddqW, H::AddqL])
            } else {
                H::General
            }
        }
        6 => H::Bcc,
        7 => {
            if op & 0x100 != 0 {
                H::General
            } else {
                H::Moveq
            }
        }
        8 => {
            // DIVU/DIVS, SBCD, PACK, UNPK
            if op & 0xC0 == 0xC0
                || op & 0x1F0 == 0x100
                || op & 0x1F0 == 0x140
                || op & 0x1F0 == 0x180
            {
                return H::General;
            }
            if or_and_operand(op, mode, reg) {
                sized(op, [H::OrB, H::OrW, H::OrL])
            } else {
                H::General
            }
        }
        9 | 0xD => {
            if op & 0xC0 == 0xC0 {
                return if !ea::any(mode, reg) {
                    H::General
                } else if op & 0x100 != 0 {
                    H::AddaL
                } else {
                    H::AddaW
                };
            }
            // ADDX, SUBX
            if op & 0x130 == 0x100 {
                return H::General;
            }
            let ok = if op & 0x100 != 0 {
                ea::memory_alterable(mode, reg)
            } else {
                ea::any(mode, reg) && !(mode == 1 && (op >> 6) & 3 == 0)
            };
            if ok {
                sized(op, [H::AddB, H::AddW, H::AddL])
            } else {
                H::General
            }
        }
        0xB => {
            if op & 0xC0 == 0xC0 {
                return if !ea::any(mode, reg) {
                    H::General
                } else if op & 0x100 != 0 {
                    H::CmpaL
                } else {
                    H::CmpaW
                };
            }
            if op & 0x100 == 0 {
                return if ea::any(mode, reg) && !(mode == 1 && (op >> 6) & 3 == 0) {
                    sized(op, [H::CmpB, H::CmpW, H::CmpL])
                } else {
                    H::General
                };
            }
            // CMPM
            if mode == 1 {
                return H::General;
            }
            if ea::data_alterable(mode, reg) {
                sized(op, [H::EorB, H::EorW, H::EorL])
            } else {
                H::General
            }
        }
        0xC => {
            if op & 0xC0 == 0xC0 {
                return if ea::data(mode, reg) {
                    H::MulW
                } else {
                    H::General
                };
            }
            // ABCD
            if op & 0x1F0 == 0x100 {
                return H::General;
            }
            if matches!(op & 0x1F8, 0x140 | 0x148 | 0x188) {
                return H::Exg;
            }
            if or_and_operand(op, mode, reg) {
                sized(op, [H::AndB, H::AndW, H::AndL])
            } else {
                H::General
            }
        }
        0xE => {
            if op & 0xC0 == 0xC0 {
                // bit fields; memory shifts by one
                return if op & 0x0800 != 0 || !ea::memory_alterable(mode, reg) {
                    H::General
                } else {
                    H::ShiftMem
                };
            }
            sized(op, [H::ShiftB, H::ShiftW, H::ShiftL])
        }
        _ => H::General,
    }
}

/// The handler of the size in bits 7-6 (byte, word, long).
const fn sized(op: u16, handlers: [H; 3]) -> H {
    handlers[((op >> 6) & 3) as usize]
}

/// The operand of OR and AND (`Cpu::or_and`) is legal.
const fn or_and_operand(op: u16, mode: u8, reg: u8) -> bool {
    if op & 0x100 != 0 {
        ea::memory_alterable(mode, reg)
    } else {
        ea::data(mode, reg)
    }
}

/// Line 4, in the order of `Cpu::line4`.
const fn line4(op: u16, mode: u8, reg: u8) -> H {
    match op {
        0x4E71 => return H::Nop,
        0x4E73 => return H::Rte,
        0x4E75 => return H::Rts,
        0x4AFC | 0x4E70 | 0x4E72 | 0x4E74 | 0x4E76 | 0x4E77 | 0x4E7A | 0x4E7B => return H::General,
        _ => {}
    }
    if op & 0xFFF0 == 0x4E40 {
        return H::Trap;
    }
    if op & 0xFFF8 == 0x4E50 {
        return H::Link;
    }
    // LINK.L
    if op & 0xFFF8 == 0x4808 {
        return H::General;
    }
    if op & 0xFFF8 == 0x4E58 {
        return H::Unlk;
    }
    if op & 0xFFF0 == 0x4E60 {
        return H::MoveUsp;
    }
    // BKPT
    if op & 0xFFF8 == 0x4848 {
        return H::General;
    }
    if op & 0xFFF8 == 0x4840 {
        return H::Swap;
    }
    if op & 0xFFB8 == 0x4880 || op & 0xFFF8 == 0x49C0 {
        return H::Ext;
    }
    if op & 0xFB80 == 0x4880 && mode != 0 {
        // the forms `Cpu::movem` accepts: loads from the control modes and (An)+, stores to (An), -(An), (d16,An),
        // (d8,An,Xn) and the absolute addresses
        let legal = if op & 0x0400 != 0 {
            ea::control(mode, reg) || mode == 3
        } else {
            matches!(mode, 2 | 4 | 5 | 6) || mode == 7 && reg <= 1
        };
        return if legal { H::Movem } else { H::General };
    }
    if op & 0xFFC0 == 0x4840 {
        return if ea::control(mode, reg) {
            H::Pea
        } else {
            H::General
        };
    }
    if op & 0xF1C0 == 0x41C0 {
        return if ea::control(mode, reg) {
            H::Lea
        } else {
            H::General
        };
    }
    // CHK, MULx.L and DIVx.L, MOVE from SR and CCR, MOVE to CCR and SR, NBCD, TAS
    if op & 0xF1C0 == 0x4180
        || op & 0xF1C0 == 0x4100
        || op & 0xFFC0 == 0x4C00
        || op & 0xFFC0 == 0x4C40
        || op & 0xFFC0 == 0x40C0
        || op & 0xFFC0 == 0x42C0
        || op & 0xFFC0 == 0x44C0
        || op & 0xFFC0 == 0x46C0
        || op & 0xFFC0 == 0x4800
        || op & 0xFFC0 == 0x4AC0
    {
        return H::General;
    }
    if op & 0xFFC0 == 0x4EC0 {
        return if ea::control(mode, reg) {
            H::Jmp
        } else {
            H::General
        };
    }
    if op & 0xFFC0 == 0x4E80 {
        return if ea::control(mode, reg) {
            H::Jsr
        } else {
            H::General
        };
    }
    let sz = (op >> 6) & 3;
    if sz == 3 {
        return H::General;
    }
    match (op >> 9) & 7 {
        1 if ea::data_alterable(mode, reg) => sized(op, [H::ClrB, H::ClrW, H::ClrL]),
        2 if ea::data_alterable(mode, reg) => sized(op, [H::NegB, H::NegW, H::NegL]),
        3 if ea::data_alterable(mode, reg) => sized(op, [H::NotB, H::NotW, H::NotL]),
        5 if ea::data_alterable(mode, reg) || ea::any(mode, reg) && (sz != 0 || mode != 1) => {
            sized(op, [H::TstB, H::TstW, H::TstL])
        }
        _ => H::General,
    }
}

/// For each condition (`Cpu::condition`), the values of N Z V C (SR bits 3-0) it holds for, a bit each.
const CONDITIONS: [u16; 16] = {
    let mut table = [0u16; 16];
    let mut cc = 0;
    while cc < 16 {
        let mut f = 0;
        while f < 16 {
            let (c, v, z, n) = (f & 1 != 0, f & 2 != 0, f & 4 != 0, f & 8 != 0);
            let holds = match cc {
                0 => true,
                1 => false,
                2 => !c && !z,
                3 => c || z,
                4 => !c,
                5 => c,
                6 => !z,
                7 => z,
                8 => !v,
                9 => v,
                10 => !n,
                11 => n,
                12 => n == v,
                13 => n != v,
                14 => !z && n == v,
                _ => z || n != v,
            };
            if holds {
                table[cc] |= 1 << f;
            }
            f += 1;
        }
        cc += 1;
    }
    table
};

impl Cpu {
    /// `step` on the fast path (the 68020 and later, timing off).
    #[inline(always)]
    pub(crate) fn step_fast<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        if self.halted {
            return 4;
        }
        if self.interrupt_due(bus) {
            return self.clocks.max(44);
        }
        if self.stopped {
            return 4;
        }
        self.insn_pc = self.pc;
        let trace = self.sr & SR_T1 != 0;
        match self.execute_fast(bus) {
            Ok(()) => {
                if trace && !self.stopped {
                    self.trace_exception(bus);
                }
            }
            Err(Fault) => {
                let e = self.exc;
                if e != Exc::Stop {
                    self.process(bus, e);
                }
            }
        }
        // at least the 4 of the opcode word's fetch, its first access
        self.clocks
    }

    /// Runs one instruction: `step`'s `execute`.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute_fast<B: Bus>(&mut self, bus: &mut B) -> F {
        if B::CAN_FAULT && self.model.at_least_030() {
            self.undo_len = 0;
            self.undo_sr = self.sr;
            self.snap = SNAP_UNDO;
        } else {
            self.snap = SNAP_NONE;
        }
        // An instruction at an odd address (byte by byte on the 68020 and later) is the general code's: the fast path's
        // instruction words are all at even addresses.
        if self.pc & 1 != 0 {
            return self.general_odd(bus);
        }
        let op = self.fetch(bus)?;
        match DECODE[op as usize] {
            H::ShortBranch => {
                if self.cond(op >> 8) {
                    self.pc = self.pc.wrapping_add_signed(i32::from(op as i8));
                }
                Ok(())
            }
            H::Dbra => self.f_dbcc(bus, (op & 7) | 0x51c8),
            H::LslByteImm => {
                self.f_shift::<BYTE>((op & 0x0e07) | 0xe108);
                Ok(())
            }
            H::MoveByteD => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1000),
            H::LoadByte => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1010),
            H::LoadBytePost => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1018),
            H::LoadBytePre => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1020),
            H::LoadByteDisp => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1028),
            H::LoadByteIndex => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1030),
            H::StoreByte => self.f_move::<B, BYTE>(bus, (op & 0x0e07) | 0x1080),
            H::MoveWordD => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3000),
            H::LoadWord => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3010),
            H::LoadWordPost => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3018),
            H::LoadWordDisp => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3028),
            H::StoreWord => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3080),
            H::PopWordToMem => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3098),
            H::PushWordD => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3100),
            H::PushWordA => self.f_move::<B, WORD>(bus, (op & 0x0e07) | 0x3108),
            H::MoveLongA => self.f_move::<B, LONG>(bus, (op & 0x0e07) | 0x2008),
            H::LoadLongPost => self.f_move::<B, LONG>(bus, (op & 0x0e07) | 0x2018),
            H::LoadLongIndex => self.f_move::<B, LONG>(bus, (op & 0x0e07) | 0x2030),
            H::CopyLong => self.f_move::<B, LONG>(bus, (op & 0x0e07) | 0x20d8),
            H::FillLong => self.f_move::<B, LONG>(bus, (op & 0x0e07) | 0x20c0),
            H::MoveAddressD => self.f_movea::<B, LONG>(bus, (op & 0x0e07) | 0x2040),
            H::MoveAddressA => self.f_movea::<B, LONG>(bus, (op & 0x0e07) | 0x2048),
            H::AddByteD => self.f_add::<B, BYTE>(bus, (op & 0x0e07) | 0xd000),
            H::AddWordD => self.f_add::<B, WORD>(bus, (op & 0x0e07) | 0xd040),
            H::AddAddressA => self.f_adda::<B, WORD>(bus, (op & 0x0e07) | 0xd0c8),
            H::AndByteD => self.f_or_and::<B, BYTE, false>(bus, (op & 0x0e07) | 0xc000),
            H::XorLongD => self.f_eor::<B, LONG>(bus, (op & 0x0e07) | 0xb180),
            H::CmpLongD => self.f_cmp::<B, LONG>(bus, (op & 0x0e07) | 0xb080),
            H::QuickWordD => self.f_addq::<B, WORD>(bus, (op & 0x0e07) | 0x5040),
            H::TestByteD => self.f_tst::<B, BYTE>(bus, (op & 0x0e07) | 0x4a00),
            H::TestLongPost => self.f_tst::<B, LONG>(bus, (op & 0x0e07) | 0x4a98),
            H::ClearWord => self.f_clr::<B, WORD>(bus, (op & 0x0e07) | 0x4250),
            H::MoveB => self.f_move::<B, BYTE>(bus, op),
            H::MoveW => self.f_move::<B, WORD>(bus, op),
            H::MoveL => self.f_move::<B, LONG>(bus, op),
            H::MoveaW => self.f_movea::<B, WORD>(bus, op),
            H::MoveaL => self.f_movea::<B, LONG>(bus, op),
            H::ImmB => self.f_imm::<B, BYTE>(bus, op),
            H::ImmW => self.f_imm::<B, WORD>(bus, op),
            H::ImmL => self.f_imm::<B, LONG>(bus, op),
            H::BitDynamic => {
                let bit = self.d[((op >> 9) & 7) as usize];
                self.f_bit(bus, op, bit)
            }
            H::BitStatic => match self.fetch(bus) {
                Ok(bit) => self.f_bit(bus, op, bit),
                Err(f) => Err(f),
            },
            H::Nop => Ok(()),
            H::Rte => self.rte_saved(bus),
            H::Rts => match self.f_pop(bus) {
                Ok(pc) => {
                    self.pc = pc;
                    Ok(())
                }
                Err(f) => Err(f),
            },
            H::Trap => self.fail(Exc::Vector {
                vector: 32 + (op & 15) as u8,
                at_insn: false,
                format2: false,
            }),
            H::Link => self.f_link(bus, op),
            H::Unlk => self.f_unlk(bus, op),
            H::MoveUsp => self.f_move_usp(op),
            H::Swap => {
                let r = (op & 7) as usize;
                let v = self.d[r].rotate_left(16);
                self.d[r] = v;
                self.nz::<LONG>(v);
                Ok(())
            }
            H::Ext => {
                self.f_ext(op);
                Ok(())
            }
            H::Movem => self.f_movem(bus, op),
            H::Pea => match self.ea_addr::<B, LONG>(bus, (op >> 3) & 7, (op & 7) as usize) {
                Ok(a) => self.f_push(bus, a),
                Err(f) => Err(f),
            },
            H::Lea => match self.ea_addr::<B, LONG>(bus, (op >> 3) & 7, (op & 7) as usize) {
                Ok(a) => {
                    self.a[((op >> 9) & 7) as usize] = a;
                    Ok(())
                }
                Err(f) => Err(f),
            },
            H::Jmp => match self.ea_addr::<B, LONG>(bus, (op >> 3) & 7, (op & 7) as usize) {
                Ok(a) => {
                    self.pc = a;
                    Ok(())
                }
                Err(f) => Err(f),
            },
            H::Jsr => self.f_jsr(bus, op),
            H::ClrB => self.f_clr::<B, BYTE>(bus, op),
            H::ClrW => self.f_clr::<B, WORD>(bus, op),
            H::ClrL => self.f_clr::<B, LONG>(bus, op),
            H::NegB => self.f_neg::<B, BYTE>(bus, op),
            H::NegW => self.f_neg::<B, WORD>(bus, op),
            H::NegL => self.f_neg::<B, LONG>(bus, op),
            H::NotB => self.f_not::<B, BYTE>(bus, op),
            H::NotW => self.f_not::<B, WORD>(bus, op),
            H::NotL => self.f_not::<B, LONG>(bus, op),
            H::TstB => self.f_tst::<B, BYTE>(bus, op),
            H::TstW => self.f_tst::<B, WORD>(bus, op),
            H::TstL => self.f_tst::<B, LONG>(bus, op),
            H::Dbcc => self.f_dbcc(bus, op),
            H::Scc => self.f_scc(bus, op),
            H::AddqA => {
                let q = ((op >> 9).wrapping_sub(1) & 7) + 1;
                let r = (op & 7) as usize;
                self.a[r] = if op & 0x100 != 0 {
                    self.a[r].wrapping_sub(q)
                } else {
                    self.a[r].wrapping_add(q)
                };
                Ok(())
            }
            H::AddqB => self.f_addq::<B, BYTE>(bus, op),
            H::AddqW => self.f_addq::<B, WORD>(bus, op),
            H::AddqL => self.f_addq::<B, LONG>(bus, op),
            H::Bcc => self.f_bcc(bus, op),
            H::Moveq => {
                let v = i32::from(op as u8 as i8) as u32;
                self.d[((op >> 9) & 7) as usize] = v;
                self.nz::<LONG>(v);
                Ok(())
            }
            H::OrB => self.f_or_and::<B, BYTE, true>(bus, op),
            H::OrW => self.f_or_and::<B, WORD, true>(bus, op),
            H::OrL => self.f_or_and::<B, LONG, true>(bus, op),
            H::AndB => self.f_or_and::<B, BYTE, false>(bus, op),
            H::AndW => self.f_or_and::<B, WORD, false>(bus, op),
            H::AndL => self.f_or_and::<B, LONG, false>(bus, op),
            H::AddaW => self.f_adda::<B, WORD>(bus, op),
            H::AddaL => self.f_adda::<B, LONG>(bus, op),
            H::AddB => self.f_add::<B, BYTE>(bus, op),
            H::AddW => self.f_add::<B, WORD>(bus, op),
            H::AddL => self.f_add::<B, LONG>(bus, op),
            H::CmpaW => self.f_cmpa::<B, WORD>(bus, op),
            H::CmpaL => self.f_cmpa::<B, LONG>(bus, op),
            H::CmpB => self.f_cmp::<B, BYTE>(bus, op),
            H::CmpW => self.f_cmp::<B, WORD>(bus, op),
            H::CmpL => self.f_cmp::<B, LONG>(bus, op),
            H::EorB => self.f_eor::<B, BYTE>(bus, op),
            H::EorW => self.f_eor::<B, WORD>(bus, op),
            H::EorL => self.f_eor::<B, LONG>(bus, op),
            H::MulW => self.f_mul(bus, op),
            H::Exg => {
                let (x, y) = (((op >> 9) & 7) as usize, (op & 7) as usize);
                match op & 0x1F8 {
                    0x140 => self.d.swap(x, y),
                    0x148 => self.a.swap(x, y),
                    _ => core::mem::swap(&mut self.d[x], &mut self.a[y]),
                }
                Ok(())
            }
            H::ShiftMem => self.f_shift_mem(bus, op),
            H::ShiftB => {
                self.f_shift::<BYTE>(op);
                Ok(())
            }
            H::ShiftW => {
                self.f_shift::<WORD>(op);
                Ok(())
            }
            H::ShiftL => {
                self.f_shift::<LONG>(op);
                Ok(())
            }
            H::General => self.general(bus, op as u16),
        }
    }

    /// An instruction the general code decodes and runs: it may change any register before a refused access, so the
    /// 68030 and 68040 keep them all.
    #[inline(never)]
    fn general<B: Bus>(&mut self, bus: &mut B, op: u16) -> F {
        if B::CAN_FAULT && self.snap != SNAP_NONE {
            self.snapshot_all();
        }
        let r = self.execute_op(bus, op);
        self.done(r)
    }

    /// The general code's result as the fast path's.
    #[inline(always)]
    fn done(&mut self, r: Result<(), Exc>) -> F {
        match r {
            Ok(()) => Ok(()),
            Err(e) => self.fail(e),
        }
    }

    /// An instruction at an odd address, by the general code.
    #[cold]
    #[inline(never)]
    fn general_odd<B: Bus>(&mut self, bus: &mut B) -> F {
        if B::CAN_FAULT && self.snap != SNAP_NONE {
            self.snapshot_all();
        }
        let r = self.execute(bus);
        self.done(r)
    }

    /// RTE, by the general code: its pops move A7 between the reads.
    #[inline(never)]
    fn rte_saved<B: Bus>(&mut self, bus: &mut B) -> F {
        if B::CAN_FAULT && self.snap != SNAP_NONE {
            self.snapshot_all();
        }
        let r = self.rte(bus);
        self.done(r)
    }

    #[inline(always)]
    fn fail<T>(&mut self, e: Exc) -> F<T> {
        self.exc = e;
        Err(Fault)
    }

    /// Logs the value address register `r` had before the instruction changed it, for a refused access to undo on the
    /// 68030 and 68040.
    #[inline(always)]
    fn log_a<B: Bus>(&mut self, r: usize, old: u32) {
        if !B::CAN_FAULT || self.snap == SNAP_NONE {
            return;
        }
        let i = usize::from(self.undo_len & 3);
        self.undo_reg[i] = r as u8;
        self.undo_val[i] = old;
        self.undo_len = self.undo_len.wrapping_add(1);
    }

    // ---- accesses ----

    /// The next instruction word (`fetch_word`), at an even address (`execute_fast`).
    #[inline(always)]
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> F<u32> {
        let pc = self.pc;
        self.clocks += 4;
        let fc = self.prog_fc();
        let Ok(p) = bus.translate(pc, FunctionCode(fc), false) else {
            return self.fail(Exc::BusError {
                addr: pc,
                write: false,
                fc,
            });
        };
        let Ok(v) = bus.fetch_word(p & self.address_mask, FunctionCode(fc)) else {
            return self.fail(Exc::BusError {
                addr: pc,
                write: false,
                fc,
            });
        };
        self.pc = pc.wrapping_add(2);
        Ok(v & 0xFFFF)
    }

    /// Two instruction words, the first one high.
    #[inline(always)]
    fn fetch_long32<B: Bus>(&mut self, bus: &mut B) -> F<u32> {
        let hi = self.fetch(bus)?;
        let lo = self.fetch(bus)?;
        Ok(hi << 16 | lo)
    }

    /// The immediate operand of size `S`.
    #[inline(always)]
    fn imm<B: Bus, const S: u8>(&mut self, bus: &mut B) -> F<u32> {
        match S {
            BYTE => Ok(self.fetch(bus)? & 0xFF),
            WORD => self.fetch(bus),
            _ => self.fetch_long32(bus),
        }
    }

    /// A data read of size `S` (`rd`), out of line.
    #[inline(never)]
    fn f_rd<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32) -> F<u32> {
        self.read_at::<B, S>(bus, addr)
    }

    /// A data read of size `S` (`rd`).
    #[inline(always)]
    fn read_at<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32) -> F<u32> {
        if S != BYTE && (addr & 1 != 0 || S == LONG && addr & 2 != 0) {
            return self.rd_split::<B, S>(bus, addr);
        }
        self.clocks += 4;
        let fc = self.data_fc();
        let Ok(p) = bus.translate(addr, FunctionCode(fc), false) else {
            return self.fail(Exc::BusError {
                addr,
                write: false,
                fc,
            });
        };
        let Ok(v) = bus.read(p & self.address_mask, size(S), FunctionCode(fc)) else {
            return self.fail(Exc::BusError {
                addr,
                write: false,
                fc,
            });
        };
        Ok(v & mask(S))
    }

    /// A read the general code splits (odd address, or a long on a word boundary).
    #[inline(never)]
    fn rd_split<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32) -> F<u32> {
        let fc = self.data_fc();
        match self.read_mem(bus, addr, size(S), fc) {
            Ok(v) => Ok(v),
            Err(e) => self.fail(e),
        }
    }

    /// A data write of size `S` (`wr`), out of line.
    #[inline(never)]
    fn f_wr<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32, value: u32) -> F {
        self.write_at::<B, S>(bus, addr, value)
    }

    /// A data write of size `S` (`wr`).
    #[inline(always)]
    fn write_at<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32, value: u32) -> F {
        if S != BYTE && (addr & 1 != 0 || S == LONG && addr & 2 != 0) {
            return self.wr_split::<B, S>(bus, addr, value);
        }
        self.clocks += 4;
        let fc = self.data_fc();
        self.last_write = (value, size(S).bytes() as u8);
        let Ok(p) = bus.translate(addr, FunctionCode(fc), true) else {
            return self.fail(Exc::BusError {
                addr,
                write: true,
                fc,
            });
        };
        let Ok(()) = bus.write(
            p & self.address_mask,
            size(S),
            value & mask(S),
            FunctionCode(fc),
        ) else {
            return self.fail(Exc::BusError {
                addr,
                write: true,
                fc,
            });
        };
        Ok(())
    }

    /// A write the general code splits.
    #[inline(never)]
    fn wr_split<B: Bus, const S: u8>(&mut self, bus: &mut B, addr: u32, value: u32) -> F {
        let fc = self.data_fc();
        match self.write_mem(bus, addr, size(S), value, fc) {
            Ok(()) => Ok(()),
            Err(e) => self.fail(e),
        }
    }

    #[inline(always)]
    fn f_push<B: Bus>(&mut self, bus: &mut B, v: u32) -> F {
        let old = self.a[7];
        self.log_a::<B>(7, old);
        let a = old.wrapping_sub(4);
        self.a[7] = a;
        self.f_wr::<B, LONG>(bus, a, v)
    }

    #[inline(always)]
    fn f_pop<B: Bus>(&mut self, bus: &mut B) -> F<u32> {
        let a = self.a[7];
        let v = self.f_rd::<B, LONG>(bus, a)?;
        self.a[7] = a.wrapping_add(4);
        Ok(v)
    }

    // ---- effective addresses ----

    /// The address of a memory operand, mode 2 to 7 (`decode_ea`): its extension words fetched, `(An)+` and `-(An)`
    /// applied (and logged).
    #[inline(always)]
    fn ea_addr<B: Bus, const S: u8>(&mut self, bus: &mut B, mode: u32, r: usize) -> F<u32> {
        match mode & 7 {
            2 => Ok(self.a[r]),
            3 => {
                let a = self.a[r];
                self.log_a::<B>(r, a);
                self.a[r] = a.wrapping_add(if S == BYTE && r == 7 { 2 } else { 1 << S });
                Ok(a)
            }
            4 => {
                let old = self.a[r];
                self.log_a::<B>(r, old);
                let a = old.wrapping_sub(if S == BYTE && r == 7 { 2 } else { 1 << S });
                self.a[r] = a;
                Ok(a)
            }
            5 => {
                let d = i32::from(self.fetch(bus)? as u16 as i16) as u32;
                Ok(self.a[r].wrapping_add(d))
            }
            0 | 1 => {
                // registers: never asked
                let e = self.illegal();
                self.fail(e)
            }
            _ => self.ea_far(bus, mode, r),
        }
    }

    /// The memory modes with an index or an address in the instruction: `(d8,An,Xn)` and the full formats, the absolute
    /// and PC-relative modes (`ea_addr`, out of line: they fetch words anyway).
    #[inline(never)]
    fn ea_far<B: Bus>(&mut self, bus: &mut B, mode: u32, r: usize) -> F<u32> {
        if mode & 7 == 6 {
            let pc = self.pc;
            let base = self.a[r];
            return self.index(bus, base, pc, false);
        }
        match r {
            0 => Ok(i32::from(self.fetch(bus)? as u16 as i16) as u32),
            1 => self.fetch_long32(bus),
            2 => {
                let pc = self.pc;
                let d = i32::from(self.fetch(bus)? as u16 as i16) as u32;
                Ok(pc.wrapping_add(d))
            }
            3 => {
                let pc = self.pc;
                self.index(bus, 0, pc, true)
            }
            _ => {
                let e = self.illegal();
                self.fail(e)
            }
        }
    }

    /// An index mode (`index_mode`): the brief format here, the full one by the general code.
    #[inline(always)]
    fn index<B: Bus>(
        &mut self,
        bus: &mut B,
        base: u32,
        pc_of_ext: u32,
        pc_relative: bool,
    ) -> F<u32> {
        let ext = self.fetch(bus)?;
        if ext & 0x0100 != 0 {
            return self.index_full(bus, ext as u16, base, pc_of_ext, pc_relative);
        }
        let reg = ((ext >> 12) & 7) as usize;
        let value = if ext & 0x8000 != 0 {
            self.a[reg]
        } else {
            self.d[reg]
        };
        let value = if ext & 0x0800 != 0 {
            value
        } else {
            i32::from(value as u16 as i16) as u32
        };
        let disp = i32::from(ext as u8 as i8) as u32;
        let b = if pc_relative { pc_of_ext } else { base };
        Ok(b.wrapping_add(disp).wrapping_add(value << ((ext >> 9) & 3)))
    }

    #[inline(never)]
    fn index_full<B: Bus>(
        &mut self,
        bus: &mut B,
        ext: u16,
        base: u32,
        pc_of_ext: u32,
        pc_relative: bool,
    ) -> F<u32> {
        match self.index_ext(bus, ext, base, pc_of_ext, pc_relative) {
            Ok(v) => Ok(v),
            Err(e) => self.fail(e),
        }
    }

    /// A source operand of size `S` (`decode_ea` and `read_ea`), any mode.
    #[inline(always)]
    fn src<B: Bus, const S: u8>(&mut self, bus: &mut B, mode: u32, reg: u32) -> F<u32> {
        let r = reg as usize & 7;
        match mode & 7 {
            0 => Ok(self.d[r] & mask(S)),
            1 => Ok(self.a[r] & mask(S)),
            7 if r == 4 => self.imm::<B, S>(bus),
            _ => {
                let a = self.ea_addr::<B, S>(bus, mode, r)?;
                self.f_rd::<B, S>(bus, a)
            }
        }
    }

    /// Reads the operand of a read-modify-write, a data register (`mode` 0) or memory: its value and its address.
    #[inline(always)]
    fn rmw_read<B: Bus, const S: u8>(&mut self, bus: &mut B, mode: u32, r: usize) -> F<(u32, u32)> {
        if mode == 0 {
            Ok((self.d[r] & mask(S), 0))
        } else {
            let a = self.ea_addr::<B, S>(bus, mode, r)?;
            Ok((self.f_rd::<B, S>(bus, a)?, a))
        }
    }

    /// Writes the result of a read-modify-write back where `rmw_read` read it.
    #[inline(always)]
    fn rmw_write<B: Bus, const S: u8>(
        &mut self,
        bus: &mut B,
        mode: u32,
        r: usize,
        a: u32,
        v: u32,
    ) -> F {
        if mode == 0 {
            self.d[r] = (self.d[r] & !mask(S)) | (v & mask(S));
            Ok(())
        } else {
            self.f_wr::<B, S>(bus, a, v)
        }
    }

    // ---- flags ----

    #[inline(always)]
    fn cond(&self, cc: u32) -> bool {
        (CONDITIONS[cc as usize & 15] >> (self.sr & 15)) & 1 != 0
    }

    /// N and Z of `v`, V and C cleared, X kept.
    #[inline(always)]
    fn nz<const S: u8>(&mut self, v: u32) {
        let n = u16::from(v & msb(S) != 0) << 3;
        let z = u16::from(v & mask(S) == 0) << 2;
        self.sr = (self.sr & !0x0F) | n | z;
    }

    /// `dst + src` with X N Z V C (`add`).
    #[inline(always)]
    fn add_flags<const S: u8>(&mut self, src: u32, dst: u32) -> u32 {
        let (s, d) = (src & mask(S), dst & mask(S));
        let r = s.wrapping_add(d) & mask(S);
        let c = u16::from(((s & d) | ((s | d) & !r)) & msb(S) != 0);
        let v = u16::from(((s ^ r) & (d ^ r)) & msb(S) != 0) << 1;
        let n = u16::from(r & msb(S) != 0) << 3;
        let z = u16::from(r == 0) << 2;
        self.sr = (self.sr & !0x1F) | (c * 0x11) | v | n | z;
        r
    }

    /// `dst - src` with N Z V C, and X too if `X` (`sub`).
    #[inline(always)]
    fn sub_flags<const S: u8, const X: bool>(&mut self, src: u32, dst: u32) -> u32 {
        let (s, d) = (src & mask(S), dst & mask(S));
        let r = d.wrapping_sub(s) & mask(S);
        let c = u16::from(((s & !d) | ((s | !d) & r)) & msb(S) != 0);
        let v = u16::from(((s ^ d) & (r ^ d)) & msb(S) != 0) << 1;
        let n = u16::from(r & msb(S) != 0) << 3;
        let z = u16::from(r == 0) << 2;
        self.sr = if X {
            (self.sr & !0x1F) | (c * 0x11) | v | n | z
        } else {
            (self.sr & !0x0F) | c | v | n | z
        };
        r
    }

    // ---- the instructions ----

    #[inline(always)]
    fn f_move<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let v = self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?;
        let (dmode, dreg) = ((op >> 6) & 7, ((op >> 9) & 7) as usize);
        if dmode == 0 {
            self.nz::<S>(v);
            self.d[dreg] = (self.d[dreg] & !mask(S)) | v;
            return Ok(());
        }
        let a = self.ea_addr::<B, S>(bus, dmode, dreg)?;
        // the flags first: a write the MMU refuses on the 68040 is posted, the instruction ends and its flags are stacked
        self.nz::<S>(v);
        self.f_wr::<B, S>(bus, a, v)
    }

    #[inline(always)]
    fn f_movea<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let v = self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?;
        self.a[((op >> 9) & 7) as usize] = sext(S, v);
        Ok(())
    }

    /// ORI ANDI SUBI ADDI EORI CMPI.
    #[inline(always)]
    fn f_imm<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let imm = self.imm::<B, S>(bus)?;
        let (mode, reg) = ((op >> 3) & 7, op & 7);
        let sub = (op >> 9) & 7;
        if sub == 6 {
            let d = self.src::<B, S>(bus, mode, reg)?;
            self.sub_flags::<S, false>(imm, d);
            return Ok(());
        }
        let r = reg as usize;
        let (d, a) = self.rmw_read::<B, S>(bus, mode, r)?;
        let v = match sub {
            2 => self.sub_flags::<S, true>(imm, d),
            3 => self.add_flags::<S>(imm, d),
            _ => {
                let v = match sub {
                    0 => d | imm,
                    1 => d & imm,
                    _ => d ^ imm,
                };
                self.nz::<S>(v);
                v
            }
        };
        self.rmw_write::<B, S>(bus, mode, r, a, v)
    }

    /// BTST BCHG BCLR BSET, the bit number `bit` (from Dn or the extension word).
    #[inline(always)]
    fn f_bit<B: Bus>(&mut self, bus: &mut B, op: u32, bit: u32) -> F {
        let (mode, reg) = ((op >> 3) & 7, (op & 7) as usize);
        let kind = (op >> 6) & 3;
        let apply = |kind: u32, v: u32, b: u32| match kind {
            1 => v ^ (1 << b),
            2 => v & !(1 << b),
            _ => v | (1 << b),
        };
        if mode == 0 {
            let b = bit & 31;
            let v = self.d[reg];
            self.set_z(v & (1 << b) == 0);
            if kind != 0 {
                self.d[reg] = apply(kind, v, b);
            }
            return Ok(());
        }
        let b = bit & 7;
        if kind == 0 {
            let v = self.src::<B, BYTE>(bus, mode, reg as u32)?;
            self.set_z(v & (1 << b) == 0);
            return Ok(());
        }
        let a = self.ea_addr::<B, BYTE>(bus, mode, reg)?;
        let v = self.f_rd::<B, BYTE>(bus, a)?;
        self.set_z(v & (1 << b) == 0);
        self.f_wr::<B, BYTE>(bus, a, apply(kind, v, b))
    }

    #[inline(always)]
    fn set_z(&mut self, z: bool) {
        self.sr = (self.sr & !4) | u16::from(z) << 2;
    }

    #[inline(always)]
    fn f_link<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let disp = i32::from(self.fetch(bus)? as u16 as i16) as u32;
        let reg = (op & 7) as usize;
        // LINK A7 stacks the decremented stack pointer
        let v = if reg == 7 {
            self.a[7].wrapping_sub(4)
        } else {
            self.a[reg]
        };
        self.f_push(bus, v)?;
        self.a[reg] = self.a[7];
        self.a[7] = self.a[7].wrapping_add(disp);
        Ok(())
    }

    #[inline(always)]
    fn f_unlk<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let reg = (op & 7) as usize;
        let old = self.a[7];
        self.log_a::<B>(7, old);
        self.a[7] = self.a[reg];
        let v = self.f_pop(bus)?;
        self.a[reg] = v;
        Ok(())
    }

    #[inline(always)]
    fn f_move_usp(&mut self, op: u32) -> F {
        if !self.supervisor() {
            return self.fail(Exc::Vector {
                vector: 8,
                at_insn: true,
                format2: false,
            });
        }
        let reg = (op & 7) as usize;
        if op & 8 != 0 {
            self.a[reg] = self.usp;
        } else {
            self.usp = self.a[reg];
        }
        Ok(())
    }

    /// EXT.W, EXT.L, EXTB.L.
    #[inline(always)]
    fn f_ext(&mut self, op: u32) {
        let r = (op & 7) as usize;
        let d = self.d[r];
        if op & 0xFFF8 == 0x4880 {
            let v = u32::from(i16::from(d as u8 as i8) as u16) | d & 0xFFFF_0000;
            self.d[r] = v;
            self.nz::<WORD>(v);
        } else {
            let v = if op & 0xFFF8 == 0x48C0 {
                i32::from(d as u16 as i16) as u32
            } else {
                i32::from(d as u8 as i8) as u32
            };
            self.d[r] = v;
            self.nz::<LONG>(v);
        }
    }

    #[inline(always)]
    fn f_jsr<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let a = self.ea_addr::<B, LONG>(bus, (op >> 3) & 7, (op & 7) as usize)?;
        let pc = self.pc;
        self.f_push(bus, pc)?;
        self.pc = a;
        Ok(())
    }

    #[inline(always)]
    fn f_clr<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        if mode == 0 {
            self.d[r] &= !mask(S);
        } else {
            let a = self.ea_addr::<B, S>(bus, mode, r)?;
            self.f_wr::<B, S>(bus, a, 0)?;
        }
        // N cleared, Z set, V and C cleared, after the write
        self.sr = (self.sr & !0x0F) | 4;
        Ok(())
    }

    #[inline(always)]
    fn f_neg<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        let (d, a) = self.rmw_read::<B, S>(bus, mode, r)?;
        let v = self.sub_flags::<S, true>(d, 0);
        self.rmw_write::<B, S>(bus, mode, r, a, v)
    }

    #[inline(always)]
    fn f_not<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        let (d, a) = self.rmw_read::<B, S>(bus, mode, r)?;
        let v = !d & mask(S);
        self.nz::<S>(v);
        self.rmw_write::<B, S>(bus, mode, r, a, v)
    }

    #[inline(always)]
    fn f_tst<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let v = self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?;
        self.nz::<S>(v);
        Ok(())
    }

    #[inline(always)]
    fn f_dbcc<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let base = self.pc;
        let disp = i32::from(self.fetch(bus)? as u16 as i16) as u32;
        if !self.cond(op >> 8) {
            let r = (op & 7) as usize;
            let d = self.d[r];
            let n = (d as u16).wrapping_sub(1);
            self.d[r] = (d & 0xFFFF_0000) | u32::from(n);
            if n != 0xFFFF {
                self.pc = base.wrapping_add(disp);
            }
        }
        Ok(())
    }

    #[inline(always)]
    fn f_scc<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        if mode == 0 {
            let v = if self.cond(op >> 8) { 0xFF } else { 0 };
            self.d[r] = (self.d[r] & !0xFF) | v;
            return Ok(());
        }
        let a = self.ea_addr::<B, BYTE>(bus, mode, r)?;
        let v = if self.cond(op >> 8) { 0xFF } else { 0 };
        self.f_wr::<B, BYTE>(bus, a, v)
    }

    #[inline(always)]
    fn f_addq<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let q = ((op >> 9).wrapping_sub(1) & 7) + 1;
        let sub = op & 0x100 != 0;
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        let (d, a) = self.rmw_read::<B, S>(bus, mode, r)?;
        let v = if sub {
            self.sub_flags::<S, true>(q, d)
        } else {
            self.add_flags::<S>(q, d)
        };
        self.rmw_write::<B, S>(bus, mode, r, a, v)
    }

    #[inline(always)]
    fn f_bcc<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let base = self.pc;
        let disp = match op & 0xFF {
            0 => i32::from(self.fetch(bus)? as u16 as i16) as u32,
            0xFF => self.fetch_long32(bus)?,
            d => i32::from(d as u8 as i8) as u32,
        };
        let cc = (op >> 8) & 15;
        if cc == 1 {
            let pc = self.pc;
            self.f_push(bus, pc)?;
            self.pc = base.wrapping_add(disp);
        } else if self.cond(cc) {
            self.pc = base.wrapping_add(disp);
        }
        Ok(())
    }

    #[inline(always)]
    fn f_or_and<B: Bus, const S: u8, const OR: bool>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, reg) = ((op >> 3) & 7, op & 7);
        let dn = ((op >> 9) & 7) as usize;
        if op & 0x100 != 0 {
            let (s, a) = self.rmw_read::<B, S>(bus, mode, reg as usize)?;
            let d = self.d[dn] & mask(S);
            let r = if OR { s | d } else { s & d };
            self.nz::<S>(r);
            return self.rmw_write::<B, S>(bus, mode, reg as usize, a, r);
        }
        let s = self.src::<B, S>(bus, mode, reg)?;
        let d = self.d[dn] & mask(S);
        let r = if OR { s | d } else { s & d };
        self.nz::<S>(r);
        self.d[dn] = (self.d[dn] & !mask(S)) | r;
        Ok(())
    }

    #[inline(always)]
    fn f_adda<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let v = sext(S, self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?);
        let a = &mut self.a[((op >> 9) & 7) as usize];
        *a = if op >> 12 == 0xD {
            a.wrapping_add(v)
        } else {
            a.wrapping_sub(v)
        };
        Ok(())
    }

    /// ADD and SUB.
    #[inline(always)]
    fn f_add<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let adding = op >> 12 == 0xD;
        let (mode, reg) = ((op >> 3) & 7, op & 7);
        let dn = ((op >> 9) & 7) as usize;
        if op & 0x100 != 0 {
            let (s, a) = self.rmw_read::<B, S>(bus, mode, reg as usize)?;
            let dv = self.d[dn] & mask(S);
            let r = if adding {
                self.add_flags::<S>(dv, s)
            } else {
                self.sub_flags::<S, true>(dv, s)
            };
            return self.rmw_write::<B, S>(bus, mode, reg as usize, a, r);
        }
        let s = self.src::<B, S>(bus, mode, reg)?;
        let dv = self.d[dn] & mask(S);
        let r = if adding {
            self.add_flags::<S>(s, dv)
        } else {
            self.sub_flags::<S, true>(s, dv)
        };
        self.d[dn] = (self.d[dn] & !mask(S)) | r;
        Ok(())
    }

    #[inline(always)]
    fn f_cmpa<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let v = sext(S, self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?);
        let a = self.a[((op >> 9) & 7) as usize];
        self.sub_flags::<LONG, false>(v, a);
        Ok(())
    }

    #[inline(always)]
    fn f_cmp<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let s = self.src::<B, S>(bus, (op >> 3) & 7, op & 7)?;
        let d = self.d[((op >> 9) & 7) as usize] & mask(S);
        self.sub_flags::<S, false>(s, d);
        Ok(())
    }

    #[inline(always)]
    fn f_eor<B: Bus, const S: u8>(&mut self, bus: &mut B, op: u32) -> F {
        let dn = ((op >> 9) & 7) as usize;
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        let (d, a) = self.rmw_read::<B, S>(bus, mode, r)?;
        let v = (d ^ self.d[dn]) & mask(S);
        self.nz::<S>(v);
        self.rmw_write::<B, S>(bus, mode, r, a, v)
    }

    /// The shifts and rotates of a word in memory, by one bit.
    #[inline(always)]
    fn f_shift_mem<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let kind = ((op >> 9) & 3) as u8;
        let left = op & 0x100 != 0;
        let (mode, r) = ((op >> 3) & 7, (op & 7) as usize);
        let (d, a) = self.rmw_read::<B, WORD>(bus, mode, r)?;
        let v = self.shift_bits::<16>(kind, left, 1, d);
        self.rmw_write::<B, WORD>(bus, mode, r, a, v)
    }

    /// MOVEM (`Cpu::movem`), a legal form. The registers loaded from memory change one by one, so a load keeps every
    /// register for a refused access to restore; a store changes none before its last write.
    #[inline(never)]
    fn f_movem<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let (mode, reg) = ((op >> 3) & 7, (op & 7) as usize);
        let mask = self.fetch(bus)?;
        if op & 0x0400 != 0 {
            if B::CAN_FAULT && self.snap != SNAP_NONE {
                self.snapshot_all();
            }
            let addr = if mode == 3 {
                self.a[reg]
            } else {
                self.ea_addr::<B, LONG>(bus, mode, reg)?
            };
            // D0 to D7 in bits 0 to 7, A0 to A7 in bits 8 to 15
            let addr = if op & 0x40 != 0 {
                self.movem_load::<B, LONG>(bus, addr, mask)?
            } else {
                self.movem_load::<B, WORD>(bus, addr, mask)?
            };
            if mode == 3 {
                self.a[reg] = addr;
            }
            return Ok(());
        }
        if op & 0x40 != 0 {
            self.movem_store::<B, LONG>(bus, mode, reg, mask)
        } else {
            self.movem_store::<B, WORD>(bus, mode, reg, mask)
        }
    }

    /// Loads the registers of `mask` from `addr` on; the address after them.
    #[inline(always)]
    fn movem_load<B: Bus, const S: u8>(&mut self, bus: &mut B, mut addr: u32, mask: u32) -> F<u32> {
        let mut bits = mask & 0xFF;
        let mut i = 0;
        while bits != 0 {
            if bits & 1 != 0 {
                self.d[i & 7] = sext(S, self.read_at::<B, S>(bus, addr)?);
                addr = addr.wrapping_add(1 << S);
            }
            bits >>= 1;
            i += 1;
        }
        let mut bits = mask >> 8;
        let mut i = 0;
        while bits != 0 {
            if bits & 1 != 0 {
                self.a[i & 7] = sext(S, self.read_at::<B, S>(bus, addr)?);
                addr = addr.wrapping_add(1 << S);
            }
            bits >>= 1;
            i += 1;
        }
        Ok(addr)
    }

    /// Stores the registers of `mask` to the memory operand `mode`/`reg`.
    #[inline(always)]
    fn movem_store<B: Bus, const S: u8>(
        &mut self,
        bus: &mut B,
        mode: u32,
        reg: usize,
        mask: u32,
    ) -> F {
        let step = 1 << S;
        if mode == 4 {
            // A7 to A0 in bits 0 to 7, D7 to D0 in bits 8 to 15, stored downwards; the address register itself as it will
            // be at the end
            let start = self.a[reg];
            let mut addr = start;
            let mut bits = mask & 0xFF;
            let mut i = 0;
            while bits != 0 {
                if bits & 1 != 0 {
                    let r = 7 - i;
                    let v = if r == reg {
                        start.wrapping_sub(mask.count_ones() * step)
                    } else {
                        self.a[r & 7]
                    };
                    addr = addr.wrapping_sub(step);
                    self.write_at::<B, S>(bus, addr, v)?;
                }
                bits >>= 1;
                i += 1;
            }
            let mut bits = mask >> 8;
            let mut i = 0;
            while bits != 0 {
                if bits & 1 != 0 {
                    addr = addr.wrapping_sub(step);
                    let v = self.d[(7 - i) & 7];
                    self.write_at::<B, S>(bus, addr, v)?;
                }
                bits >>= 1;
                i += 1;
            }
            self.a[reg] = addr;
            return Ok(());
        }
        let mut addr = self.ea_addr::<B, LONG>(bus, mode, reg)?;
        // D0 to D7 in bits 0 to 7, A0 to A7 in bits 8 to 15
        let mut bits = mask & 0xFF;
        let mut i = 0;
        while bits != 0 {
            if bits & 1 != 0 {
                let v = self.d[i & 7];
                self.write_at::<B, S>(bus, addr, v)?;
                addr = addr.wrapping_add(step);
            }
            bits >>= 1;
            i += 1;
        }
        let mut bits = mask >> 8;
        let mut i = 0;
        while bits != 0 {
            if bits & 1 != 0 {
                let v = self.a[i & 7];
                self.write_at::<B, S>(bus, addr, v)?;
                addr = addr.wrapping_add(step);
            }
            bits >>= 1;
            i += 1;
        }
        Ok(())
    }

    /// MULU.W and MULS.W.
    #[inline(always)]
    fn f_mul<B: Bus>(&mut self, bus: &mut B, op: u32) -> F {
        let s = self.src::<B, WORD>(bus, (op >> 3) & 7, op & 7)?;
        let dn = ((op >> 9) & 7) as usize;
        let d = self.d[dn] & 0xFFFF;
        let r = if op & 0x100 != 0 {
            (i32::from(s as u16 as i16) * i32::from(d as u16 as i16)) as u32
        } else {
            s * d
        };
        self.d[dn] = r;
        self.nz::<LONG>(r);
        Ok(())
    }

    /// The shifts and rotates of a data register.
    #[inline(always)]
    fn f_shift<const S: u8>(&mut self, op: u32) {
        let kind = ((op >> 3) & 3) as u8;
        let left = op & 0x100 != 0;
        let c = (op >> 9) & 7;
        let count = if op & 0x20 != 0 {
            self.d[c as usize] & 63
        } else {
            (c.wrapping_sub(1) & 7) + 1
        };
        let r = (op & 7) as usize;
        let v = self.d[r];
        let res = match S {
            BYTE => self.shift_bits::<8>(kind, left, count, v),
            WORD => self.shift_bits::<16>(kind, left, count, v),
            _ => self.shift_bits::<32>(kind, left, count, v),
        };
        self.d[r] = (self.d[r] & !mask(S)) | res;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_conditions_are_the_general_codes() {
        let mut cpu = Cpu::new(crate::Model::M68020);
        for ccr in 0..32u16 {
            cpu.sr = 0x2700 | ccr;
            for cc in 0..16u32 {
                assert_eq!(
                    cpu.cond(cc),
                    cpu.condition(cc as u8),
                    "cc {cc} ccr {ccr:02X}"
                );
            }
        }
    }
}
