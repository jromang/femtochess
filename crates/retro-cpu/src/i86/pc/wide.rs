//! 386 integer instructions for DOS. All transfers go through the checked RAM
//! window, including instruction fetches and effective addresses built with SIB.
use super::super::{
    AUX, BP, CARRY, DI, DIRECTION, INTERRUPT, OVERFLOW, PARITY, PARITY_TABLE, SI, SIGN, TRAP, ZERO,
};
use super::{
    AX, Arc, BIOS, BX, Bus, CS, CX, DS, DX, ES, File, Halt, LOAD, PSP, Pc, SP, SS, TICK, addr, ems,
};
mod alu;
mod exec;
mod extended;
mod float;
#[cfg(feature = "i386-jit")]
mod jit;
#[cfg(feature = "i386-jit")]
pub use jit::{HotPage, recording_profile};
mod launch;
mod le;
mod real;
pub use real::DosDate;
mod resident;
mod snapshot;
#[cfg(test)]
mod tests;
mod virtua;
mod x32;
const FS: usize = 4;
const GS: usize = 5;
#[cfg(feature = "i386-jit")]
const DATA_SEGMENTS: [usize; 5] = [ES, SS, DS, FS, GS];
const STEP_TICKS: u64 = 8;
const VIDEO: u8 = 0x10;
const SET_CURSOR: u8 = 0x02;
const WRITE_CHARACTER: u8 = 0x09;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    Byte,
    Word,
    Long,
}

use Size::{Byte, Long, Word};
impl Size {
    fn bytes(self) -> u32 {
        match self {
            Byte => 1,
            Word => 2,
            Long => 4,
        }
    }
    fn mask(self) -> u32 {
        match self {
            Byte => 255,
            Word => 65535,
            Long => u32::MAX,
        }
    }
    fn sign(self) -> u32 {
        1 << (self.bytes() * 8 - 1)
    }
    fn signed(self, x: u32) -> i32 {
        match self {
            Byte => i32::from(x as i8),
            Word => i32::from(x as i16),
            Long => x as i32,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Operand {
    Reg(usize),
    Mem(u32),
}
use Operand::{Mem, Reg};
#[derive(Clone, Copy, Debug)]
struct ModRm {
    reg: usize,
    rm: Operand,
}
/// The interpreter evaluates this expression with the current register file.
/// The JIT needs the same expression with the registers still symbolic.
struct Address {
    base: Option<usize>,
    index: Option<usize>,
    scale: u8,
    displacement: u32,
    segment: usize,
}
const MAX_INSTRUCTION: usize = 15;

// Most instructions start with an opcode. Keep the loop that handles
// overrides off that path, using the same classification for later bytes.
#[derive(Clone, Copy)]
enum Lead {
    Opcode,
    Data,
    Address,
    Segment(u8),
    Repeat,
    Lock,
}

const LEAD: [Lead; 256] = {
    let mut table = [Lead::Opcode; 256];
    let mut i = 0;
    while i < table.len() {
        table[i] = match i {
            0x66 => Lead::Data,
            0x67 => Lead::Address,
            0x64 => Lead::Segment(FS as u8),
            0x65 => Lead::Segment(GS as u8),
            0xf2 | 0xf3 => Lead::Repeat,
            0xf0 => Lead::Lock,
            _ => match super::super::exec::segment_prefix(i as u8) {
                Some(s) => Lead::Segment(s),
                None => Lead::Opcode,
            },
        };
        i += 1;
    }
    table
};

#[derive(Clone, Copy, Debug)]
struct Prefix {
    code_base: u32,
    ip_mask: u32,
    data: Size,
    address: Size,
    segment: Option<usize>,
    repeat: Option<u8>,
}
impl Prefix {
    fn new(code_base: u32, width: Size) -> Self {
        Self {
            code_base,
            ip_mask: width.mask(),
            data: width,
            address: width,
            segment: None,
            repeat: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Activity {
    Running,
    WaitingForInterrupt,
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Wide {
    pub date: DosDate,
    activity: Activity,
    pc: Pc,
    psp: u16,
    r: [u32; 8],
    seg: [u16; 6],
    ip: u32,
    flags: u16,
    cr0: u32,
    mode: Mode,
    video: le::Adapter,
    mouse: Mouse,
    mouse_driver: real::MouseDriver,
    // The BIOS programs timer 0 for alternating low and high byte reads.
    timer_high: Option<u8>,
    callback: Option<le::Callback>,
    scratch: Option<Scratch>,
    #[serde(skip)]
    p: Prefix,
    #[serde(skip)]
    start: u32,
    #[cfg(feature = "i386-jit")]
    #[serde(skip)]
    jit: jit::Shared,
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
enum Mode {
    Real(real::Arena),
    Resident,
    Flat(Box<le::Extender>),
}
impl Wide {
    /// Keep a test reference on the interpreter even after installing the RV32 simulator.
    #[cfg(feature = "jit-check")]
    fn interpret_only(&mut self) {
        self.jit = jit::Shared::disabled();
    }

    pub fn load(files: Arc<[File]>) -> Result<Self, Halt> {
        Self::start(files, Mode::Real(real::Arena::Private))
    }
    /// Report a CGA adapter to programs whose installed graphics files are CGA-only.
    pub fn select_cga(&mut self) {
        self.pc.ega_switches = None;
    }
    pub fn load_resident(files: Arc<[File]>) -> Result<Self, Halt> {
        Self::start(files, Mode::Resident)
    }
    pub fn load_x32(files: Arc<[File]>) -> Result<Self, Halt> {
        Self::start(files, Mode::Flat(Box::new(le::Extender::x32())))
    }
    pub fn load_le(files: Arc<[File]>) -> Result<Self, Halt> {
        Self::start(files, Mode::Flat(Box::default()))
    }
    fn start(files: Arc<[File]>, mode: Mode) -> Result<Self, Halt> {
        let exe = &files.first().ok_or(Halt::Crashed)?.data;
        let exe = le::stub(exe)?;
        let pc = Pc::load(exe, files.clone())?;
        let max = super::word(exe, 12)?;
        let paragraphs = exe.len().div_ceil(16) - usize::from(super::word(exe, 8)?);
        let size = (paragraphs + 16 + usize::from(max)).min(usize::from(super::TOP - PSP)) as u16;
        Self::loaded(files, mode, pc, size)
    }

    fn loaded(files: Arc<[File]>, mode: Mode, mut pc: Pc, size: u16) -> Result<Self, Halt> {
        let [es, cs, ss, ds] = pc.cpu.sregs;
        let ip = u32::from(pc.cpu.ip);
        let r = pc.cpu.regs.map(u32::from);
        pc.blocks.0.insert(PSP, size);
        pc.mem.write_word(addr(PSP, 2), PSP + size);
        pc.mem.grow(0x10_0000)?;
        pc.mem.write(0x489, 1);
        pc.mem.write(0x484, 24);
        pc.mem.write(0x485, 16);
        pc.mem.write(0x410, 0x21);
        let env = format!(
            "PATH=C:\\\0CONFIG=DOS\0COMSPEC=C:\\COMMAND.COM\0\0\x01\0C:\\{}\0",
            files[0].name
        );
        let at = usize::from(PSP - 16) * 16;
        // The paragraph immediately below the PSP holds its DOS allocation header.
        pc.mem.ram[at..usize::from(PSP - 1) * 16]
            .get_mut(..env.len())
            .ok_or(Halt::Refused)?
            .copy_from_slice(env.as_bytes());
        pc.enable_ega();
        let mut out = Self {
            date: DosDate::default(),
            pc,
            psp: PSP,
            r,
            seg: [es, cs, ss, ds, 0, 0],
            ip,
            flags: INTERRUPT | 2,
            cr0: 0x10,
            mode,
            video: le::Adapter::default(),
            mouse: Mouse::default(),
            mouse_driver: real::MouseDriver::Installed,
            timer_high: None,
            activity: Activity::Running,
            callback: None,
            p: Prefix::new(addr(cs, 0), Word),
            start: ip,
            scratch: None,
            #[cfg(feature = "i386-jit")]
            jit: jit::Shared::default(),
        };
        if let Mode::Flat(ext) = &out.mode {
            if ext.is_virtua() {
                out.resume_virtua(&files)?;
            } else if ext.is_x32() {
                out.map_x32(&files[0].data)?;
            } else {
                out.map_le(&files[0].data)?;
            }
        }
        Ok(out)
    }
    pub fn command_tail(&mut self, bytes: &[u8]) -> Result<(), Halt> {
        self.pc.command_tail(bytes)
    }
    pub fn ram(&self) -> &[u8] {
        self.pc.ram()
    }
    pub fn compact(&mut self) {
        self.pc.compact();
    }
    pub fn cycles(&self) -> u64 {
        self.pc.cycles()
    }
    #[cfg(feature = "board-bench")]
    pub fn source_index(&self) -> u32 {
        self.r[SI]
    }

    pub fn stack_pointer(&self) -> u16 {
        self.r[SP] as u16
    }
    pub fn text(&mut self, keys: &[u8]) {
        self.pc.type_keys(keys);
    }
    pub fn input_pending(&self) -> bool {
        !self.pc.keys.is_empty()
    }
    /// Cancel an unconsumed search command before the next game-loop poll.
    pub fn cancel_key(&mut self, scan: u8, ascii: u8) {
        if self.pc.keys.front() == Some(&u16::from_le_bytes([ascii, scan])) {
            self.pc.keys.pop_front();
        }
    }
    fn width(&self) -> Size {
        match self.mode {
            Mode::Real(_) | Mode::Resident => Word,
            Mode::Flat(_) => Long,
        }
    }
    #[inline(always)]
    fn real_address(&self, s: usize, n: u32) -> u32 {
        (u32::from(self.seg[s]) * 16).wrapping_add(n)
    }
    fn linear(&self, s: usize, n: u32) -> u32 {
        match &self.mode {
            Mode::Real(_) | Mode::Resident => self.real_address(s, n),
            Mode::Flat(ext) if ext.is_x32() => ext.linear(self.seg[s], n),
            Mode::Flat(ext) => ext.base(self.seg[s]).wrapping_add(n),
        }
    }
    // Keep the full segment calculation out of each operand fetch.
    // Only high instruction offsets can cross the X-32 address split.
    #[inline(never)]
    fn code(&self) -> u32 {
        self.linear(CS, self.ip)
    }
    fn reg(&self, i: usize, size: Size) -> u32 {
        if size == Byte && i >= 4 {
            self.r[i - 4] >> 8 & 255
        } else {
            self.r[i] & size.mask()
        }
    }
    fn set(&mut self, i: usize, size: Size, x: u32) {
        if size == Byte && i >= 4 {
            self.r[i - 4] = (self.r[i - 4] & !0xff00) | ((x & 255) << 8);
        } else {
            self.r[i] = (self.r[i] & !size.mask()) | (x & size.mask());
        }
    }
    fn read(&self, at: u32, size: Size) -> Result<u32, Halt> {
        let b = self.pc.mem.ram.get(at as usize..).ok_or(Halt::Crashed)?;
        match size {
            Byte => b.first().copied().map(u32::from),
            Word => b
                .first_chunk()
                .copied()
                .map(u16::from_le_bytes)
                .map(u32::from),
            Long => b.first_chunk().copied().map(u32::from_le_bytes),
        }
        .ok_or(Halt::Crashed)
    }
    fn write(&mut self, at: u32, size: Size, x: u32) -> Result<(), Halt> {
        #[cfg(feature = "i386-jit")]
        self.pc.mem.marks.store(at);
        // Fixed-size stores avoid a call to memcpy for a single operand
        // while checking the whole range before changing its first byte.
        let b = self
            .pc
            .mem
            .ram
            .get_mut(at as usize..)
            .ok_or(Halt::Crashed)?;
        match size {
            Byte => *b.first_mut().ok_or(Halt::Crashed)? = x as u8,
            Word => *b.first_chunk_mut().ok_or(Halt::Crashed)? = (x as u16).to_le_bytes(),
            Long => *b.first_chunk_mut().ok_or(Halt::Crashed)? = x.to_le_bytes(),
        }
        self.pc.mem.written(at as usize, size.bytes() as usize);
        Ok(())
    }
    fn fetch(&mut self, size: Size) -> Result<u32, Halt> {
        // A far transfer changes CS only after consuming its operands.
        // X-32 negative offsets can switch bases within an instruction.
        let at = if self.ip < x32::NEGATIVE {
            self.p.code_base.wrapping_add(self.ip)
        } else {
            self.code()
        };
        let x = self.read(at, size)?;
        self.ip = self.ip.wrapping_add(size.bytes()) & self.p.ip_mask;
        Ok(x)
    }
    fn byte(&mut self) -> Result<u8, Halt> {
        Ok(self.fetch(Byte)? as u8)
    }
    fn get(&self, op: Operand, size: Size) -> Result<u32, Halt> {
        match op {
            Reg(i) => Ok(self.reg(i, size)),
            Mem(a) => self.read(a, size),
        }
    }
    fn put(&mut self, op: Operand, size: Size, x: u32) -> Result<(), Halt> {
        match op {
            Reg(i) => {
                self.set(i, size, x);
                Ok(())
            }
            Mem(a) => self.write(a, size, x),
        }
    }
    fn push(&mut self, x: u32, size: Size) -> Result<(), Halt> {
        self.set(SP, self.width(), self.r[SP].wrapping_sub(size.bytes()));
        self.write(self.linear(SS, self.reg(SP, self.width())), size, x)
    }
    fn pop(&mut self, size: Size) -> Result<u32, Halt> {
        let x = self.read(self.linear(SS, self.reg(SP, self.width())), size)?;
        self.set(SP, self.width(), self.r[SP].wrapping_add(size.bytes()));
        Ok(x)
    }
    // Both consumers use the fields immediately. Keep the symbolic
    // address in registers instead of returning it through the RV32 stack.
    #[inline(always)]
    fn address(&mut self, m: u8) -> Result<Address, Halt> {
        let rm = usize::from(m & 7);
        let mode = m >> 6;
        let mut segment = DS;
        let a = self.p.address;
        let mut scale = 0;
        let (base, index) = if a == Word {
            if matches!(rm, 2 | 3) || rm == 6 && mode != 0 {
                segment = SS;
            }
            match rm {
                0 => (Some(BX), Some(SI)),
                1 => (Some(BX), Some(DI)),
                2 => (Some(BP), Some(SI)),
                3 => (Some(BP), Some(DI)),
                4 => (Some(SI), None),
                5 => (Some(DI), None),
                6 if mode == 0 => (None, None),
                6 => (Some(BP), None),
                _ => (Some(BX), None),
            }
        } else {
            let mut base = rm;
            let mut index = None;
            if rm == 4 {
                let sib = self.byte()?;
                base = usize::from(sib & 7);
                let ix = usize::from(sib >> 3 & 7);
                if ix != SP {
                    index = Some(ix);
                    scale = sib >> 6;
                }
            }
            let value = if base == BP && mode == 0 {
                None
            } else {
                if matches!(base, SP | BP) {
                    segment = SS;
                }
                Some(base)
            };
            (value, index)
        };
        let displacement = match mode {
            0 if base.is_none() => self.fetch(a)?,
            1 => self.byte()? as i8 as u32,
            2 => self.fetch(a)?,
            _ => 0,
        };
        Ok(Address {
            base,
            index,
            scale,
            displacement,
            segment: self.p.segment.unwrap_or(segment),
        })
    }
    #[inline(always)]
    fn offset(&self, addr: &Address) -> u32 {
        addr.base
            .map_or(0, |i| self.r[i])
            .wrapping_add(addr.index.map_or(0, |i| self.r[i] << addr.scale))
            .wrapping_add(addr.displacement)
            & self.p.address.mask()
    }
    fn effective(&mut self, m: u8, lea: bool) -> Result<u32, Halt> {
        let addr = self.address(m)?;
        let off = self.offset(&addr);
        Ok(if lea {
            off
        } else {
            self.linear(addr.segment, off)
        })
    }
    #[inline(always)]
    fn decode(&mut self) -> Result<ModRm, Halt> {
        let m = self.byte()?;
        self.operands::<false>(m)
    }
    // The warm loop has already excluded prefixes and flat code. Keep
    // its constant address size visible to the symbolic decoder so RV32
    // can drop the scaled index and selector paths.
    #[inline(always)]
    fn operands<const WARM: bool>(&mut self, m: u8) -> Result<ModRm, Halt> {
        Ok(ModRm {
            reg: usize::from(m >> 3 & 7),
            rm: if m >= 192 {
                Reg(usize::from(m & 7))
            } else if WARM {
                let addr = self.address(m)?;
                Mem(self.real_address(addr.segment, self.offset(&addr)))
            } else {
                Mem(self.effective(m, false)?)
            },
        })
    }
    fn branch(&mut self, disp: u32) {
        self.ip = self.ip.wrapping_add(disp) & self.width().mask();
    }
    #[inline(always)]
    fn prefixes(&mut self, code_base: u32) -> Result<u8, Halt> {
        self.start = self.ip;
        let width = self.width();
        self.p = Prefix::new(code_base, width);
        let op = self.byte()?;
        if matches!(LEAD[usize::from(op)], Lead::Opcode) {
            return Ok(op);
        }
        self.prefixed(op, width)
    }

    #[inline(never)]
    fn prefixed(&mut self, mut op: u8, width: Size) -> Result<u8, Halt> {
        let other = if width == Word { Long } else { Word };
        let mut remaining = MAX_INSTRUCTION;
        loop {
            match LEAD[usize::from(op)] {
                Lead::Opcode => return Ok(op),
                Lead::Data => self.p.data = other,
                Lead::Address => self.p.address = other,
                Lead::Segment(s) => self.p.segment = Some(usize::from(s)),
                Lead::Repeat => self.p.repeat = Some(op),
                Lead::Lock => {}
            }
            remaining -= 1;
            if remaining == 0 {
                return Err(Halt::Crashed);
            }
            op = self.byte()?;
        }
    }
}

impl Wide {
    fn interrupt(&mut self, vector: u8) -> Result<(), Halt> {
        self.activity = Activity::Running;
        if let Mode::Flat(_) = self.mode {
            return self.protected(vector);
        }
        let at = u32::from(vector) * 4;
        self.push(u32::from(self.flags), Word)?;
        self.push(u32::from(self.seg[CS]), Word)?;
        self.push(self.ip, Word)?;
        self.flags &= !(INTERRUPT | TRAP);
        self.ip = self.read(at, Word)?;
        self.seg[CS] = self.read(at + 2, Word)? as u16;
        Ok(())
    }
    fn service(&mut self) -> Result<(), Halt> {
        if self.ip == le::VBE_WINDOW && self.has_vbe() {
            return self.call_window();
        }
        if self.ip == real::TIMER_RETURN {
            let ax = self.pop(Word)?;
            self.set(AX, Word, ax);
            self.seg[DS] = self.pop(Word)? as u16;
            return self.return_from_bios();
        }
        // Cursor positioning and character output have no side effects
        // in the headless video BIOS. The interrupt's stack stores have
        // already invalidated any translated bytes they touched.
        if self.ip == u32::from(VIDEO) && self.video_service()? {
            return self.return_from_bios();
        }
        let pc = &mut self.pc;
        let c = &mut pc.cpu;
        c.ip = self.ip as u16;
        c.sregs.copy_from_slice(&self.seg[..4]);
        c.regs = self.r.map(|v| v as u16);
        let at = addr(c.sregs[SS], c.regs[SP].wrapping_add(4));
        let f = pc.mem.read_word(at);
        let ah = (self.r[AX] >> 8) as u8;
        match (c.ip, ah) {
            (1 | 8 | 0x0a..=0x0f, _) => {} // Debug trap or unclaimed master PIC interrupt.
            (0x25, _) if matches!(self.mode, Mode::Resident) => return self.absolute_read(f),
            (0x21, 0x31) if matches!(self.mode, Mode::Resident) => return self.stay_resident(),
            (0x21, 0x4b) if c.regs[AX] <= 0x4b01 && matches!(self.mode, Mode::Real(_)) => {
                return self.launch(at, f);
            }
            (0x21, 0x01 | 0x08) if pc.keys.is_empty() => {
                // Blocking console reads remain at the BIOS entry until a key arrives.
                pc.cycles = pc.cycles.saturating_add(4000);
                return Ok(());
            }
            (0x21, 0x11 | 0x43 | 0x52 | 0x57 | 0x60) if matches!(self.mode, Mode::Resident) => {
                resident::filesystem(pc, at, f, ah)?;
            }
            (0x21, 0x44)
                if matches!(self.mode, Mode::Resident) && matches!(c.regs[AX], 0x440d | 0x440f) =>
            {
                resident::disk_parameters(pc, at, f)?;
            }
            (0x10, 0x1b) => {
                let a = addr(c.sregs[ES], c.regs[DI]);
                // Static functionality table. Modes 10h to 13h include 640x480 VGA.
                pc.mem.write_word(a, 0x400);
                pc.mem.write_word(a + 2, BIOS);
                pc.mem.write_word(0xf0400, 0xe0ff);
                pc.mem.write(0xf0402, 15);
                pc.mem.write(a + 0x31, 3);
                pc.mem.write(a + 4, 3);
                pc.mem.write_word(a + 5, 80);
                pc.mem.write(a + 0x22, 24);
                pc.mem.write_word(a + 0x23, 16);
                pc.mem.write(a + 0x25, 8);
                pc.mem.write_word(a + 0x27, 16);
                c.set_al(0x1b);
            }
            (0x10, 0x11) if c.regs[AX] as u8 == 0x30 => {
                c.regs[CX] = 16;
                c.regs[DX] = 24;
            }
            (0x33, _) => match c.regs[AX] {
                0 if self.mouse_driver == real::MouseDriver::Absent => c.regs[BX] = 0,
                0 => {
                    c.regs[AX] = 0xffff;
                    c.regs[BX] = 2;
                }
                3 | 5 | 6 => {
                    c.regs[BX] = u16::from(self.mouse.down);
                    c.regs[CX] = self.mouse.x;
                    c.regs[DX] = self.mouse.y;
                }
                4 => {
                    self.mouse.x = c.regs[CX];
                    self.mouse.y = c.regs[DX];
                }
                0xc | 0x14 => {
                    let mask = c.regs[CX];
                    let old = self.callback.take();
                    self.callback = (mask != 0).then_some(le::Callback {
                        cs: c.sregs[ES],
                        ip: c.regs[DX].into(),
                        mask,
                    });
                    if c.regs[AX] == 0x14 {
                        c.sregs[ES] = old.map_or(0, |cb| cb.cs);
                        c.regs[DX] = old.map_or(0, |cb| cb.ip as u16);
                        c.regs[CX] = old.map_or(0, |cb| cb.mask);
                    }
                }
                0x0b => {
                    c.regs[CX] = 0;
                    c.regs[DX] = 0;
                }
                _ => {}
            },
            _ => self.dos_service(ah, at, f)?,
        }
        for i in 0..8 {
            self.set(i, Word, u32::from(self.pc.cpu.regs[i]));
        }
        self.seg[..4].copy_from_slice(&self.pc.cpu.sregs);
        self.return_from_bios()
    }

    fn return_from_bios(&mut self) -> Result<(), Halt> {
        self.ip = self.pop(Word)?;
        self.seg[CS] = self.pop(Word)? as u16;
        self.flags = self.pop(Word)? as u16;
        Ok(())
    }

    fn file_service(&mut self, ah: u8, at: u32, f: u16) -> Result<(), Halt> {
        let pc = &mut self.pc;
        let c = &mut pc.cpu;
        match ah {
            0x3c | 0x3d => {
                let a = addr(c.sregs[DS], c.regs[DX]) as usize;
                let path = super::find::path(&pc.mem.ram, a)?;
                if ah == 0x3d && pc.mem.ems.is_some() && path.eq_ignore_ascii_case(ems::DEVICE) {
                    pc.readers.insert(
                        ems::DEVICE_HANDLE,
                        super::Reader {
                            data: bytes::Bytes::new(),
                            offset: 0,
                        },
                    );
                    c.regs[AX] = ems::DEVICE_HANDLE;
                    pc.mem.write_word(at, f & !CARRY);
                    return Ok(());
                }
                if ah == 0x3c {
                    self.scratch = Some(Scratch {
                        path: path.to_vec(),
                        data: bytes::Bytes::new(),
                    });
                }
                if let Some(file) = self
                    .scratch
                    .as_ref()
                    .filter(|s| s.path.eq_ignore_ascii_case(path))
                {
                    pc.readers.insert(
                        6,
                        super::Reader {
                            data: file.data.clone(),
                            offset: 0,
                        },
                    );
                    c.regs[AX] = 6;
                    pc.mem.write_word(at, f & !CARRY);
                } else {
                    pc.service()?;
                }
            }
            0x40 if c.regs[BX] == 6 => {
                let file = self.scratch.as_mut().ok_or(Halt::Crashed)?;
                let h = pc.readers.get_mut(&6).ok_or(Halt::Crashed)?;
                let a = addr(c.sregs[DS], c.regs[DX]) as usize;
                let b = pc
                    .mem
                    .ram
                    .get(a..)
                    .and_then(|b| b.get(..usize::from(c.regs[CX])))
                    .ok_or(Halt::Crashed)?;
                let end = h
                    .offset
                    .checked_add(b.len())
                    .filter(|n| *n <= 65536)
                    .ok_or(Halt::Refused)?;
                let mut bytes = h.data.to_vec();
                bytes.resize(end.max(bytes.len()), 0);
                bytes[h.offset..end].copy_from_slice(b);
                h.offset = end;
                h.data = bytes.into();
                file.data = h.data.clone();
                c.regs[AX] = c.regs[CX];
                pc.mem.write_word(at, f & !CARRY);
            }
            _ => pc.service()?,
        }
        Ok(())
    }

    fn dos_service(&mut self, ah: u8, at: u32, f: u16) -> Result<(), Halt> {
        let pc = &mut self.pc;
        let c = &mut pc.cpu;
        match (c.ip, ah) {
            (0x21, 0x52 | 0x48..=0x4a) if let Mode::Real(arena) = &mut self.mode => {
                arena.service(pc, at, f, ah)?;
            }
            (0x21, 0x3c | 0x3d | 0x40) => return self.file_service(ah, at, f),
            (0x21, 0x44) if c.regs[AX] == 0x4400 && c.regs[BX] < 3 => {
                c.regs[DX] = 0x80d3;
                pc.mem.write_word(at, f & !CARRY);
            }
            (0x21, 0x3f) if c.regs[BX] == 0 => {
                let key = if c.regs[CX] == 0 {
                    None
                } else {
                    pc.keys.pop_front()
                };
                if let Some(key) = key {
                    pc.mem.write(addr(c.sregs[DS], c.regs[DX]), key as u8);
                    if key > 255 && key as u8 == 0 {
                        pc.keys.push_front(key >> 8);
                    }
                }
                c.regs[AX] = u16::from(key.is_some());
                pc.mem.write_word(at, f & !CARRY);
            }
            (0x21, 0x3f | 0x42) if !pc.readers.contains_key(&c.regs[BX]) => {
                c.regs[AX] = 6;
                pc.mem.write_word(at, f | CARRY);
            }
            // COM1 is disconnected. Both transmit registers are empty.
            (0x14, 0 | 3) if c.regs[DX] == 0 => c.regs[AX] = 0x6000,
            // No printer is connected. Report a timeout without writing data.
            (0x17, 0..=2) => c.regs[AX] = 0x0100 | (c.regs[AX] & 0xff),
            (0x13 | 0x15, _) => {
                c.regs[AX] = 0;
                pc.mem.write_word(at, f | CARRY);
            }
            (0x21, 0x2f) => {
                let super::fcb::TransferArea::Real { segment, offset } = pc.transfer_area else {
                    return Err(Halt::Refused);
                };
                c.sregs[ES] = segment;
                c.regs[BX] = offset;
            }
            (0x21, 0x06) if c.regs[DX] as u8 == 255 => {
                if let Some(key) = pc.keys.pop_front() {
                    if key > 255 && key as u8 == 0 {
                        pc.keys.push_front(key >> 8);
                    }
                    c.set_al(key as u8);
                    pc.mem.write_word(at, f & !ZERO);
                } else {
                    c.set_al(0);
                    pc.mem.write_word(at, f | ZERO);
                }
            }
            (0x21, 0x62 | 0x51) => c.regs[BX] = self.psp,
            (0x21, 0x2a) => {
                c.regs[CX] = self.date.year;
                c.regs[DX] = u16::from_be_bytes([self.date.month, self.date.day]);
                c.set_al(self.date.weekday);
            }
            (0x21, 0x36) => {
                c.regs[AX] = 8;
                c.regs[BX] = 8000;
                c.regs[CX] = 512;
                c.regs[DX] = 16000;
            }
            (0x21, 0x47) => {
                pc.mem.write(addr(c.sregs[DS], c.regs[SI]), 0);
                c.regs[AX] = 0x100;
                pc.mem.write_word(at, f & !CARRY);
            }
            (0x21, 0x0e) => c.set_al(3),
            (0x21, 0x3b) => pc.mem.write_word(at, f & !CARRY),
            (0x67, _) => pc.mem.expanded(c, ah),
            (0x2f | 0x28 | 0x2a, _) => {}
            _ => pc.service()?,
        }
        Ok(())
    }
    fn restore(&mut self) -> Result<(), Halt> {
        if self.pc.mem.ram.is_empty() {
            self.pc.restore()?;
            #[cfg(feature = "i386-jit")]
            self.pc.mem.marks.restored(self.pc.mem.ram.len());
        }
        Ok(())
    }

    pub fn run(
        &mut self,
        cycles: u64,
        goal: Option<u32>,
        stop: &dyn Fn() -> bool,
    ) -> Result<bool, Halt> {
        self.restore()?;
        #[cfg(feature = "jit-check")]
        let reference = self.jit.reference(self);
        let result = self.run_restored(cycles, goal, stop);
        #[cfg(feature = "jit-check")]
        if let Some(mut other) = reference
            && !matches!(result, Err(Halt::Stopped))
        {
            let expected = other.run_restored(cycles, goal, &|| false);
            assert_eq!(result, expected);
            assert_eq!(self.cycles(), other.cycles());
            assert_eq!(self.ip, other.ip);
            assert_eq!(self.r, other.r);
            assert_eq!(self.seg, other.seg);
            assert_eq!(self.flags, other.flags);
            assert!(self.ram() == other.ram());
        }
        result
    }

    fn run_restored(
        &mut self,
        cycles: u64,
        goal: Option<u32>,
        stop: &dyn Fn() -> bool,
    ) -> Result<bool, Halt> {
        let origin = match &self.mode {
            Mode::Real(_) | Mode::Resident => addr(LOAD, 0),
            Mode::Flat(ext) if ext.is_x32() => x32::CODE,
            Mode::Flat(_) => le::CODE,
        };
        let target = goal.and_then(|off| origin.checked_add(off));
        #[cfg(feature = "i386-jit")]
        let shared = self.jit.clone();
        #[cfg(feature = "i386-jit")]
        let mut cache = shared.lock();
        #[cfg(feature = "i386-jit")]
        let mut clock = jit::Clock::default();
        // A different snapshot may have used the shared cache between runs.
        #[cfg(feature = "i386-jit")]
        self.pc.mem.marks.forget_code();
        let end = self.cycles().saturating_add(cycles);
        while self.cycles() < end {
            if stop() {
                return Err(Halt::Stopped);
            }
            let tick = self.cycles() / TICK;
            let until = self.cycles().saturating_add(8192).min(end);
            while self.cycles() < until && self.activity == Activity::Running {
                if self.seg[CS] == BIOS && !matches!(self.mode, Mode::Flat(_)) {
                    self.service()?;
                } else if self.flag(TRAP) && self.width() == Word {
                    self.single_step()?;
                } else {
                    #[cfg(feature = "i386-jit")]
                    if let Some(cache) = cache.as_deref_mut()
                        && cache.execute(self, until, target, &mut clock)?
                    {
                        if target == Some(self.code()) {
                            return Ok(true);
                        }
                        continue;
                    }
                    self.step(self.linear(CS, 0))?;
                }
                self.pc.cycles = self.pc.cycles.saturating_add(STEP_TICKS);
                if target == Some(self.code()) {
                    return Ok(true);
                }
            }
            // STI / HLT waits for IRQ 0 even across separate calls to run.
            // Stop at the next timer boundary so its handler runs before
            // the instruction following HLT.
            if self.activity == Activity::WaitingForInterrupt && self.cycles() / TICK == tick {
                self.pc.cycles = end.min((tick + 1).saturating_mul(TICK));
            }
            let t = self.cycles() / TICK;
            // The BIOS clock is updated by IRQ 0. Guest code may use
            // the tick field as scratch space while interrupts are off.
            if tick != t && self.flag(INTERRUPT) {
                self.activity = Activity::Running;
                self.write(0x46c, Long, t as u32)?;
                self.timer()?;
                if !matches!(self.mode, Mode::Flat(_)) && self.flag(INTERRUPT) {
                    self.real_timer()?;
                }
            }
        }
        Ok(false)
    }
    // BIOS clients can poll the shift flags immediately after reading a key.
    pub fn control_text(&mut self, letter: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.restore()?;
        if !letter.is_ascii_alphabetic() || self.read(38, Word)? != u32::from(BIOS) {
            return Err(Halt::Refused);
        }
        let flags = self.read(super::SHIFT_FLAGS, Byte)?;
        self.write(super::SHIFT_FLAGS, Byte, flags | 4)?;
        self.text(&[letter & 31]);
        let result = self.run(80000, None, stop);
        self.write(super::SHIFT_FLAGS, Byte, flags)?;
        result.map(|_| ())
    }

    fn scan_codes(&mut self, codes: &[u8], stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for &code in codes {
            // Chessmaster reads the BIOS shift flags in its IRQ 1 handler.
            if code & 0x7f == 0x1d {
                let flags = self.read(super::SHIFT_FLAGS, Byte)?;
                self.write(
                    super::SHIFT_FLAGS,
                    Byte,
                    if code == 0x1d { flags | 4 } else { flags & !4 },
                )?;
            }
            self.pc.mem.keyboard = code;
            self.interrupt(9)?;
            self.run(80000, None, stop)?;
        }
        Ok(())
    }

    pub fn key(&mut self, sc: u8, ascii: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.restore()?;
        if matches!(self.mode, Mode::Flat(_)) {
            self.pc.keys.push_back(u16::from_le_bytes([ascii, sc]));
        } else if self.read(38, Word)? != u32::from(BIOS) {
            self.scan_codes(&[sc, sc | 128], stop)?;
        } else {
            let key = u16::from_le_bytes([ascii, sc]);
            self.pc.buffer_key(key)?;
            self.pc.keys.push_back(key);
        }
        Ok(())
    }
    pub fn pointer(&mut self, x: u16, y: u16, down: bool) {
        self.mouse = Mouse { x, y, down };
    }
}
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct Mouse {
    x: u16,
    y: u16,
    down: bool,
}
// DOS handle six is reserved for a private temporary file, discarded at power-off.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Scratch {
    path: Vec<u8>,
    data: bytes::Bytes,
}
