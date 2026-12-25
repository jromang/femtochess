//! Registers, the prefetch queue, bus cycles and exception processing.

use crate::bus::{Bus, FunctionCode, Size};
use crate::m68000::dispatch::{self, End};
use crate::m68000::opcodes::Op;
use crate::m68000::{BusCycles, Timing};

pub(crate) const SR_T: u16 = 0x8000;
pub(crate) const SR_S: u16 = 0x2000;
pub(crate) const SR_MASK: u16 = 0x0700;
/// The bits of SR that exist on the 68000: T, S, I2-I0, X, N, Z, V, C (UM 2.3).
pub(crate) const SR_IMPLEMENTED: u16 = 0xA71F;

/// The address bus is 24 bits wide (A23-A1 plus the data strobes).
pub(crate) const ADDR_MASK: u32 = 0x00FF_FFFF;

/// Why the CPU is or is not executing instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    Running,
    /// After STOP, until an interrupt above the mask, a trace or a reset.
    Stopped,
    /// After a double bus fault; only a reset restarts it (UM 6.3.9.1).
    Halted,
}

/// The instruction ends with an exception, which waits in `Cpu::fault`. It has no size, so that a result carries no
/// more than its value (rc-m68k 0.4.2 returned the exception itself).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fault;

/// A group 0 exception raised by a bus cycle, which ends the instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FaultKind {
    Bus {
        addr: u32,
        write: bool,
        fc: FunctionCode,
        instruction: bool,
    },
    Address {
        addr: u32,
        write: bool,
        fc: FunctionCode,
        instruction: bool,
    },
    /// A group 1 or 2 exception the instruction raised (privilege violation, TRAP, CHK, ...): its vector.
    Exception(u8),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu<T: Timing = BusCycles> {
    pub d: [u32; 8],
    /// A0-A6; A7 is `usp` or `ssp` depending on S.
    pub a: [u32; 7],
    pub usp: u32,
    pub ssp: u32,
    /// Address of the instruction whose opcode is `prefetch[0]`.
    pub pc: u32,
    /// Only the bits of `SR_IMPLEMENTED` are ever set.
    sr: u16,
    /// The two-word prefetch queue: the words at `pc` and `pc + 2`.
    pub(crate) prefetch: [u16; 2],
    pub(crate) run: RunState,
    /// IPL2-IPL0, sampled at instruction boundaries.
    pub(crate) ipl: u8,
    /// A level-7 request already taken (level 7 interrupts on each rising edge, UM 6.3.2).
    pub(crate) nmi_seen: bool,
    /// The opcode of the instruction being executed (the IR stacked by a group 0 frame).
    pub(crate) ir: u16,
    /// Processing a trace or an interrupt rather than an instruction (or a group 2 exception): the I/N bit of a group 0
    /// frame. (rc-m68k 0.4.2 kept the opposite, set at every instruction; this one is set only by the two exceptions.)
    pub(crate) in_exception: bool,
    /// Inside group 0 processing: another bus or address error halts the CPU.
    pub(crate) in_group0: bool,
    /// The bus or address error that halted the CPU (`Cpu::halt_reason`).
    pub(crate) halt_fault: Option<crate::m68000::exception::FaultInfo>,
    /// The last exception taken (`Cpu::take_exception`).
    pub(crate) last_exception: Option<crate::m68000::exception::ExceptionRecord>,
    /// The exception the last `Fault` stands for.
    pub(crate) fault: FaultKind,
    /// The PC a raised group 1/2 exception stacks, and its internal clocks before stacking (`Cpu::raise`).
    pub(crate) exception_pc: u32,
    pub(crate) exception_idle: u32,
    /// Clocks spent by the current `step` or `reset`.
    clocks: u32,
    /// Internal clocks not yet passed to `Bus::sync`.
    unsynced: u32,
    /// What the clocks cost; a zero-sized type for the one timing there is.
    timing: T,
}

impl Default for Cpu {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu {
    /// A 68000 whose clocks are those of every bus cycle ([`BusCycles`]).
    pub fn new() -> Self {
        Self::with_timing(BusCycles)
    }
}

impl<T: Timing> Cpu<T> {
    /// A 68000 whose clocks cost what `timing` says.
    pub fn with_timing(timing: T) -> Self {
        Self {
            d: [0; 8],
            a: [0; 7],
            usp: 0,
            ssp: 0,
            pc: 0,
            sr: SR_S | SR_MASK,
            prefetch: [0; 2],
            run: RunState::Running,
            ipl: 0,
            nmi_seen: false,
            ir: 0,
            in_exception: false,
            in_group0: false,
            last_exception: None,
            halt_fault: None,
            fault: FaultKind::Exception(0),
            exception_pc: 0,
            exception_idle: 0,
            clocks: 0,
            unsynced: 0,
            timing,
        }
    }

    #[inline(always)]
    pub fn sr(&self) -> u16 {
        self.sr
    }

    /// Sets SR; unimplemented bits read as zero, and A7 follows S.
    #[inline(always)]
    pub fn set_sr(&mut self, sr: u16) {
        self.sr = sr & SR_IMPLEMENTED;
    }

    /// Sets the condition codes (X N Z V C, at most `0x1F`) and keeps the system byte.
    #[inline(always)]
    pub(crate) fn set_ccr(&mut self, ccr: u16) {
        self.sr = (self.sr & 0xFF00) | ccr;
    }

    #[inline(always)]
    pub(crate) fn supervisor(&self) -> bool {
        self.sr & SR_S != 0
    }

    /// The active stack pointer.
    #[inline(always)]
    pub fn a7(&self) -> u32 {
        if self.supervisor() {
            self.ssp
        } else {
            self.usp
        }
    }

    #[inline(always)]
    pub(crate) fn set_a7(&mut self, v: u32) {
        if self.supervisor() {
            self.ssp = v;
        } else {
            self.usp = v;
        }
    }

    /// Address register `n` (0-7, 7 = the active stack pointer).
    #[inline(always)]
    pub(crate) fn an(&self, n: usize) -> u32 {
        if n == 7 { self.a7() } else { self.a[n] }
    }

    #[inline(always)]
    pub(crate) fn set_an(&mut self, n: usize, v: u32) {
        if n == 7 {
            self.set_a7(v);
        } else {
            self.a[n] = v;
        }
    }

    pub fn prefetch(&self) -> [u16; 2] {
        self.prefetch
    }

    pub fn set_prefetch(&mut self, q: [u16; 2]) {
        self.prefetch = q;
    }

    /// Native execution sampled level zero at an instruction boundary.
    pub fn clear_nmi_latch(&mut self) {
        self.nmi_seen = false;
    }

    pub fn run_state(&self) -> RunState {
        self.run
    }

    /// Drives IPL2-IPL0 (0 = no request, 7 = non-maskable). The level is sampled once per `step`, before the
    /// instruction's first fetch (UM 6.3.2: interrupts are recognised between instructions): the value set last
    /// before the call decides, and a level raised and withdrawn again between two calls is never seen.
    #[inline]
    pub fn set_ipl(&mut self, level: u8) {
        self.ipl = level & 7;
    }

    /// FC2-FC0 of a data access: 5 in supervisor mode, 1 in user mode (S is SR bit 13).
    #[inline(always)]
    pub(crate) fn data_fc(&self) -> FunctionCode {
        FunctionCode(((self.sr >> 11) & 4) as u8 | 1)
    }

    /// FC2-FC0 of a program access: 6 in supervisor mode, 2 in user mode.
    #[inline(always)]
    pub(crate) fn program_fc(&self) -> FunctionCode {
        FunctionCode(((self.sr >> 11) & 4) as u8 | 2)
    }

    /// `n` internal clocks with no bus cycle.
    #[inline(always)]
    pub(crate) fn idle(&mut self, n: u32) {
        let n = self.timing.idle(n);
        self.clocks += n;
        self.unsynced += n;
    }

    #[inline(always)]
    pub(crate) fn flush_sync<B: Bus>(&mut self, bus: &mut B) {
        if self.unsynced != 0 {
            bus.sync(self.unsynced);
            self.unsynced = 0;
        }
    }

    /// Raises `kind`: the instruction ends and `step` processes it.
    #[inline(always)]
    pub(crate) fn fail(&mut self, kind: FaultKind) -> Fault {
        self.fault = kind;
        Fault
    }

    /// One read cycle (4 clocks). A word at an odd address is an address error, raised before the cycle.
    #[inline(always)]
    pub(crate) fn bus_read<B: Bus>(
        &mut self,
        bus: &mut B,
        addr: u32,
        size: Size,
        fc: FunctionCode,
        instruction: bool,
    ) -> Result<u32, Fault> {
        if size == Size::Word && addr & 1 != 0 {
            return Err(self.fail(FaultKind::Address {
                addr,
                write: false,
                fc,
                instruction,
            }));
        }
        self.flush_sync(bus);
        self.clocks += self.timing.read(size, instruction);
        let access = if instruction && size == Size::Word {
            bus.fetch_word(addr & ADDR_MASK, fc)
        } else {
            bus.read(addr & ADDR_MASK, size, fc)
        };
        match access {
            Ok(v) => Ok(v),
            Err(_) => Err(self.fail(FaultKind::Bus {
                addr,
                write: false,
                fc,
                instruction,
            })),
        }
    }

    /// One write cycle (4 clocks).
    #[inline(always)]
    pub(crate) fn bus_write<B: Bus>(
        &mut self,
        bus: &mut B,
        addr: u32,
        size: Size,
        value: u32,
        fc: FunctionCode,
    ) -> Result<(), Fault> {
        if size == Size::Word && addr & 1 != 0 {
            return Err(self.fail(FaultKind::Address {
                addr,
                write: true,
                fc,
                instruction: false,
            }));
        }
        self.flush_sync(bus);
        self.clocks += self.timing.write(size);
        match bus.write(addr & ADDR_MASK, size, value, fc) {
            Ok(()) => Ok(()),
            Err(_) => Err(self.fail(FaultKind::Bus {
                addr,
                write: true,
                fc,
                instruction: false,
            })),
        }
    }

    /// A word of the program at `addr` (a prefetch).
    #[inline(always)]
    pub(crate) fn fetch<B: Bus>(&mut self, bus: &mut B, addr: u32) -> Result<u16, Fault> {
        let fc = self.program_fc();
        Ok(self.bus_read(bus, addr, Size::Word, fc, true)? as u16)
    }

    /// The reset exception (UM 6.3.1): S set, T cleared, mask 7; the SSP from vector long 0 and the PC from long 1,
    /// both in supervisor program space; nothing is stacked. Then the prefetch queue is filled from the new PC.
    /// UM Table 8-14: 40 clocks, 6 reads. UM 6.3.1 does not specify the condition codes; they are kept.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        self.unsynced = 0;
        self.run = RunState::Running;
        self.halt_fault = None;
        self.sr = (self.sr & 0x001F) | SR_S | SR_MASK;
        if let Err(fault) = self.reset_reads(bus) {
            // A fault while reading the reset vectors cannot be processed: the CPU halts (UM 6.3.9.1).
            self.halt(fault);
        }
        self.flush_sync(bus);
        self.clocks
    }

    fn reset_reads<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let fc = FunctionCode::SUPERVISOR_PROGRAM;
        self.idle(16);
        let hi = self.bus_read(bus, 0, Size::Word, fc, true)?;
        let lo = self.bus_read(bus, 2, Size::Word, fc, true)?;
        self.ssp = hi << 16 | lo;
        let hi = self.bus_read(bus, 4, Size::Word, fc, true)?;
        let lo = self.bus_read(bus, 6, Size::Word, fc, true)?;
        self.pc = hi << 16 | lo;
        self.fill_prefetch(bus)
    }

    /// Executes one instruction (or, when stopped or halted, lets 4 clocks pass). Returns the clocks it took.
    #[inline]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.run == RunState::Running && self.ipl == 0 && self.sr & SR_T == 0 {
            // No interrupt is requested (`interrupt_due` at level 0 only forgets a level 7) and no trace follows. The
            // handler sets the clocks to 0.
            self.nmi_seen = false;
            self.instruction(bus);
        } else {
            self.clocks = 0;
            self.step_otherwise(bus);
            self.flush_sync(bus);
        }
        self.clocks
    }

    /// What every handler does first: no clocks yet in this `step`, and none waiting for `Bus::sync` (always so between
    /// instructions: each `step` and `reset` ends with `flush_sync`). Written here, both are known to the handler
    /// when it is compiled: it adds its clocks up as one number and calls `Bus::sync` only where an interval precedes.
    #[inline(always)]
    pub(crate) fn begin(&mut self) {
        self.clocks = 0;
        self.unsynced = 0;
    }

    /// No internal clocks wait for `Bus::sync`.
    #[inline(always)]
    pub(crate) fn synced(&self) -> bool {
        self.unsynced == 0
    }

    /// The instruction at the head of the queue, with its group 0 exception if it raises one, then `flush_sync`.
    #[inline(always)]
    fn instruction<B: Bus>(&mut self, bus: &mut B) {
        let opcode = self.prefetch[0];
        self.ir = opcode;
        let end = dispatch::execute(self, bus, opcode);
        if end != End::Done {
            if end == End::Fault {
                self.group0(bus, Fault);
            }
            self.flush_sync(bus);
        }
    }

    /// `step` when the CPU is stopped or halted, an interrupt is requested or the instruction is traced.
    #[inline(never)]
    fn step_otherwise<B: Bus>(&mut self, bus: &mut B) {
        match self.run {
            RunState::Halted => self.idle(4),
            RunState::Stopped => match self.interrupt_due() {
                Some(level) => self.interrupt(bus, level),
                None => self.idle(4),
            },
            RunState::Running => match self.interrupt_due() {
                Some(level) => self.interrupt(bus, level),
                None => {
                    if self.sr & SR_T != 0 {
                        let opcode = self.prefetch[0];
                        self.ir = opcode;
                        match dispatch::execute(self, bus, opcode) {
                            End::Fault => self.group0(bus, Fault),
                            End::Done | End::Unsynced => {
                                self.run = RunState::Running;
                                self.trace(bus);
                            }
                        }
                    } else {
                        self.instruction(bus);
                    }
                }
            },
        }
    }

    /// Executes `opcode`, whose operation is `op`; `class` is the class (`opcodes::class`) its handler is built for.
    #[inline(always)]
    pub(crate) fn execute<B: Bus>(
        &mut self,
        bus: &mut B,
        opcode: u16,
        op: Op,
        class: u8,
    ) -> Result<(), Fault> {
        match op {
            Op::Nop => self.prefetch_next(bus),
            Op::Move(sz) => self.op_move(bus, opcode, sz, class),
            Op::Movea(sz) => self.op_movea(bus, opcode, sz, class),
            Op::Moveq => self.op_moveq(bus, opcode),
            Op::Lea => self.op_lea(bus, opcode, class),
            Op::Pea => self.op_pea(bus, opcode),
            Op::Clr(sz) => self.op_clr(bus, opcode, sz, class),
            Op::Tst(sz) => self.op_tst(bus, opcode, sz, class),
            Op::Exg => self.op_exg(bus, opcode),
            Op::Swap => self.op_swap(bus, opcode),
            Op::Ext(sz) => self.op_ext(bus, opcode, sz),
            Op::Arith(alu, sz) => self.op_arith(bus, opcode, alu, sz, class),
            Op::ArithMem(alu, sz) => self.op_arith_mem(bus, opcode, alu, sz, class),
            Op::ArithA(alu, sz) => self.op_arith_a(bus, opcode, alu, sz, class),
            Op::ArithX(alu, sz) => self.op_arith_x(bus, opcode, alu, sz),
            Op::ArithI(alu, sz) => self.op_arith_i(bus, opcode, alu, sz, class),
            Op::ArithQ(alu, sz) => self.op_arith_q(bus, opcode, alu, sz, class),
            Op::Cmp(sz) => self.op_cmp(bus, opcode, sz, class),
            Op::Cmpa(sz) => self.op_cmpa(bus, opcode, sz, class),
            Op::Cmpm(sz) => self.op_cmpm(bus, opcode, sz),
            Op::Cmpi(sz) => self.op_cmpi(bus, opcode, sz, class),
            Op::Neg(sz) => self.op_neg(bus, opcode, sz, false, class),
            Op::Negx(sz) => self.op_neg(bus, opcode, sz, true, class),
            Op::Logic(logic, sz) => self.op_logic(bus, opcode, logic, sz, class),
            Op::LogicMem(logic, sz) => self.op_logic_mem(bus, opcode, logic, sz, class),
            Op::LogicI(logic, sz) => self.op_logic_i(bus, opcode, logic, sz, class),
            Op::Not(sz) => self.op_not(bus, opcode, sz, class),
            Op::Shift(kind, sz) => self.op_shift(bus, opcode, kind, sz),
            Op::ShiftMem(kind) => self.op_shift_mem(bus, opcode, kind),
            Op::Bcc => self.op_bcc(bus, opcode, class),
            Op::Dbcc => self.op_dbcc(bus, opcode, class),
            Op::Scc => self.op_scc(bus, opcode, class),
            Op::Jmp => self.op_jmp(bus, opcode),
            Op::Jsr => self.op_jsr(bus, opcode),
            Op::Rts => self.op_rts(bus),
            Op::Rtr => self.op_rtr(bus),
            Op::Rte => self.op_rte(bus),
            Op::Link => self.op_link(bus, opcode),
            Op::Unlk => self.op_unlk(bus, opcode),
            Op::LogicSr(logic, to_sr) => self.op_logic_sr(bus, logic, to_sr),
            Op::MoveToSr(to_sr) => self.op_move_to_sr(bus, opcode, to_sr),
            Op::MoveFromSr => self.op_move_from_sr(bus, opcode),
            Op::MoveUsp => self.op_move_usp(bus, opcode),
            Op::Reset => self.op_reset(bus),
            Op::MovemToMem(sz) => self.op_movem_to_mem(bus, opcode, sz),
            Op::MovemToReg(sz) => self.op_movem_to_reg(bus, opcode, sz),
            Op::Movep => self.op_movep(bus, opcode),
            Op::Bit(is_static) => self.op_bit(bus, opcode, is_static, class),
            Op::Tas => self.op_tas(bus, opcode),
            Op::Mul(signed) => self.op_mul(bus, opcode, signed, class),
            Op::Div(signed) => self.op_div(bus, opcode, signed, class),
            Op::Bcd(add) => self.op_bcd(bus, opcode, add),
            Op::Nbcd => self.op_nbcd(bus, opcode),
            Op::Chk => self.op_chk(bus, opcode),
            Op::Trap => self.op_trap(opcode),
            Op::Trapv => self.op_trapv(bus),
            Op::Stop => self.op_stop(bus),
            Op::Illegal => {
                let vector = match opcode >> 12 {
                    0xA => crate::m68000::exception::VECTOR_LINE_A,
                    0xF => crate::m68000::exception::VECTOR_LINE_F,
                    _ => crate::m68000::exception::VECTOR_ILLEGAL,
                };
                Err(self.raise(vector, self.pc, 4))
            }
        }
    }

    /// The fetch that ends an instruction: the queue moves up one word and the word after it is read.
    #[inline(always)]
    pub(crate) fn prefetch_next<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let pc = self.pc.wrapping_add(2);
        self.pc = pc;
        self.prefetch[0] = self.prefetch[1];
        self.prefetch[1] = self.fetch(bus, pc.wrapping_add(2))?;
        Ok(())
    }

    /// Takes the extension word at the head of the queue and refills it.
    #[inline(always)]
    pub(crate) fn extension<B: Bus>(&mut self, bus: &mut B) -> Result<u16, Fault> {
        let word = self.prefetch[1];
        let pc = self.pc.wrapping_add(2);
        self.pc = pc;
        self.prefetch[1] = self.fetch(bus, pc.wrapping_add(2))?;
        Ok(word)
    }

    /// The fetch that ends an instruction, then `n` internal clocks: an operation on registers reads the next word
    /// first and finishes its arithmetic after it (SingleStepTests).
    #[inline(always)]
    pub(crate) fn prefetch_then_idle<B: Bus>(&mut self, bus: &mut B, n: u32) -> Result<(), Fault> {
        self.prefetch_next(bus)?;
        self.idle(n);
        Ok(())
    }

    /// Like `extension`, with `internal` clocks between taking the word and reading the next one.
    #[inline(always)]
    pub(crate) fn extension_after<B: Bus>(
        &mut self,
        bus: &mut B,
        internal: u32,
    ) -> Result<u16, Fault> {
        let word = self.prefetch[1];
        let pc = self.pc.wrapping_add(2);
        self.pc = pc;
        self.idle(internal);
        self.prefetch[1] = self.fetch(bus, pc.wrapping_add(2))?;
        Ok(word)
    }

    /// Reloads both prefetch words from `pc` (after a jump or an exception).
    #[inline(always)]
    pub(crate) fn fill_prefetch<B: Bus>(&mut self, bus: &mut B) -> Result<(), Fault> {
        let pc = self.pc;
        self.prefetch[0] = self.fetch(bus, pc)?;
        self.prefetch[1] = self.fetch(bus, pc.wrapping_add(2))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BusFault, IackResponse};
    use std::vec;
    use std::vec::Vec;

    /// 16 MB of flat RAM recording every bus cycle.
    struct Ram {
        mem: Vec<u8>,
        cycles: Vec<(bool, u32, Size, FunctionCode)>,
    }

    impl Bus for Ram {
        fn read(&mut self, addr: u32, size: Size, fc: FunctionCode) -> Result<u32, BusFault> {
            self.cycles.push((false, addr, size, fc));
            let a = addr as usize;
            Ok(match size {
                Size::Byte => u32::from(self.mem[a]),
                Size::Word => u32::from(u16::from_be_bytes([self.mem[a], self.mem[a + 1]])),
                Size::Long => unreachable!("the 68000 has a 16-bit bus"),
            })
        }
        fn write(
            &mut self,
            addr: u32,
            size: Size,
            value: u32,
            fc: FunctionCode,
        ) -> Result<(), BusFault> {
            self.cycles.push((true, addr, size, fc));
            let a = addr as usize;
            match size {
                Size::Byte => self.mem[a] = value as u8,
                Size::Word => self.mem[a..a + 2].copy_from_slice(&(value as u16).to_be_bytes()),
                Size::Long => unreachable!("the 68000 has a 16-bit bus"),
            }
            Ok(())
        }
        fn iack(&mut self, _level: u8) -> IackResponse {
            IackResponse::Autovector
        }
    }

    #[test]
    fn reset_loads_ssp_and_pc_from_vectors_in_supervisor_mode() {
        let mut mem = vec![0u8; 1 << 24];
        mem[0..4].copy_from_slice(&0x0000_0400u32.to_be_bytes());
        mem[4..8].copy_from_slice(&0x00FC_0030u32.to_be_bytes());
        let mut bus = Ram {
            mem,
            cycles: Vec::new(),
        };
        let mut cpu = Cpu::new();
        let clocks = cpu.reset(&mut bus);
        assert_eq!(cpu.a7(), 0x400);
        assert_eq!(cpu.pc, 0xFC0030);
        assert_eq!(cpu.sr() & 0xA700, 0x2700, "S set, T clear, mask 7");
        assert_eq!(clocks, 40, "UM Table 8-14: RESET 40(6/0)");
        let vector_reads: Vec<_> = bus.cycles.iter().take(4).collect();
        assert!(
            vector_reads
                .iter()
                .all(|c| !c.0 && c.2 == Size::Word && c.3 == FunctionCode::SUPERVISOR_PROGRAM)
        );
        assert_eq!(
            vector_reads.iter().map(|c| c.1).collect::<Vec<_>>(),
            [0, 2, 4, 6]
        );
    }
}
